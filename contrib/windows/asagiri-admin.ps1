# The steps of Asagiri on Windows that need an administrator, run elevated by
# asagiri-win (crates/asagiri-win/src/setup.rs and dns.rs): Windows asks for an
# administrator's approval first. Installed beside asagiri-win.exe, which checks
# it against the SHA-256 it was built with and runs
#   powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File asagiri-admin.ps1 -Wsl -Msi <wsl .msi> -Sha256 <hex>
#   powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File asagiri-admin.ps1 -Components
#   powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File asagiri-admin.ps1 -Dns -Suffix asagiri.local [-Off]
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
  [switch]$Off
)
$ErrorActionPreference = "Stop"
# One mode per run: two switches given at once is a caller's mistake, not a
# choice between them.
if (@(@($Wsl.IsPresent, $Components.IsPresent, $Dns.IsPresent) -eq $true).Count -ne 1) { throw "asagiri-admin.ps1 needs exactly one of -Wsl, -Components or -Dns" }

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
  if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notlike '*Microsoft*') { Remove-Item -LiteralPath $dst -Force; exit 23 }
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

throw "asagiri-admin.ps1 needs -Wsl, -Components or -Dns"
