# The steps of Asagiri on Windows that need an administrator, run elevated by
# asagiri-win (crates/asagiri-win/src/setup.rs and dns.rs): Windows asks for an
# administrator's approval first. Installed beside asagiri-win.exe, which checks
# it against the SHA-256 it was built with and runs
#   powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File asagiri-admin.ps1 -Wsl -Msi <wsl .msi> -Sha256 <hex>
#   powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File asagiri-admin.ps1 -Components
#   powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File asagiri-admin.ps1 -Dns -Suffix asagiri.local [-Off]
#   powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File asagiri-admin.ps1 -CompactVhdx -Vhdx <ext4.vhdx> [-ErrorFile <utf8.txt>]
# A script file with parameters, not script text in asagiri-win.exe handed to
# PowerShell encoded: an elevated, hidden PowerShell fed an encoded script
# is what malware droppers do, and Defender's heuristics quarantined a
# asagiri-win.exe that carried that (as update.rs says of asagiri.ps1 -Update).
param(
  [switch]$Wsl,
  [switch]$Components,
  [string]$Msi,
  [string]$Sha256,
  [switch]$Dns,
  [ValidatePattern('^[A-Za-z0-9.-]+$')]
  [string]$Suffix = "asagiri.local",
  [switch]$Off,
  [switch]$CompactVhdx,
  [string]$Vhdx,
  [string]$ErrorFile,
  [switch]$NoOptimizeVhd
)
$ErrorActionPreference = "Stop"
# One mode per run: two switches given at once is a caller's mistake, not a
# choice between them.
if (@(@($Wsl.IsPresent, $Components.IsPresent, $Dns.IsPresent, $CompactVhdx.IsPresent) -eq $true).Count -ne 1) { throw "asagiri-admin.ps1 needs exactly one of -Wsl, -Components, -Dns or -CompactVhdx" }

# Kept as one function so the command order and restart results can be tested
# without enabling features or installing anything on the test runner.
function Install-WslPrerequisites([string]$Installer) {
  $vmp = (Start-Process "$env:SystemRoot\System32\dism.exe" -ArgumentList '/online', '/enable-feature', '/featurename:VirtualMachinePlatform', '/all', '/norestart' -Wait -PassThru -WindowStyle Hidden).ExitCode
  if ($vmp -ne 0 -and $vmp -ne 3010) { return 20 }
  $wsl = (Start-Process "$env:SystemRoot\System32\dism.exe" -ArgumentList '/online', '/enable-feature', '/featurename:Microsoft-Windows-Subsystem-Linux', '/all', '/norestart' -Wait -PassThru -WindowStyle Hidden).ExitCode
  if ($wsl -ne 0 -and $wsl -ne 3010) { return 24 }
  $msi = (Start-Process "$env:SystemRoot\System32\msiexec.exe" -ArgumentList '/i', ('"' + $Installer + '"'), '/qn', '/norestart' -Wait -PassThru -WindowStyle Hidden).ExitCode
  if ($msi -ne 0 -and $msi -ne 3010) { return 21 }
  if ($vmp -eq 3010 -or $wsl -eq 3010 -or $msi -eq 3010) { return 3010 }
  return 0
}

# -Wsl: setup step 1, in one elevated run: both Windows WSL features on, and
# WSL installed from the MSI asagiri-win downloaded. That MSI lives in a
# user-writable folder, so a process at the user's own integrity could swap
# it between asagiri-win's SHA-256 check and this run: it is checked again
# here, as admin, on a copy the user cannot touch, and must be signed by
# Microsoft. setup.rs reads the exit code: 22 the copy does not match
# -Sha256, 23 not validly signed by Microsoft, 20 Virtual Machine Platform
# failed, 24 the WSL optional component failed, 21 the WSL installer failed,
# 3010 done but Windows must restart.
if ($Wsl) {
  if (-not $Msi -or -not $Sha256) { throw "-Wsl needs -Msi and -Sha256" }
  $dst = Join-Path $env:windir ('Temp\asagiri-wsl-' + [guid]::NewGuid().ToString('N') + '.msi')
  Copy-Item -LiteralPath $Msi -Destination $dst -Force
  if ((Get-FileHash -Algorithm SHA256 -LiteralPath $dst).Hash.ToLower() -ne $Sha256.ToLower()) { Remove-Item -LiteralPath $dst -Force; exit 22 }
  $sig = Get-AuthenticodeSignature -LiteralPath $dst
  $subject = if ($sig.SignerCertificate) { [regex]::Replace([string]$sig.SignerCertificate.Subject, '"(?:[^"]|"")*"', '""') } else { '' }
  if ($sig.Status -ne 'Valid' -or -not ($subject -cmatch '(?:^|,\s*)O=Microsoft Corporation(?:,|$)')) { Remove-Item -LiteralPath $dst -Force; exit 23 }
  try { $result = Install-WslPrerequisites -Installer $dst }
  finally { Remove-Item -LiteralPath $dst -Force }
  exit $result
}

