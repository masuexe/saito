# Run on a Windows desktop with an audio device. A shutdown panic can still return exit code 0.
param([Parameter(Mandatory)][string]$Executable, [ValidateRange(0, 60000)][int]$DelayMs = 2000)
$ErrorActionPreference = 'Stop'
$source = Get-Item -LiteralPath $Executable
$runDir = "saito-close-" + [Guid]::NewGuid().ToString("N")
$root = Join-Path ([IO.Path]::GetTempPath()) $runDir
$null = New-Item -ItemType Directory -Path $root
try {
    # Run outside any installed updater layout. Canary also looks for Stable under APPDATA.
    $exe = Join-Path $root 'saito.exe'
    Copy-Item -LiteralPath $source.FullName -Destination $exe
    $info = [Diagnostics.ProcessStartInfo]::new($exe)
    $info.WorkingDirectory = $root
    $info.UseShellExecute = $false
    foreach ($key in @($info.EnvironmentVariables.Keys)) {
        if ($key -like 'SAITO_*') { $info.EnvironmentVariables.Remove($key) }
    }
    $info.EnvironmentVariables['APPDATA'] = $root
    $info.EnvironmentVariables['LOCALAPPDATA'] = $root
    $info.EnvironmentVariables['SAITO_DATA'] = Join-Path $root 'data'
    $log = Join-Path $root 'saito.log'
    $info.EnvironmentVariables['SAITO_LOG'] = $log
    $start = Get-Date
    $app = [Diagnostics.Process]::Start($info)
    try {
        while (!$app.HasExited -and $app.MainWindowTitle -notmatch 'saito') {
            if ((Get-Date) -gt $start.AddSeconds(60)) { throw 'Main window timed out' }
            Start-Sleep -Milliseconds 100
            $app.Refresh()
        }
        Start-Sleep -Milliseconds $DelayMs
        if ($app.HasExited) { throw "App exited before close with code $($app.ExitCode)" }
        if (!$app.CloseMainWindow()) { throw 'Could not close the main window' }
        if (!$app.WaitForExit(20000)) { throw 'Shutdown timed out' }
        if ($app.ExitCode -ne 0) { throw "Exit code $($app.ExitCode)" }
        # Windows may report the fault after the process handle has signaled.
        Start-Sleep -Seconds 3
        if ((Test-Path -LiteralPath $log) -and (Select-String -LiteralPath $log -Pattern 'panic:' -Quiet)) {
            throw 'Panic recorded in saito.log'
        }
        $events = Get-WinEvent -LogName Application -MaxEvents 300
        foreach ($event in $events) {
            if ($event.TimeCreated -lt $start) { break }
            # TEMP can contain short names while Windows logs the expanded path.
            if ($event.Id -eq 1000 -and $event.ProviderName -eq 'Application Error' -and
                $event.Properties.Count -gt 10 -and $event.Properties[10].Value -like "*\$runDir\saito.exe") {
                throw 'Windows recorded an application fault'
            }
        }
        Write-Output "PASS: clean window close after $DelayMs ms"
    } finally {
        if (!$app.HasExited) { $app.Kill(); $app.WaitForExit() }
        $app.Dispose()
    }
} finally {
    Remove-Item -LiteralPath $root -Recurse -Force
}
