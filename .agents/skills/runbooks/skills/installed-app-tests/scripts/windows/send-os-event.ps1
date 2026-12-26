# Sends the Windows message for a session lock or a suspend to one Fenmark process.
# The real screen does not lock and the computer does not sleep.
# Prints "ready", then reads one event name for each line of the standard input until the input ends.
param([Parameter(Mandatory)][int]$ProcessId)
$ErrorActionPreference = 'Stop'
$process = Get-Process -Id $ProcessId
if ($process.ProcessName -ne 'mini-diarium') { throw 'This process is not Fenmark.' }
if ($process.MainWindowHandle -eq 0) { throw 'The process has no main window.' }
Add-Type -Namespace Fenmark -Name Native -MemberDefinition @"
[DllImport("user32.dll", SetLastError = true)]
public static extern bool PostMessage(System.IntPtr hWnd, uint msg, System.IntPtr wParam, System.IntPtr lParam);
"@
# WM_WTSSESSION_CHANGE = 0x02B1 (7 = lock, 8 = unlock); WM_POWERBROADCAST = 0x0218 (4 = suspend).
# "control" is an unlock message, which must not lock the journal.
$events = @{ lock = 0x02B1, 7; suspend = 0x0218, 4; control = 0x02B1, 8 }
[Console]::Out.WriteLine('ready')
while ($null -ne ($name = [Console]::In.ReadLine())) {
    if (-not $events.ContainsKey($name)) { throw "Unknown event: $name" }
    $message, $value = $events[$name]
    if (-not [Fenmark.Native]::PostMessage($process.MainWindowHandle, $message, $value, 0)) {
        throw "PostMessage failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
    }
    [Console]::Out.WriteLine("sent $name")
}
