# Scans the Windows release packages with Microsoft Defender before upload.
# The MSI and launchers are not Authenticode signed, so Defender judges them
# by content alone. The build fails if Defender reports a threat in the MSI,
# the zip or any bundled file, or if Defender is unavailable: a release is
# never shown as scanned when it was not. Before the real scans, Defender must
# detect the EICAR test file, written beside (never inside) the scanned
# directories, so that a clean result means the files were examined. On these
# disposable runners an exclusion that covers the scanned paths is removed
# first. The JSON record keeps the engine and signature versions, the running
# mode, the exclusions and archive-scanning setting, the control result, and
# each file's SHA-256, Authenticode status and scan result.
#
# A signature update can leave the Defender service briefly unreachable: on
# the hosted runner Update-MpSignature has failed with "The remote procedure
# call failed" and the next Get-MpComputerStatus with "Provider load
# failure". So after the update the script waits, up to -StatusWaitSeconds
# (120 s), until the WinDefend service is Running and Get-MpComputerStatus
# answers, asking every -StatusPollSeconds (5 s); after a failed update that
# Defender recovered from, it updates and waits once more. The record keeps
# each wait's attempts, seconds, service state and last error. If Defender
# does not answer by the deadline, the build fails naming the last error.
#
# -Probe -ProbePath DIR runs the same checks on DIR for pull requests. It is
# evidence, not a gate: it prints the record, adds a table to the job summary,
# reports every problem as a warning and always exits 0.
[CmdletBinding(DefaultParameterSetName = 'Release')]
param(
  [Parameter(Mandatory, ParameterSetName = 'Release')] [string] $Packages,
  [Parameter(Mandatory, ParameterSetName = 'Release')] [string] $Bundle,
  [Parameter(Mandatory, ParameterSetName = 'Release')]
  [Parameter(ParameterSetName = 'Probe')] [string] $Output,
  [Parameter(ParameterSetName = 'Probe')] [switch] $Probe,
  [Parameter(Mandatory, ParameterSetName = 'Probe')] [string] $ProbePath,
  # The tests shorten the wait; the workflows use these defaults.
  [ValidateRange(0, 600)] [double] $StatusWaitSeconds = 120,
  [ValidateRange(0.01, 60)] [double] $StatusPollSeconds = 5
)
$ErrorActionPreference = 'Stop'
# Exit codes are checked explicitly below.
$PSNativeCommandUseErrorActionPreference = $false
$probing = $PSCmdlet.ParameterSetName -eq 'Probe'
$scanner = Join-Path $env:ProgramFiles 'Windows Defender/MpCmdRun.exe'
# The EICAR antivirus test file. It is assembled at run time so that no file
# in the repository holds the string that scanners detect.
$eicar = 'X5O!P%@AP[4\PZX54(P^)7CC)7}$' + 'EICAR-STANDARD-' + 'ANTIVIRUS-TEST-FILE!$H+H*'
$warnings = [System.Collections.Generic.List[string]]::new()
$record = [ordered]@{
  mode = if ($probing) { 'probe' } else { 'release' }
  engine = $null
  signatures = $null
  signatures_updated = $null
  signature_update_error = $null
  signature_update_seconds = $null
  signature_update_retried = $false
  signature_update_retry_error = $null
  signature_update_retry_seconds = $null
  status_waits = @()
  service_enabled = $null
  antivirus_enabled = $null
  running_mode = $null
  real_time_protection = $null
  preferences_error = $null
  archive_scanning_disabled = $null
  exclusions = $null
  exclusions_removed = @()
  exclusion_removal_error = $null
  exclusions_after = $null
  control = $null
  files = @()
}

# A release stops at the first problem; the probe reports it and goes on.
function Write-Problem([string] $Message) {
  if ($probing) {
    Write-Host "::warning::$Message"
    $warnings.Add($Message)
  } else {
    Write-Host "::error::$Message"
  }
}
function Stop-Scan([string] $Message) {
  Write-Problem $Message
  if (-not $probing) { throw $Message }
}

function Join-Values($Values) {
  $items = @($Values | Where-Object { $_ })
  if ($items.Count) { $items -join ', ' } else { 'none' }
}

