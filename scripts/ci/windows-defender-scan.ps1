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
# A signature update can leave Defender briefly down: on the hosted runner
# Update-MpSignature has failed with "The remote procedure call failed", the
# next Get-MpComputerStatus has thrown "Provider load failure" or answered
# with the engine not running (AMRunningMode "Not running", engine 0.0.0.0),
# and the engine has stopped in the middle of the scans (MpCmdRun "hr =
# 0x800106ba", the RPC server is unavailable). So the script waits until the
# WinDefend service is Running and Get-MpComputerStatus reports the service,
# the antivirus and an engine running, asking every -StatusPollSeconds (5 s).
# All waits together get at most -StatusWaitSeconds (600 s for a release,
# 180 s for the probe, inside its 5-minute step). After -StatusRecoverSeconds
# (60 s) of a wait it tries once to bring Defender back: it starts a stopped
# WinDefend service, or else runs MpCmdRun -SignatureUpdate. After a failed
# update that Defender recovered from, it updates and waits once more. When
# a scan fails because the engine went away, it waits, runs the EICAR control
# again, and scans that file once more; this happens once per run. A restart
# fails the scan in flight and takes longer than the gap between two scans,
# so every clean result comes from an engine run that detected the control
# (a restart after the last scan changes nothing). The record keeps each wait's
# attempts, seconds, service state, last error and recovery step. If Defender
# does not come back in time, the build fails naming what it last saw.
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
  # The tests shorten the waits; the workflows use the defaults.
  [ValidateRange(0, 1800)] [double] $StatusWaitSeconds,
  [ValidateRange(0.01, 60)] [double] $StatusPollSeconds = 5,
  [ValidateRange(0, 600)] [double] $StatusRecoverSeconds = 60
)
$ErrorActionPreference = 'Stop'
# Exit codes are checked explicitly below.
$PSNativeCommandUseErrorActionPreference = $false
$probing = $PSCmdlet.ParameterSetName -eq 'Probe'
if (-not $PSBoundParameters.ContainsKey('StatusWaitSeconds')) { $StatusWaitSeconds = if ($probing) { 180 } else { 600 } }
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
  scan_recovery = $null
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
  # "hr = 0x800106ba" (or 0x800706ba): the RPC server, the engine, is gone.
  $gone = @(if ($code -ne 0 -and -not $names.Count) { $lines | Where-Object { $_ -match 'hr\s*=\s*0x800[17]06ba' } })
  @{ Code = $code; Threats = $names; EngineGone = $(if ($gone.Count) { $gone[0].Trim() } else { $null }) }
}

# Writes the EICAR file into a fresh $Root, scans it and removes it. MpCmdRun
# exits 2 and names the EICAR threat; exit 2 without that name is a scan
# error, which shows nothing was examined.
function Invoke-Control([string] $Root) {
  $control = [ordered]@{ file = $null; defender_exit = $null; threats = @(); detected = $false; error = $null }
  try {
    New-Item -ItemType Directory -Force $Root | Out-Null
    $controlFile = Join-Path $Root 'eicar-control.txt'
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
    Remove-Item -LiteralPath $Root -Recurse -Force -ErrorAction SilentlyContinue
  }
  if (Test-Path -LiteralPath $Root) { Write-Warning "Could not remove the control directory $Root" }
  $control
}

function Get-ControlProblem($Control, [string] $When) {
  $reason = if ($Control.error) { $Control.error }
    elseif ($Control.defender_exit -eq 2) { "MpCmdRun exit 2 without an EICAR detection in its output" }
    else { "MpCmdRun exit $($Control.defender_exit)" }
  "Microsoft Defender did not detect the EICAR control file$When ($reason; exclusions: $(Join-Values $record.exclusions_after)); a clean scan would not show that the files were examined"
}

function Save-Record {
  if (-not $Output) { return }
  New-Item -ItemType Directory -Force (Split-Path $Output) | Out-Null
  ConvertTo-Json -InputObject $record -Depth 5 | Set-Content -Encoding utf8 $Output
}

# Whether a status shows Defender able to scan: the service and the
# antivirus enabled and an engine loaded and running.
function Test-DefenderRunning($Status) {
  $Status -and $Status.AMServiceEnabled -and $Status.AntivirusEnabled -and "$($Status.AMRunningMode)" -ne 'Not running' -and
    $Status.AMEngineVersion -and "$($Status.AMEngineVersion)" -ne '0.0.0.0'
}

function Get-StatusText($Status) {
  "AMServiceEnabled=$($Status.AMServiceEnabled), AntivirusEnabled=$($Status.AntivirusEnabled), " +
    "AMRunningMode=$($Status.AMRunningMode), AMEngineVersion=$($Status.AMEngineVersion)"
}

