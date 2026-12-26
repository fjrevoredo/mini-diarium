# Windows method

## Machine

The app window opens on the desktop of the maintainer. Tell them first. The checks do not lock the real screen.

The tools need PowerShell 7.4 or later (`pwsh`) and Node.js 22 or later.

The app writes `%APPDATA%\com.minidiarium\.window-state.json` although `MINI_DIARIUM_APP_DIR` is set. An installed Fenmark uses the same file for its window position. Copy the file before the run and put it back at the end.

## Start

1. Unpack the MSI without an installation: `msiexec /a <file.msi> /qn TARGETDIR=<absolute folder>`. The program is then `<absolute folder>\PFiles\Fenmark\mini-diarium.exe`.
2. Go to `scripts/windows/` and start the program with test data only. The script refuses to start when Fenmark already runs:

   ```powershell
   $id = ./start.ps1 -Exe <program> -Profile <test folder>\p1 -Port 9333
   ```

   It opens a WebView2 debug port for this process and registers one journal without a file. The app then shows **Create a new journal here**, so no native save dialog is necessary. The log is in the profile folder.

The program in the MSI is not byte-identical to the one in the Microsoft Store payload. Test the installer that you report.

## Tools

| Tool | Use |
|---|---|
| [`app.mjs`](scripts/windows/app.mjs) | Import it in a test script: `connect(port)` gives `click`, `type`, `fill`, `wait`, `run`, and `screenshot`. |
| [`send-os-event.ps1`](scripts/windows/send-os-event.ps1) | Sends the window message for a session lock (`lock`), a suspend (`suspend`), or an unlock (`control`). |
| [`lock-check.mjs`](scripts/windows/lock-check.mjs) | The complete check D1: `node lock-check.mjs $id 9333 <screenshot folder>`. It needs a new profile. |

`agent-browser connect 9333` also works for a check without a script. Recipes for selectors, preferences, and imports are in the [`tauri-agent-dev`](../../../tauri-agent-dev/SKILL.md) skill. They apply to the installed app after the start above.

## Methods

| Check | Method | Proven |
|---|---|---|
| D1 | `lock-check.mjs` | Yes, 0.11.0: 10 locks and 3 suspends, 2 to 12 ms after the text |
| D2 | `const os = await osEvents(id)` before the import, then `await os.send('lock')` while it shows progress | The event is proven, the import is not |
| 2, 3, 4, 6, 7 | Native file dialogs: replace the reply of the dialog plugin (see `tauri-agent-dev`). This does not test the dialog itself. | In the development app only |
| 3, 9 | Rename the folder to simulate a missing drive. | No |
| 11 | `Get-NetTCPConnection` for the process and its `msedgewebview2` children. The debug port is a local connection of the test. | No |
| D3 | Set the preference, then open a different window of your own. For the idle lock, wait without input. | No |
| D4 | No tool yet. The `suspend` event of D1 tests the lock, not the pause. | No |
| D5 | Compare the Explorer windows and the browser address before and after the click. | No |
| D6 | **Print / PDF** opens a save dialog and writes the PDF directly. There is no Windows print dialog. Give the path as in checks 2 to 7, then look at the pages as pictures. `bun run test:print` tests the layout only. | No |
| D7 | `screenshot()` | Yes |
| D8 | Select a folder in Documents and one in OneDrive, if the machine has it. | No |
| D9 | Install the EXE and the MSI in Windows Sandbox, not on the machine of the maintainer. | No |

Change **No** to **Yes** with the version when you used the method, and correct the text if you had to change it.

## Traps

- Start `send-os-event.ps1` before you type. A new PowerShell process needs longer than the autosave delay, so the check would prove nothing.
- Send `control` first. If the control locks the journal, a different lock (idle time, focus loss) is active.
- The first-run tour covers the header and takes the clicks. Close it after you create a journal.
- Wait about 2 seconds after an unlock before you take a screenshot. An earlier picture is dim and blurred by the unlock animation.

## At the end

1. Stop the app: `Stop-Process -Id $id`. Make sure that no `mini-diarium` process of yours runs.
2. Put `.window-state.json` back. If it was not there before, remove it.