# A path as a directory prefix ending in a separator, or $null for an
# exclusion that is not a plain rooted path (a wildcard or a bare name).
function Get-Root([string] $Path) {
  try {
    $expanded = [Environment]::ExpandEnvironmentVariables($Path)
    if (-not $expanded -or $expanded -match '[*?]' -or -not [IO.Path]::IsPathRooted($expanded)) { return $null }
    return [IO.Path]::GetFullPath($expanded).TrimEnd([char[]]'\/') + [IO.Path]::DirectorySeparatorChar
  } catch {
    return $null
  }
}

# Runs a custom scan of one file with remediation off, shows MpCmdRun's
# output, and returns its exit code and the threat names it printed
# ("Threat : Virus:DOS/EICAR_Test_File" after "found 1 threats"). Exit 2 also
# covers scan errors, so only these names tell a detection from an error.
function Invoke-FileScan([string] $Path) {
  $lines = @(& $scanner -Scan -ScanType 3 -File $Path -DisableRemediation 2>&1 | ForEach-Object { "$_" })
  $code = $LASTEXITCODE
  $lines | Out-Host
  $found = @($lines | Where-Object { $_ -match 'found\s+([1-9]\d*)\s+threats' }).Count
  $names = @(if ($found) {
    $lines | ForEach-Object { if ($_ -match '^\s*Threat\s*:\s*(\S.*?)\s*$') { $Matches[1] } }
  })
  @{ Code = $code; Threats = $names }
}

function Save-Record {
  if (-not $Output) { return }
  New-Item -ItemType Directory -Force (Split-Path $Output) | Out-Null
  ConvertTo-Json -InputObject $record -Depth 5 | Set-Content -Encoding utf8 $Output
}

# Asks until the WinDefend service is Running and Get-MpComputerStatus
# answers, or the deadline passes, and returns the status or $null. The
# record keeps the attempts, the seconds, the last service state and the
# last error seen, also when a later attempt answered.
function Wait-DefenderStatus([string] $After) {
  $wait = [ordered]@{ after = $After; attempts = 0; seconds = $null; service = $null; error = $null; answered = $false }
  $record.status_waits += $wait
  $started = Get-Date
  $deadline = $started.AddSeconds($StatusWaitSeconds)
  while ($true) {
    $wait.attempts += 1
    $status = $null
    try { $wait.service = "$((Get-Service -Name WinDefend).Status)" } catch { $wait.service = "unknown: $_" }
    try {
      $status = Get-MpComputerStatus
      if (-not $status) { $wait.error = 'Get-MpComputerStatus returned nothing' }
    } catch { $wait.error = "$_" }
    if ($status -and $wait.service -ne 'Running') {
      $wait.error = "the WinDefend service is $($wait.service)"
      $status = $null
    }
    if ($status -or (Get-Date) -ge $deadline) { break }
    Write-Host "Microsoft Defender is not answering yet (attempt $($wait.attempts), WinDefend $($wait.service)): $($wait.error)"
    Start-Sleep -Milliseconds ([int]($StatusPollSeconds * 1000))
  }
  $wait.seconds = [math]::Round(((Get-Date) - $started).TotalSeconds, 1)
  $wait.answered = [bool]$status
  if ($status -and $wait.attempts -gt 1) {
    Write-Host "Microsoft Defender answered after $($wait.attempts) attempts in $($wait.seconds) s"
  }
  $status
}

