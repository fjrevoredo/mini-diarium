# Starts the unpacked Windows app with test data only and opens a WebView2 debug port.
# Needs PowerShell 7.4 or later. Prints the process id when the window and the debug port are ready.
# Example: ./start.ps1 -Exe <folder>\mini-diarium.exe -Profile <test folder>\profile-1 -Port 9333
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$Profile,
    [int]$Port = 9333
)
$ErrorActionPreference = 'Stop'
if ($PSVersionTable.PSVersion -lt [version]'7.4') { throw 'PowerShell 7.4 or later is necessary.' }
if (Get-Process mini-diarium -ErrorAction SilentlyContinue) {
    throw 'Fenmark already runs. It can be the session of the maintainer. Ask before you close it.'
}
if (Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue) {
    throw "Port $Port is in use."
}
$root = (New-Item -ItemType Directory -Force $Profile).FullName
$app = Join-Path $root 'app'
$config = Join-Path $app 'config.json'
if (-not (Test-Path $config)) {
    # A registered journal without a file opens the creation screen, so no native save dialog is necessary.
    # The app makes ids of 16 hexadecimal digits, and a selected backup folder refuses an id with a hyphen.
    $journal = @{ id = 'a1b2c3d4e5f60708'; name = 'Test'; path = (Join-Path $root 'journals') }
    New-Item -ItemType Directory -Force $app, $journal.path | Out-Null
    @{ journals = @($journal); active_journal_id = $journal.id } | ConvertTo-Json -Depth 4 | Set-Content $config
}
$settings = @{
    # An inherited value would open a different folder or switch parts of the app off.
    MINI_DIARIUM_DATA_DIR                = $null
    MINI_DIARIUM_E2E                     = $null
    MINI_DIARIUM_APP_DIR                 = $app
    MINI_DIARIUM_WEBVIEW_DATA_DIR        = Join-Path $root 'webview'
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port"
}
$process = Start-Process -FilePath $Exe -Environment $settings -PassThru `
    -RedirectStandardOutput (Join-Path $root 'app.out.log') -RedirectStandardError (Join-Path $root 'app.err.log')
$end = (Get-Date).AddSeconds(30)
for (;;) {
    $process.Refresh()
    if ($process.HasExited) { throw "Fenmark stopped with code $($process.ExitCode)." }
    if ($process.MainWindowHandle -ne 0) {
        try { if ((Invoke-RestMethod "http://127.0.0.1:$Port/json/list").url -like 'http://tauri.localhost*') { break } } catch { }
    }
    if ((Get-Date) -gt $end) { Stop-Process -Id $process.Id; throw 'The window or the debug port did not become ready.' }
    Start-Sleep -Milliseconds 200
}
$process.Id
