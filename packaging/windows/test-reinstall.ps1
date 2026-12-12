# S-336. Run the exact Setup.exe that will be uploaded. Velopack also changes the
# user's registry and shortcuts, so a temp install path alone is insufficient.
param(
    [Parameter(Mandatory)][ValidateSet('x64', 'arm64')][string]$Arch,
    [switch]$Canary
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (-not $IsWindows -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or -not $env:RUNNER_TEMP) {
    throw 'Run this test only on a disposable GitHub-hosted Windows runner.'
}

$id = if ($Canary) { 'saito-canary' } else { 'saito' }
$setup = (Resolve-Path "$PSScriptRoot\..\..\target\package\windows\$Arch\releases\$id-win-$Arch-Setup.exe").Path
$fixture = Join-Path $env:RUNNER_TEMP "Saito S-336 $([guid]::NewGuid())"
$install = Join-Path $fixture '游戏 Saito'
$data = Join-Path $install 'data'
$env:APPDATA = Join-Path $fixture 'Roaming'
$profileDir = Join-Path $env:APPDATA $id
$pointer = Join-Path $profileDir 'data-dir.txt'
$program = Join-Path $install 'current\saito.exe'
$marker = Join-Path $install 'current\old-install.marker'

function Invoke-SaitoSetup {
    $process = Start-Process -FilePath $setup -ArgumentList "--silent --installto `"$install`"" -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "Setup exited with code $($process.ExitCode)" }
    if (-not (Test-Path -LiteralPath $program -PathType Leaf) -or (Test-Path -LiteralPath $marker)) {
        throw 'Setup did not replace the old application.'
    }
}

New-Item -ItemType Directory -Path $profileDir | Out-Null
Invoke-SaitoSetup

# Reproduce the legacy opt-in layout even though new installs default to AppData.
New-Item -ItemType Directory -Path "$data\builds\exe3", "$data\replays" | Out-Null
[IO.File]::WriteAllText($pointer, "$data`r`n")
[IO.File]::WriteAllBytes("$data\builds\exe3\卡组.saitotactic", [byte[]](0, 255, 1))
[IO.File]::WriteAllBytes("$data\replays\old.saitoreplay", [byte[]](24, 0, 120))
[IO.File]::WriteAllText("$data\unknown.txt", 'Preserve files outside the known formats too.')

foreach ($round in 1, 2) {
    # A stale restore from the first run must also fail the second run.
    [IO.File]::WriteAllText("$data\settings.toml", "favorite_music = [`"exe3/$round`"]")
    [IO.File]::WriteAllText($marker, 'Must disappear on reinstall.')
    $before = Get-ChildItem -LiteralPath $data -Recurse -File -Force | Get-FileHash -Algorithm SHA256
    $paths = @($program, $pointer) | Get-FileHash -Algorithm SHA256
    Invoke-SaitoSetup
    foreach ($file in @($before) + @($paths)) {
        if ((Get-FileHash -LiteralPath $file.Path -Algorithm SHA256).Hash -ne $file.Hash) {
            throw "Reinstall $round changed $($file.Path)"
        }
    }
    Write-Output "S-336: $id $Arch reinstall $round preserved the profile and pointer."
}