# Asks until the WinDefend service is Running and Get-MpComputerStatus shows
# Defender running, or this run's waiting time is used up. Returns the
# running status; at the deadline, the last status that answered (not
# running), or $null if none did. After -StatusRecoverSeconds of waiting it
# tries once to bring Defender back, without touching any setting: it starts
# a stopped WinDefend service, or else asks MpCmdRun for a signature update,
# which reloads the engine. The record keeps the attempts, the seconds, the
# last service state, the last error seen (also when a later attempt
# succeeded) and the recovery step.
function Wait-DefenderStatus([string] $After) {
  $wait = [ordered]@{ after = $After; attempts = 0; seconds = $null; service = $null; error = $null; answered = $false
    running = $false; recovery = $null }
  $used = 0
  foreach ($earlier in $record.status_waits) { $used += $earlier.seconds }
  $record.status_waits += $wait
  $started = Get-Date
  $deadline = $started.AddSeconds([math]::Max(0, $StatusWaitSeconds - $used))
  $answer = $null
  while ($true) {
    $wait.attempts += 1
    $status = $null
    try { $wait.service = "$((Get-Service -Name WinDefend).Status)" } catch { $wait.service = "unknown: $_" }
    try {
      $status = Get-MpComputerStatus
      if (-not $status) { $wait.error = 'Get-MpComputerStatus returned nothing' }
    } catch { $wait.error = "$_" }
    if ($status) {
      $answer = $status
      $wait.answered = $true
      if ($wait.service -ne 'Running') { $wait.error = "the WinDefend service is $($wait.service)" }
      elseif (-not (Test-DefenderRunning $status)) { $wait.error = "Defender is not running ($(Get-StatusText $status))" }
      else { $wait.running = $true }
    }
    if ($wait.running -or (Get-Date) -ge $deadline) { break }
    Write-Host "Microsoft Defender is not ready yet (attempt $($wait.attempts), WinDefend $($wait.service)): $($wait.error)"
    if (-not $wait.recovery -and ((Get-Date) - $started).TotalSeconds -ge $StatusRecoverSeconds) {
      if ($wait.service -eq 'Stopped') {
        Write-Host 'Starting the stopped WinDefend service'
        try { Start-Service -Name WinDefend; $wait.recovery = 'Start-Service WinDefend: started' } catch {
          $wait.recovery = "Start-Service WinDefend: $_"
        }
      } else {
        # The update gets only the time left in this run's wait; one that
        # runs past it is stopped with its children.
        $left = [math]::Floor(($deadline - (Get-Date)).TotalMilliseconds)
        Write-Host "Asking MpCmdRun for a signature update, which reloads the engine (at most $([math]::Round($left / 1000, 1)) s)"
        try {
          $update = Start-Process -FilePath $scanner -ArgumentList '-SignatureUpdate' -NoNewWindow -PassThru
          $null = $update.Handle
          if ($update.WaitForExit([int][math]::Max(0, $left))) {
            $wait.recovery = "MpCmdRun -SignatureUpdate: exit $($update.ExitCode)"
          } else {
            if (-not $update.HasExited) { $update.Kill($true) }
            $wait.recovery = "MpCmdRun -SignatureUpdate: stopped at the deadline"
          }
        } catch { $wait.recovery = "MpCmdRun -SignatureUpdate: $_" }
      }
    }
    $left = ($deadline - (Get-Date)).TotalMilliseconds
    Start-Sleep -Milliseconds ([int][math]::Max(0, [math]::Min($StatusPollSeconds * 1000, $left)))
  }
  $wait.seconds = [math]::Round(((Get-Date) - $started).TotalSeconds, 1)
  if ($wait.running -and $wait.attempts -gt 1) {
    Write-Host "Microsoft Defender is running after $($wait.attempts) attempts in $($wait.seconds) s"
  }
  if ($wait.running) { $status } else { $answer }
}