# -Components: the two optional components only, for a PC whose WSL is
# installed (wsl.exe answers) but says WSL_E_WSL_OPTIONAL_COMPONENT_REQUIRED:
# an earlier setup turned on Virtual Machine Platform alone. The same two
# dism.exe calls as -Wsl, in the same order: exit 0 done, 3010 done but
# Windows must restart, 20 Virtual Machine Platform failed, 24 the WSL
# optional component failed.
if ($Components) {
  $vmp = (Start-Process "$env:SystemRoot\System32\dism.exe" -ArgumentList '/online', '/enable-feature', '/featurename:VirtualMachinePlatform', '/all', '/norestart' -Wait -PassThru -WindowStyle Hidden).ExitCode
  if ($vmp -ne 0 -and $vmp -ne 3010) { exit 20 }
  $wsl = (Start-Process "$env:SystemRoot\System32\dism.exe" -ArgumentList '/online', '/enable-feature', '/featurename:Microsoft-Windows-Subsystem-Linux', '/all', '/norestart' -Wait -PassThru -WindowStyle Hidden).ExitCode
  if ($wsl -ne 0 -and $wsl -ne 3010) { exit 24 }
  if ($vmp -eq 3010 -or $wsl -eq 3010) { exit 3010 } else { exit 0 }
}

# -Dns: the name-resolution policy (NRPT) rule that sends `.<suffix>`
# lookups to asagiri-win's DNS answerer on 127.0.0.1 (dns.rs), added, or
# removed with -Off. Any rule already there for the suffix goes first, so
# adding twice leaves one. A failure exits 1, which dns.rs reports.
if ($Dns) {
  $namespace = ".$Suffix"
  Get-DnsClientNrptRule | Where-Object { $_.Namespace -contains $namespace } | Remove-DnsClientNrptRule -Force
  if (-not $Off) {
    Add-DnsClientNrptRule -Namespace $namespace -NameServers '127.0.0.1' -Comment "Asagiri: containers answer at <name>.$Suffix"
  }
  Clear-DnsClientCache
  exit 0
}

