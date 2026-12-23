# Called with a running PR-built engine on its isolated test pipe.
param([string]$Docker, [string]$Root)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$distro = 'Development138'
$image = 'docker:28-cli'
& $Docker pull $image
# Directory times in a docker import archive survive the WSL 2 engine's layer unpack (#78).
python "$PSScriptRoot/import-directory-times.py" - $image --docker $Docker
$id = (& $Docker create $image docker --version).Trim()
try { & $Docker export --output "$Root\development.tar" $id } finally { & $Docker rm $id }
wsl.exe --import $distro "$Root\development" "$Root\development.tar" --version 2
try {
    wsl.exe -d $distro -u root -- adduser -D -u 1001 builder
    wsl.exe -d $distro -u root -- sh -ec 'printf "[user]\ndefault=builder\n" > /etc/wsl.conf'
    wsl.exe -d $distro -u builder -- sh -ec 'echo distro-local > /home/builder/fixture'
    # WSL reads the default user from wsl.conf when the distribution starts.
    wsl.exe --terminate $distro
    $defaultUser = (wsl.exe -d $distro -- id -un).Trim()
    if ($defaultUser -ne 'builder') { throw "Unexpected default distro user $defaultUser" }
    $test = Join-Path $env:RUNNER_TEMP 'windows-X64\wsl-settings-test.exe'
    function Set-Integration([string]$mode) {
        $env:ASAGIRI_TEST_DISTRO_SETTING = $mode
        $output = & $test --exact wslconfig::native_integration::change_development138_setting --ignored --nocapture
        $output | Write-Host
        if (($output -join "`n") -notmatch '1 passed; 0 failed') { throw 'Settings test did not execute' }
    }
    $clientArtifact = (Join-Path $env:RUNNER_TEMP 'linux-X64/asagiri').Replace('\','/')
    $clientPath = (wsl.exe -d $distro -u root -- wslpath -a $clientArtifact).Trim()
    wsl.exe -d $distro -u root -- cp $clientPath /usr/local/bin/asagiri
    wsl.exe -d $distro -u root -- chmod 755 /usr/local/bin/asagiri
    function Read-DistroBind {
        $uid = (wsl.exe -d $distro -u builder -- id -u).Trim()
        if ($uid -ne '1001') { throw "Unexpected client uid $uid" }
        $version = wsl.exe -d $distro -u builder -- env -u ASAGIRI_SOCKET -u DOCKER_HOST -u DOCKER_CONTEXT /usr/local/bin/asagiri version --format '{{.Server.Version}}'
        if (($version -join "`n").Trim() -ne (& $Docker version --format '{{.Server.Version}}').Trim()) {
            throw "The Linux client did not discover the integrated engine: $version"
        }
        # Capture the effective WSL login groups and permissions on every socket ancestor.
        # These observations survive fixture cleanup if the following Docker command fails.
        wsl.exe -d $distro -u builder -- id
        wsl.exe -d $distro -u root -- stat -c '%a %u:%g %n' /mnt /mnt/wsl /mnt/wsl/asagiri /mnt/wsl/asagiri/sockets /mnt/wsl/asagiri/sockets/Development138 /mnt/wsl/asagiri/sockets/Development138/docker.sock
        $text = wsl.exe -d $distro -u builder -- docker --context asagiri run --rm --network none --mount 'type=bind,src=/home/builder/fixture,dst=/fixture,readonly' $image cat /fixture
        if (($text -join "`n").Trim() -ne 'distro-local') { throw "Wrong distro bind contents: $text" }
    }
    Set-Integration on
    Read-DistroBind
    $compose = @('-d', $distro, '-u', 'builder', '--cd', '/home/builder', '--', 'docker', '--context', 'asagiri', 'compose', '-p', 'wslpathproof')
    wsl.exe -d $distro -u builder -- sh -ec 'echo "services: {test: {image: docker:28-cli, command: sleep 120}}" > /home/builder/compose.yaml'
    try {
        wsl.exe @compose up -d
        $result = & $test read_development138_compose_file --ignored --nocapture
        $result | Write-Host
        if (($result -join "`n") -notmatch '1 passed; 0 failed') { throw 'WSL Compose dashboard file read did not execute' }
    } finally { wsl.exe @compose down }
    wsl.exe --shutdown
    $restored = $false
    for ($i = 0; $i -lt 35; $i++) {
        try { & $Docker info --format '{{.ServerVersion}}'; Read-DistroBind; $restored = $true; break } catch { Start-Sleep -Seconds 2 }
    }
    if (!$restored) { throw 'Ordinary-user distro bind did not recover after WSL shutdown' }
    # End the settings process after recording the disable, before cleanup.
    # A new process runs the normal background reconnect path.
    Set-Integration interrupt-off
    Set-Integration reconnect
    wsl.exe -d $distro -u builder -- sh -ec 'test ! -L /var/run/docker.sock && test ! -S /mnt/wsl/asagiri/sockets/Development138/docker.sock && ! grep -Fq " /mnt/wsl/asagiri/roots/Development138 " /proc/mounts'
    Set-Integration on
    Read-DistroBind
    # Check independent selections through Settings using two real WSL distros.
    $second = 'Build138'
    wsl.exe --import $second "$Root\build138" "$Root\development.tar" --version 2
    try {
        Set-Integration second-on
        $secondSocket = '/mnt/wsl/asagiri/sockets/Build138/docker.sock'
        $before = (wsl.exe -d $second -u root -- stat -c '%i:%g:%a' $secondSocket).Trim()
        Set-Integration off
        wsl.exe -d $distro -u builder -- sh -ec 'test ! -L /var/run/docker.sock && test ! -S /mnt/wsl/asagiri/sockets/Development138/docker.sock'
        $after = (wsl.exe -d $second -u root -- stat -c '%i:%g:%a' $secondSocket).Trim()
        if ($before -ne $after) { throw "Second listener changed from $before to $after" }
        wsl.exe -d $second -u root -- docker -H "unix://$secondSocket" info --format '{{.ServerVersion}}'
        Set-Integration on
        wsl.exe --import Fault138 "$Root\fault138" "$Root\development.tar" --version 2
        try {
            # A regular file blocks creation of the third guest's shared root directory.
            wsl.exe -d Fault138 -u root -- touch /mnt/wsl/asagiri/roots/Fault138
            Set-Integration failed-peer-off
            wsl.exe -d $distro -u builder -- sh -ec 'test ! -L /var/run/docker.sock && test ! -S /mnt/wsl/asagiri/sockets/Development138/docker.sock && ! grep -Fq " /mnt/wsl/asagiri/roots/Development138 " /proc/mounts'
            if ((wsl.exe -d $second -u root -- stat -c '%i:%g:%a' $secondSocket).Trim() -ne $before) { throw 'Healthy peer listener changed after failed setup' }
            wsl.exe -d $second -u root -- docker -H "unix://$secondSocket" info --format '{{.ServerVersion}}'
            wsl.exe -d Fault138 -u root -- rm /mnt/wsl/asagiri/roots/Fault138
            Set-Integration forget-failed-peer
        } finally {
            wsl.exe --unregister Fault138
        }
        Set-Integration second-off
    } finally {
        wsl.exe --unregister $second
    }
} finally {
    wsl.exe --unregister $distro
}