function Invoke-DefenderScan {
  $updateStarted = Get-Date
  try { Update-MpSignature } catch {
    $record.signature_update_error = "$_"
    Write-Warning "Defender signature update failed; scanning with the installed signatures: $_"
  }
  $record.signature_update_seconds = [math]::Round(((Get-Date) - $updateStarted).TotalSeconds, 1)
  $status = Wait-DefenderStatus 'signature update'
  # A restart during the update cuts the call off; now that Defender answers,
  # try once more, then wait for it again.
  if ($status -and $record.signature_update_error) {
    $record.signature_update_retried = $true
    $retryStarted = Get-Date
    try { Update-MpSignature } catch {
      $record.signature_update_retry_error = "$_"
      Write-Warning "Defender signature update failed again; scanning with the installed signatures: $_"
    }
    $record.signature_update_retry_seconds = [math]::Round(((Get-Date) - $retryStarted).TotalSeconds, 1)
    $status = Wait-DefenderStatus 'signature update retry'
  }
  if (-not $status) {
    $wait = $record.status_waits[-1]
    Stop-Scan ("Microsoft Defender did not answer within $StatusWaitSeconds s after the $($wait.after) " +
      "($($wait.attempts) attempt(s), WinDefend service: $($wait.service), last error: $($wait.error)); the packages were not scanned")
    # The probe stops here too: nothing can be scanned without Defender.
    throw $wait.error
  }
  $status | Select-Object AMServiceEnabled, AntivirusEnabled, AMRunningMode, RealTimeProtectionEnabled, AMEngineVersion,
    AntivirusSignatureVersion, AntivirusSignatureLastUpdated | Format-List | Out-Host
  $record.engine = $status.AMEngineVersion
  $record.signatures = $status.AntivirusSignatureVersion
  $record.signatures_updated = if ($status.AntivirusSignatureLastUpdated) { $status.AntivirusSignatureLastUpdated.ToUniversalTime().ToString('o') } else { $null }
  $record.service_enabled = $status.AMServiceEnabled
  $record.antivirus_enabled = $status.AntivirusEnabled
  $record.running_mode = $status.AMRunningMode
  $record.real_time_protection = $status.RealTimeProtectionEnabled
  if (-not $status.AMServiceEnabled -or -not $status.AntivirusEnabled) {
    Stop-Scan "Microsoft Defender is unavailable (AMServiceEnabled=$($status.AMServiceEnabled), AntivirusEnabled=$($status.AntivirusEnabled)); the packages were not scanned"
  }

  if ($probing) {
    $probeRoot = (Resolve-Path $ProbePath).Path
    $roots = @($probeRoot)
    $files = @(Get-ChildItem $probeRoot -File -Recurse | ForEach-Object {
      @{ Name = "probe/" + [IO.Path]::GetRelativePath($probeRoot, $_.FullName).Replace('\', '/'); Path = $_.FullName }
    })
    if (-not $files) { Stop-Scan "Nothing to scan in $ProbePath" }
  } else {
    $packagesRoot = (Resolve-Path $Packages).Path
    $bundleRoot = (Resolve-Path $Bundle).Path
    $roots = @($packagesRoot, $bundleRoot)
    $files = @(Get-ChildItem $packagesRoot -File | ForEach-Object { @{ Name = "packages/$($_.Name)"; Path = $_.FullName } }) +
      @(Get-ChildItem $bundleRoot -File -Recurse | ForEach-Object {
        @{ Name = "bundle/" + [IO.Path]::GetRelativePath($bundleRoot, $_.FullName).Replace('\', '/'); Path = $_.FullName }
      })
    foreach ($required in @('packages/*.msi', 'packages/*.zip', 'bundle/asagiri-win.exe', 'bundle/bin/asagiri.exe')) {
      if (-not ($files | Where-Object { $_.Name -like $required })) {
        Stop-Scan "Nothing to scan matches $required"
      }
    }
  }

  # The control goes beside the first scanned directory, on the same drive
  # and under the same exclusions, but never into an uploaded directory.
  $scannedRoots = @($roots | ForEach-Object { Get-Root $_ })
  $controlName = "defender-control-$([guid]::NewGuid().ToString('N'))"
  $controlParent = Split-Path -Parent ($roots[0])
  $controlRoot = if ($controlParent) { Join-Path $controlParent $controlName } else { $null }
  $controlPrefix = if ($controlRoot) { Get-Root $controlRoot } else { $null }
  if (-not $controlPrefix -or @($scannedRoots | Where-Object { $controlPrefix.StartsWith($_, [StringComparison]::OrdinalIgnoreCase) }).Count) {
    $controlRoot = Join-Path ([IO.Path]::GetTempPath()) $controlName
    $controlPrefix = Get-Root $controlRoot
  }

  # Hosted images exclude whole drives from scanning. An exclusion would make
  # every scan below come back clean without examining anything, so remove
  # the ones that cover these paths; the runner is discarded after the job.
  try { $preferences = Get-MpPreference } catch {
    $preferences = $null
    $record.preferences_error = "$_"
    Write-Warning "Could not read the Defender preferences: $_"
  }
  if ($preferences) { $record.archive_scanning_disabled = $preferences.DisableArchiveScanning }
  $before = @(if ($preferences) { $preferences.ExclusionPath | Where-Object { $_ } })
  $record.exclusions = $before
  $record.exclusions_after = $before
  $checked = @($scannedRoots) + @($controlPrefix)
  $covering = @(foreach ($exclusion in $before) {
    $prefix = Get-Root $exclusion
    if ($prefix -and @($checked | Where-Object { $_ -and $_.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase) }).Count) { $exclusion }
  })
  if ($covering.Count) {
    Write-Host "Removing the Defender exclusions that cover the scanned files on this disposable runner: $($covering -join ', ')"
    try {
      Remove-MpPreference -ExclusionPath $covering
      $record.exclusions_removed = $covering
    } catch {
      $record.exclusion_removal_error = "$_"
      Write-Warning "Could not remove the Defender exclusions $($covering -join ', '): $_"
    }
    try { $record.exclusions_after = @((Get-MpPreference).ExclusionPath | Where-Object { $_ }) } catch { $record.exclusions_after = $null }
  }

  # Positive control: MpCmdRun exits 2 and names the EICAR threat. Exit 2
  # without that name is a scan error, which shows nothing was examined.
  $control = [ordered]@{ file = $null; defender_exit = $null; threats = @(); detected = $false; error = $null }
  $record.control = $control
  try {
    New-Item -ItemType Directory -Force $controlRoot | Out-Null
    $controlFile = Join-Path $controlRoot 'eicar-control.txt'
    $control.file = $controlFile
    [IO.File]::WriteAllText($controlFile, $eicar, [Text.Encoding]::ASCII)
    Write-Host "Scanning the EICAR control file $controlFile"
    $scan = Invoke-FileScan $controlFile
    $control.defender_exit = $scan.Code
    $control.threats = $scan.Threats
    $control.detected = $scan.Code -eq 2 -and @($scan.Threats | Where-Object { $_ -match 'EICAR' }).Count -gt 0
  } catch {
    $control.error = "$_"
  } finally {
    Remove-Item -LiteralPath $controlRoot -Recurse -Force -ErrorAction SilentlyContinue
  }
  if (Test-Path -LiteralPath $controlRoot) { Write-Warning "Could not remove the control directory $controlRoot" }
  if (-not $control.detected) {
    $reason = if ($control.error) { $control.error }
      elseif ($control.defender_exit -eq 2) { "MpCmdRun exit 2 without an EICAR detection in its output" }
      else { "MpCmdRun exit $($control.defender_exit)" }
    $message = "Microsoft Defender did not detect the EICAR control file ($reason; exclusions: $(Join-Values $record.exclusions_after)); a clean scan would not show that the files were examined"
    if (-not $probing) { Save-Record }
    Stop-Scan $message
  }

  $results = foreach ($file in $files) {
    Write-Host "Scanning $($file.Name)"
    $scan = Invoke-FileScan $file.Path
    # Not every bundled file is a signable format; record why, without failing.
    try { $signature = "$((Get-AuthenticodeSignature $file.Path).Status)" } catch { $signature = "unavailable: $_" }
    [ordered]@{
      file = $file.Name
      sha256 = (Get-FileHash $file.Path -Algorithm SHA256).Hash.ToLower()
      authenticode = $signature
      defender_exit = $scan.Code
      threats = $scan.Threats
    }
  }
  $record.files = @($results)
  Save-Record

  # MpCmdRun exits 2 when it finds a threat (remediation is disabled, so the
  # file stays in place for inspection) and names it; exit 2 without a name,
  # or any other non-zero code, is a failed scan. Both fail a release.
  $threats = @($results | Where-Object { $_.defender_exit -eq 2 -and $_.threats.Count })
  $failed = @($results | Where-Object { $_.defender_exit -ne 0 -and -not ($_.defender_exit -eq 2 -and $_.threats.Count) })
  foreach ($result in $threats) { Write-Problem "Microsoft Defender reported a threat in $($result.file) ($($result.sha256)): $($result.threats -join ', ')" }
  foreach ($result in $failed) {
    $why = if ($result.defender_exit -eq 2) { 'MpCmdRun exit 2, no threat in its output' } else { "MpCmdRun exit $($result.defender_exit)" }
    Write-Problem "Microsoft Defender could not scan $($result.file) ($why)"
  }
  if (($threats -or $failed) -and -not $probing) {
    throw "Defender scan failed: $($threats.Count) threat(s), $($failed.Count) failed scan(s) in $($results.Count) files; see $Output"
  }
  if (-not $warnings.Count) {
    Write-Host "Microsoft Defender $($status.AMEngineVersion), signatures $($status.AntivirusSignatureVersion): no threats in $($results.Count) files"
  }
}

function Get-ProbeSummary {
  $control = $record.control
  $controlText = 'not run'
  if ($control -and $control.detected) { $controlText = "detected (MpCmdRun exit $($control.defender_exit))" }
  elseif ($control -and $control.error) { $controlText = "not detected: $($control.error)" }
  elseif ($control) { $controlText = "not detected (MpCmdRun exit $($control.defender_exit))" }
  $codes = @($record.files | ForEach-Object { $_.defender_exit })
  $scanText = if ($codes.Count) {
    "$($codes.Count) files, MpCmdRun exit codes: " + ((@($codes | Group-Object | ForEach-Object { "$($_.Name) x$($_.Count)" })) -join ', ')
  } else { 'no files scanned' }
  $removedText = if ($record.exclusion_removal_error) { "removal failed: $($record.exclusion_removal_error)" } else { Join-Values $record.exclusions_removed }
  $updateText = if ($record.signature_update_error) { "failed after $($record.signature_update_seconds) s: $($record.signature_update_error)" } else { "$($record.signature_update_seconds) s" }
  if ($record.signature_update_retried) {
    $updateText += if ($record.signature_update_retry_error) {
      "; retry failed after $($record.signature_update_retry_seconds) s: $($record.signature_update_retry_error)"
    } else { "; retry $($record.signature_update_retry_seconds) s" }
  }
  $waitText = Join-Values @($record.status_waits | ForEach-Object {
    $state = if ($_.answered) { 'answered' } else { 'no answer' }
    $last = if ($_.error) { ", last error: $($_.error)" } else { '' }
    "after the $($_.after): $state, $($_.attempts) attempt(s) in $($_.seconds) s$last"
  })
  $rows = [ordered]@{
    'Defender service, antivirus' = "$($record.service_enabled), $($record.antivirus_enabled)"
    'Running mode' = "$($record.running_mode)"
    'Real-time protection' = "$($record.real_time_protection)"
    'Engine, signatures' = "$($record.engine), $($record.signatures) (updated $($record.signatures_updated))"
    'Signature update' = $updateText
    'Defender status' = $waitText
    'Exclusions found' = Join-Values $record.exclusions
    'Exclusions removed' = $removedText
    'Exclusions left' = Join-Values $record.exclusions_after
    'Archive scanning disabled' = "$($record.archive_scanning_disabled)"
    'EICAR control' = $controlText
    'Probe scan' = $scanText
    'Warnings' = Join-Values $warnings
  }
  $lines = @('### Microsoft Defender probe', '', '| Check | Result |', '| --- | --- |')
  foreach ($row in $rows.GetEnumerator()) {
    $value = ([string]$row.Value).Replace('|', '\|').Replace("`r", ' ').Replace("`n", ' ')
    $lines += "| $($row.Key) | $value |"
  }
  $lines + ''
}

if (-not $probing) {
  Invoke-DefenderScan
  exit 0
}
try { Invoke-DefenderScan } catch { Write-Problem "The Microsoft Defender probe stopped early: $_" }
try {
  Write-Host 'Microsoft Defender probe record:'
  Write-Host (ConvertTo-Json -InputObject $record -Depth 5)
  Save-Record
  if ($env:GITHUB_STEP_SUMMARY) { Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Value (Get-ProbeSummary) -Encoding utf8 }
} catch {
  Write-Host "::warning::The Microsoft Defender probe could not report its record: $_"
}
exit 0
