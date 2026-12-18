# Scans the Windows release packages with Microsoft Defender before upload.
# The MSI and launchers are not Authenticode signed, so Defender judges them
# by content alone. The build fails if Defender reports a threat in the MSI,
# the zip or any bundled file, or if Defender is unavailable: a release is
# never shown as scanned when it was not. The JSON record keeps the engine
# and signature versions, and each file's SHA-256, Authenticode status and
# scan result.
param(
  [Parameter(Mandatory)] [string] $Packages,
  [Parameter(Mandatory)] [string] $Bundle,
  [Parameter(Mandatory)] [string] $Output
)
$ErrorActionPreference = 'Stop'
# Exit codes are checked explicitly below.
$PSNativeCommandUseErrorActionPreference = $false

$updateError = $null
try { Update-MpSignature } catch {
  $updateError = "$_"
  Write-Warning "Defender signature update failed; scanning with the installed signatures: $updateError"
}
$status = Get-MpComputerStatus
$status | Select-Object AMServiceEnabled, AntivirusEnabled, RealTimeProtectionEnabled, AMEngineVersion,
  AntivirusSignatureVersion, AntivirusSignatureLastUpdated | Format-List | Out-Host
if (-not $status.AMServiceEnabled -or -not $status.AntivirusEnabled) {
  Write-Host "::error::Microsoft Defender is unavailable (AMServiceEnabled=$($status.AMServiceEnabled), AntivirusEnabled=$($status.AntivirusEnabled)); the packages were not scanned"
  throw 'Microsoft Defender is unavailable'
}
$scanner = Join-Path $env:ProgramFiles 'Windows Defender/MpCmdRun.exe'

$bundleRoot = (Resolve-Path $Bundle).Path
$files = @(Get-ChildItem $Packages -File | ForEach-Object { @{ Name = "packages/$($_.Name)"; Path = $_.FullName } }) +
  @(Get-ChildItem $bundleRoot -File -Recurse | ForEach-Object {
    @{ Name = "bundle/" + [IO.Path]::GetRelativePath($bundleRoot, $_.FullName).Replace('\', '/'); Path = $_.FullName }
  })
foreach ($required in @('packages/*.msi', 'packages/*.zip', 'bundle/asagiri-win.exe', 'bundle/bin/asagiri.exe')) {
  if (-not ($files | Where-Object { $_.Name -like $required })) {
    Write-Host "::error::Nothing to scan matches $required"
    throw "Nothing to scan matches $required"
  }
}

$results = foreach ($file in $files) {
  Write-Host "Scanning $($file.Name)"
  & $scanner -Scan -ScanType 3 -File $file.Path -DisableRemediation | Out-Host
  $code = $LASTEXITCODE
  # Not every bundled file is a signable format; record why, without failing.
  try { $signature = "$((Get-AuthenticodeSignature $file.Path).Status)" } catch { $signature = "unavailable: $_" }
  [ordered]@{
    file = $file.Name
    sha256 = (Get-FileHash $file.Path -Algorithm SHA256).Hash.ToLower()
    authenticode = $signature
    defender_exit = $code
  }
}
New-Item -ItemType Directory -Force (Split-Path $Output) | Out-Null
[ordered]@{
  engine = $status.AMEngineVersion
  signatures = $status.AntivirusSignatureVersion
  signatures_updated = if ($status.AntivirusSignatureLastUpdated) { $status.AntivirusSignatureLastUpdated.ToUniversalTime().ToString('o') } else { $null }
  signature_update_error = $updateError
  real_time_protection = $status.RealTimeProtectionEnabled
  files = @($results)
} | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 $Output

# MpCmdRun exits 2 when it finds a threat (remediation is disabled, so the
# file stays in place for inspection); any other non-zero code is a failed scan.
$threats = @($results | Where-Object { $_.defender_exit -eq 2 })
$failed = @($results | Where-Object { $_.defender_exit -ne 0 -and $_.defender_exit -ne 2 })
foreach ($result in $threats) { Write-Host "::error::Microsoft Defender reported a threat in $($result.file) ($($result.sha256))" }
foreach ($result in $failed) { Write-Host "::error::Microsoft Defender could not scan $($result.file) (MpCmdRun exit $($result.defender_exit))" }
if ($threats -or $failed) {
  throw "Defender scan failed: $($threats.Count) threat(s), $($failed.Count) failed scan(s) in $($results.Count) files; see $Output"
}
Write-Host "Microsoft Defender $($status.AMEngineVersion), signatures $($status.AntivirusSignatureVersion): no threats in $($results.Count) files"
