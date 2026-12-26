# Starts the unpacked Windows app with test data only and opens a WebView2 debug port.
# Example: ./start.ps1 -Exe <folder>\mini-diarium.exe -Profile <test folder>\profile-1 -Port 9333
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$Profile,
    [int]$Port = 9333
)
$ErrorActionPreference = 'Stop'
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
    $journal = @{ id = 'test-journal'; name = 'Test'; path = (Join-Path $root 'journals') }
    New-Item -ItemType Directory -Force $app, $journal.path | Out-Null
    @{ journals = @($journal); active_journal_id = $journal.id } | ConvertTo-Json -Depth 4 | Set-Content $config
}
$settings = @{
    MINI_DIARIUM_APP_DIR                 = $app
    MINI_DIARIUM_WEBVIEW_DATA_DIR        = Join-Path $root 'webview'
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=$Port"
}
$process = Start-Process -FilePath $Exe -Environment $settings -PassThru `
    -RedirectStandardOutput (Join-Path $root 'app.out.log') -RedirectStandardError (Join-Path $root 'app.err.log')
$process.Id