# -CompactVhdx: shrinks an offline WSL 2 ext4.vhdx in one elevated run,
# trying Hyper-V's Optimize-VHD first when installed and falling back to
# diskpart compact vdisk on Windows Home or PCs without Hyper-V cmdlets.
# Any failure reason is written as UTF-8 to -ErrorFile before exiting 1.
if ($CompactVhdx) {
  $writeErr = {
    param([string]$Msg)
    if ($ErrorFile) {
      $errDir = Split-Path -Parent $ErrorFile
      if ($errDir -and (Test-Path -LiteralPath $errDir -PathType Container)) {
        $dirItem = Get-Item -LiteralPath $errDir -Force
        $fileOk = -not (Test-Path -LiteralPath $ErrorFile) -or -not ((Get-Item -LiteralPath $ErrorFile -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)
        if (-not ($dirItem.Attributes -band [IO.FileAttributes]::ReparsePoint) -and $fileOk) {
          [IO.File]::WriteAllText($ErrorFile, $Msg.Trim(), (New-Object Text.UTF8Encoding $false))
        }
      }
    }
  }
  if (-not $Vhdx -or $Vhdx -notmatch '\.vhdx$' -or $Vhdx.IndexOfAny([char[]]@('"', "`r", "`n")) -ge 0) {
    & $writeErr "invalid VHDX path: $Vhdx"
    exit 1
  }
  if (-not (Test-Path -LiteralPath $Vhdx -PathType Leaf)) {
    & $writeErr "VHDX file does not exist: $Vhdx"
    exit 1
  }
  if ((Get-Item -LiteralPath $Vhdx -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
    & $writeErr "refusing to compact reparse point: $Vhdx"
    exit 1
  }
  $optErr = ""
  if (-not $NoOptimizeVhd -and (Get-Command Optimize-VHD -ErrorAction SilentlyContinue)) {
    try {
      Optimize-VHD -Path ([WildcardPattern]::Escape($Vhdx)) -Mode Full -ErrorAction Stop
      exit 0
    } catch {
      $optErr = $_.Exception.Message
    }
  }
  $tempRoot = if (Test-Path -LiteralPath "$env:windir\Temp" -PathType Container) { "$env:windir\Temp" } else { [IO.Path]::GetTempPath() }
  $dpScript = Join-Path $tempRoot ('asagiri-compact-' + [guid]::NewGuid().ToString('N') + '.txt')
  $dpDetach = Join-Path $tempRoot ('asagiri-detach-' + [guid]::NewGuid().ToString('N') + '.txt')
  $oemCp = [int](Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Nls\CodePage' -ErrorAction SilentlyContinue).OEMCP
  $dpEnc = if ($oemCp -gt 0) { [Text.Encoding]::GetEncoding($oemCp) } else { [Text.Encoding]::ASCII }
  $canOem = {
    param([string]$Text)
    $dpEnc.GetString($dpEnc.GetBytes($Text)) -ceq $Text
  }
  $writeNewBytes = {
    param([string]$File, [byte[]]$Bytes)
    $fs = [IO.File]::Open($File, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try { $fs.Write($Bytes, 0, $Bytes.Length) } finally { $fs.Dispose() }
  }
  $runDiskpart = {
    param([string]$ScriptFile)
    $psi = New-Object Diagnostics.ProcessStartInfo
    $psi.FileName = "$env:SystemRoot\System32\diskpart.exe"
    $psi.Arguments = "/s `"$ScriptFile`""
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = $dpEnc
    $psi.StandardErrorEncoding = $dpEnc
    $proc = [Diagnostics.Process]::Start($psi)
    $proc.StandardInput.Close()
    $outTask = $proc.StandardOutput.ReadToEndAsync()
    $errTask = $proc.StandardError.ReadToEndAsync()
    $proc.WaitForExit()
    return @($proc.ExitCode, ($outTask.GetAwaiter().GetResult() + "`n" + $errTask.GetAwaiter().GetResult()))
  }
  $dpTarget = [IO.Path]::GetFullPath($Vhdx)
  $dpJunc = $null
  $dpLink = $null
  $dpCode = 1
  $dpOut = ""
  try {
    # diskpart /s reads script contents in the system OEM codepage (never UTF-16
    # or UTF-8), so paths with characters outside OEMCP need a temporary ASCII
    # alias: prefer a same-volume NTFS hardlink (immune to RedirectionGuard /
    # untrusted mount-point errors), falling back to a directory junction for
    # cross-volume paths.
    if (-not (& $canOem $dpTarget)) {
      if (-not (& $canOem $tempRoot)) { throw "diskpart cannot access non-OEM path: $Vhdx" }
      $parentDir = Split-Path -Parent $dpTarget
      $leafName = Split-Path -Leaf $dpTarget
      $linked = $false
      $candLink = Join-Path $tempRoot ('asagiri-dp-' + [guid]::NewGuid().ToString('N') + '.vhdx')
      try {
        New-Item -ItemType HardLink -Path $candLink -Target ([WildcardPattern]::Escape($dpTarget)) -ErrorAction Stop | Out-Null
        $dpLink = $candLink
        $dpTarget = $candLink
        $linked = $true
      } catch {}
      if (-not $linked) {
        $candJunc = Join-Path $tempRoot ('asagiri-dp-dir-' + [guid]::NewGuid().ToString('N'))
        New-Item -ItemType Junction -Path $candJunc -Target ([WildcardPattern]::Escape($parentDir)) -ErrorAction Stop | Out-Null
        $dpJunc = $candJunc
        if (& $canOem $leafName) {
          $dpTarget = Join-Path $dpJunc $leafName
        } else {
          $candLink = Join-Path $dpJunc ('asagiri-dp-' + [guid]::NewGuid().ToString('N') + '.vhdx')
          New-Item -ItemType HardLink -Path $candLink -Target ([WildcardPattern]::Escape($dpTarget)) -ErrorAction Stop | Out-Null
          $dpLink = $candLink
          $dpTarget = $candLink
        }
      }
      if (-not (& $canOem $dpTarget)) { throw "diskpart cannot access non-OEM path: $Vhdx" }
    }
    $dpBody = "select vdisk file=`"$dpTarget`"`r`nattach vdisk readonly`r`ncompact vdisk`r`ndetach vdisk`r`n"
    & $writeNewBytes $dpScript ($dpEnc.GetBytes($dpBody))
    $dpRes = & $runDiskpart $dpScript
    $dpCode = [int]$dpRes[0]
    $dpOut = [string]$dpRes[1]
    if ($dpCode -ne 0) {
      try {
        & $writeNewBytes $dpDetach ($dpEnc.GetBytes("select vdisk file=`"$dpTarget`"`r`ndetach vdisk`r`n"))
        & $runDiskpart $dpDetach | Out-Null
      } catch {}
    }
  } catch {
    $dpCode = 1
    if (-not $dpOut) { $dpOut = $_.Exception.Message }
  } finally {
    Remove-Item -LiteralPath $dpScript -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $dpDetach -Force -ErrorAction SilentlyContinue
    if ($dpLink) { try { [IO.File]::Delete($dpLink) } catch {} }
    if ($dpJunc) { try { [IO.Directory]::Delete($dpJunc) } catch {} }
  }
  if ($dpCode -ne 0) {
    $raw = $dpOut.Trim()
    if (-not $raw -and $optErr) { $raw = $optErr }
    if (-not $raw) { $raw = "diskpart compact failed ($dpCode)" }
    & $writeErr $raw
    exit 1
  }
  exit 0
}

throw "asagiri-admin.ps1 needs -Wsl, -Components, -Dns or -CompactVhdx"