function Get-WaitText($Wait) {
  "$($Wait.attempts) attempt(s) in $($Wait.seconds) s after the $($Wait.after), WinDefend service: $($Wait.service), " +
    "recovery: $(if ($Wait.recovery) { $Wait.recovery } else { 'none' }), last error: $($Wait.error)"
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
  if ($record.status_waits[-1].running -and $record.signature_update_error) {
    $record.signature_update_retried = $true
    $retryStarted = Get-Date
    try { Update-MpSignature } catch {
      $record.signature_update_retry_error = "$_"
      Write-Warning "Defender signature update failed again; scanning with the installed signatures: $_"
    }
    $record.signature_update_retry_seconds = [math]::Round(((Get-Date) - $retryStarted).TotalSeconds, 1)
    $status = Wait-DefenderStatus 'signature update retry'
  }
  $wait = $record.status_waits[-1]
  if (-not $status) {
    Stop-Scan "Microsoft Defender did not answer ($(Get-WaitText $wait)); the packages were not scanned"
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
  if (-not $wait.running) {
    Stop-Scan ("Microsoft Defender is unavailable (AMServiceEnabled=$($status.AMServiceEnabled), AntivirusEnabled=$($status.AntivirusEnabled)); " +
      "AMRunningMode=$($status.AMRunningMode), AMEngineVersion=$($status.AMEngineVersion), $(Get-WaitText $wait); the packages were not scanned")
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

  # Positive control, before any clean result counts.
  $control = Invoke-Control $controlRoot
  $record.control = $control
  if (-not $control.detected) {
    if (-not $probing) { Save-Record }
    Stop-Scan (Get-ControlProblem $control '')
  }

  $results = [System.Collections.Generic.List[object]]::new()
  foreach ($file in $files) {
    Write-Host "Scanning $($file.Name)"
    $scan = Invoke-FileScan $file.Path
    # The engine went away during this scan, so it restarted. Once per run:
    # wait for it, run the control again (the files after this one are
    # scanned by the new engine run, which must detect it too), then scan
    # this file again. A file that still fails is a failed scan.
    if ($scan.EngineGone -and -not $record.scan_recovery) {
      $recovery = [ordered]@{ file = $file.Name; defender_exit = $scan.Code; error = $scan.EngineGone; engine = $null
        signatures = $null; control = $null; retry_exit = $null }
      $record.scan_recovery = $recovery
      Write-Host "Microsoft Defender stopped while scanning $($file.Name) ($($scan.EngineGone)); waiting for it to run again"
      $again = Wait-DefenderStatus "scan failure of $($file.Name)"
      if ($record.status_waits[-1].running) {
        $recovery.engine = $again.AMEngineVersion
        $recovery.signatures = $again.AntivirusSignatureVersion
        $recovery.control = Invoke-Control $controlRoot
        if (-not $recovery.control.detected) {
          $record.files = @($results)
          if (-not $probing) { Save-Record }
          Stop-Scan (Get-ControlProblem $recovery.control ' after Defender restarted')
        } else {
          Write-Host "Scanning $($file.Name) again"
          $scan = Invoke-FileScan $file.Path
          $recovery.retry_exit = $scan.Code
        }
      } else {
        Write-Problem "Microsoft Defender did not run again after stopping while scanning $($file.Name) ($(Get-WaitText $record.status_waits[-1]))"
      }
    }
    # Not every bundled file is a signable format; record why, without failing.
    try { $signature = "$((Get-AuthenticodeSignature $file.Path).Status)" } catch { $signature = "unavailable: $_" }
    $results.Add([ordered]@{
      file = $file.Name
      sha256 = (Get-FileHash $file.Path -Algorithm SHA256).Hash.ToLower()
      authenticode = $signature
      defender_exit = $scan.Code
      threats = $scan.Threats
    })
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
    # After an engine restart the files from the retried one on were scanned
    # by the restarted engine, whose versions may differ.
    $restarted = if ($record.scan_recovery -and $record.scan_recovery.control) {
      "; from $($record.scan_recovery.file) on, after an engine restart: Defender $($record.scan_recovery.engine), signatures $($record.scan_recovery.signatures)"
    } else { '' }
    Write-Host "Microsoft Defender $($status.AMEngineVersion), signatures $($status.AntivirusSignatureVersion)$($restarted): no threats in $($results.Count) files"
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
    $state = if ($_.running) { 'running' } elseif ($_.answered) { 'not running' } else { 'no answer' }
    $last = if ($_.error) { ", last error: $($_.error)" } else { '' }
    $tried = if ($_.recovery) { ", recovery: $($_.recovery)" } else { '' }
    "after the $($_.after): $state, $($_.attempts) attempt(s) in $($_.seconds) s$tried$last"
  })
  $recovery = $record.scan_recovery
  $recoveryText = if (-not $recovery) { 'none' }
    elseif (-not $recovery.control) { "$($recovery.file): $($recovery.error); Defender did not run again" }
    elseif (-not $recovery.control.detected) { "$($recovery.file): $($recovery.error); EICAR control not detected afterwards" }
    else { "$($recovery.file): $($recovery.error); engine $($recovery.engine), signatures $($recovery.signatures) afterwards; EICAR control detected again, rescan MpCmdRun exit $($recovery.retry_exit)" }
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
    'Engine stopped during the scans' = $recoveryText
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
