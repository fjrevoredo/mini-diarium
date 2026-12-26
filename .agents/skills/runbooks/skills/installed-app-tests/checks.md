# Checks

Each check has one correct result. Test files must be invented. Make the large files with a script.

## Core

| # | Check | Correct result |
|---|---|---|
| 1 | First start, new journal, entry with title, umlauts, emoji, and tag. Lock. Wrong password, then unlock. | The wrong password is refused. The entry is complete. |
| 2 | Open a copy of a journal from the previous release (two entries on one date, tag, picture). Restart. | All data is there both times. |
| 3 | Select a backup folder on a removable volume. Back up. Remove the volume, back up again, lock, unlock. Connect the volume, **Try again**. | The panel shows that a backup waits. Lock and unlock stay fast. The waiting backup arrives. |
| 4 | Recover a journal from a backup file. | All entries are there. The hash of the backup file did not change. |
| 5 | Lock, then remove the journal as fast as the tool can. Use a new journal and an existing backup folder each time, at least 5 times. Wait 10 seconds. | No file of this journal stays in `user-backups` of the app folder. The files in the selected folder stay. |
| 6 | Import: tags and umlauts, a file of about 180 MB, **Cancel**, one invalid date, one damaged picture. | The count is correct. A cancelled or refused import changes nothing. The message names the entry. |
| 7 | Export JSON and Markdown. Cancel an export over an existing file. Export over a journal, a backup, and `config.json`. | The content is complete. The older file does not change. The three protected files are refused. |
| 8 | Install, use, and remove a catalog plugin. Restart. | It works, and it does not come back. |
| 9 | Remove the folder or volume of a journal, then open the journal. | The app shows the path and does not offer an empty journal. It opens when the volume is back. |
| 10 | Password change, key file, journal without a password. | The old password is refused. The Remove question warns about the key. |
| 11 | Log and network, at the end. | No panic and no crash report. The app and its WebView processes have no network connection. |

On macOS, also do the flows in `e2e/specs/` by hand, because the E2E suite does not run there.

## Desktop

| # | Check | Correct result |
|---|---|---|
| D1 | Type unique text and send the lock event of the system immediately. At least 10 times. Control: a different event. | The journal locks, and the text is there after the unlock. The control does not lock it. |
| D2 | Send the lock event during a large import. | The unlock screen says that the import stopped. The count did not change. |
| D3 | Lock on focus loss and lock after idle time. | The journal locks, and the last text is there. |
| D4 | Simulate sleep: pause the processes for 60 seconds, then continue. | The text is saved, and the app works. |
| D5 | **Open backups folder**, **Open plugins folder**, **Find more plugins**. | The file manager opens the correct folder, and the browser opens the correct address. |
| D6 | **Print / PDF** to a file. Convert the pages to pictures and look at them. | Text, umlauts, emoji, pictures, and page breaks are correct. |
| D7 | Look at narrow, default, and wide windows, in light and dark mode, with several entries on one day. | Nothing overlaps or is cut off. All text is readable. |
| D8 | Backup folder in a protected or synchronized folder. Restart, back up again. | Both backups arrive. |
| D9 | Installation of the package. | See the platform file. |
| D10 | Linux only: files and folders in the [Flatpak](linux.md#flatpak), with and without saved access. | See the table there. |

## Lock events for each system

The code is in `src-tauri/src/screen_lock.rs`. Read it before D1, because it decides what the test means.

| System | Listener | Test event |
|---|---|---|
| macOS | Screen lock, display sleep, system sleep. All use the same worker. | Send the distributed notification `com.apple.screenIsLocked`. The real screen does not lock. |
| Linux | **None.** A screen lock does not lock the journal. | D1 and D2 do not apply. Test the normal lock, D3, D4, and text that survives a `SIGKILL` after the autosave delay. |
| Windows | Session lock, logoff, and suspend. | Send the window message `WM_WTSSESSION_CHANGE` or `WM_POWERBROADCAST` to the app. The real screen does not lock. |

## Limits of these tests

Say in the report that these stay open, unless you did them: a real system sleep, a full disk, a permission question that only a person can answer, and the 12-month cleanup of safety backups.
