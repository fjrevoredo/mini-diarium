# macOS method

The tools are in [`scripts/macos/`](scripts/macos/). They drive a release build in its real window. The checks D1, D2, and D5 to D9 of 0.11.0 used them (macOS 27.3, Apple silicon, English user interface).

## Safety rules

- Start the app only with `start` from `lib.sh`. It sets `MINI_DIARIUM_APP_DIR`, reads the app log, and quits the app if the log does not show the test folder.
- `start` refuses if a Fenmark runs already. That app can be the maintainer's session: ask.
- Never replace `/Applications/Fenmark.app`. Do not click a macOS permission question.
- The tools type and click in the test app. The maintainer must not use the machine during a run, and the screen must be unlocked.

## Setup

1. Make a test folder with this layout. Put it outside Documents, Desktop and Downloads.

   | Path | Content |
   |---|---|
   | `app/Fenmark.app` | the app, copied from the release DMG |
   | `bin/` | the built tools |
   | `data/` | the app data of the test (`start` makes it) |
   | `journals/`, `files/`, `out/` | test journals, import files, results |
   | `app.log` | the app log (`start` clears it) |

2. Run these commands in zsh, from `scripts/macos/`:

   ```zsh
   export FENMARK_TEST_DIR=/absolute/test/folder      # the only fixed path
   export FENMARK_PW='an invented password'           # optional
   mkdir -p $FENMARK_TEST_DIR/{app,journals,files,out}
   ./build.sh                                         # needs the Xcode command line tools (swiftc)
   ./disk.sh dmg <file.dmg> $FENMARK_TEST_DIR/dmg
   ditto $FENMARK_TEST_DIR/dmg/Fenmark.app $FENMARK_TEST_DIR/app/Fenmark.app
   ./disk.sh eject $FENMARK_TEST_DIR/dmg
   ./make-files.py $FENMARK_TEST_DIR/files --huge     # 1.1 GB; leave out --huge for small files only
   ./settings.py | sort > $FENMARK_TEST_DIR/settings-before.txt
   source ./lib.sh
   start
   mk $FENMARK_TEST_DIR/journals a.db A               # new journal "A", open after this command
   ```

3. Check the SHA-256 of the DMG against the checksum file first. `lipo -archs` on the program must show `x86_64 arm64`.

## macOS permissions

The permission belongs to the app that runs the agent (for example the terminal or T3 Code), not to Fenmark and not to these tools.

| Permission | Necessary for |
|---|---|
| Accessibility | `ax`, `browser`, all keystrokes |
| Automation > System Events | `pick`, `path` in `ax` |
| Screen Recording | `shot`, `c-layout.sh`. `windows app` prints if it is given |
| Automation > Finder | only for a direct question to Finder (check D5) |

Give them before the run. The maintainer must do this. `notify`, `pdfpages`, `disk.sh`, `make-files.py`, `settings.py` and `g-gatekeeper.sh` need no permission.

## Tools

| File | Purpose | Command |
|---|---|---|
| `build.sh` | builds the Swift tools into `bin/` | `./build.sh [output folder]` |
| `lib.sh` | app start and quit, and the steps in the app | `source ./lib.sh` |
| `ax.swift` | UI driver through accessibility and key events | `$ax verb arg verb arg …` |
| `windows.swift` | window number and frame; system questions on the screen | `bin/windows app`, `bin/windows dialogs` |
| `notify.swift` | posts one distributed notification | `bin/notify com.apple.screenIsLocked` |
| `browser.swift` | title and address of the front browser window | `bin/browser com.brave.Browser` |
| `pdfpages.swift` | page count, text layer, one PNG for each page | `bin/pdfpages <file.pdf> <folder>` |
| `settings.py` | prints the WebView settings, read-only | `./settings.py` |
| `disk.sh` | exFAT test disk; attach a DMG; eject | `./disk.sh exfat <image> <mount folder> [size]` |
| `make-files.py` | import files, also damaged, hostile and very large | `./make-files.py <folder> [--big] [--huge]` |
| `a-lock-typing.sh` | D1 with control | `./a-lock-typing.sh [rounds]` |
| `b-import-lock.sh` | D2 | `./b-import-lock.sh <huge.json> [seconds …]`, default 0.1 1 9 |
| `c-layout.sh` | D7 | `./c-layout.sh <output folder>` |
| `g-gatekeeper.sh` | D9, without the app start | `./g-gatekeeper.sh <Fenmark.app> <new folder>` |
| `a3-screen-sleep.sh` | D1 with real display sleep, always the last check | `./a3-screen-sleep.sh [minutes to wait]` |

The D1, D2 and D7 scripts need an open test journal.

### Verbs of `ax`

One call can hold many verbs. It stops at the first error.

| Verb | Action |
|---|---|
| `dump` | prints all controls with role, label and value |
| `press L`, `last L`, `try L` | presses the first control, the last control, or the control only if it is there |
| `after L B` | presses button B that comes after label L |
| `type L T`, `replace L T`, `area T` | types T into field L; replaces the text; types into the editor |
| `key N`, `mod N cst` | key code N; with command, control, shift (`o` is option) |
| `note N` | posts notification N and prints the time since the last key |
| `wait T S`, `has T`, `gone T` | waits for text T for S seconds; counts it; waits until it is gone |
| `path P`, `setname N` | go to path P in a native file dialog; sets the name in a save dialog |
| `size W H`, `frames` | sets the window size; lists overlaps and controls outside the window |
| `pid`, `sleep S` | process number of the test app; waits |

Exit codes: 1 no app, 2 control not found, 3 app not in front, 4 time limit of `wait`, 5 screen locked, 9 wrong use. After `AX_LIMIT_S` seconds (default 120) the tool stops with code 142.

### Functions of `lib.sh`

`start [app] [data]`, `quit`, `unlock`, `lock`, `tolist`, `sel <journal>`, `mk <folder> <file> <name>`, `menu <item>`, `prefs <tab>`, `esc`, `pick <label> <value>`, `openf <path>`, `impo <format> <file>`, `count`, `shot <file.png>`, `dialogs`.

## Methods

| Check | Proven | Method |
|---|---|---|
| D1 | 0.11.0 | Post from the same process that types (`note`). The post came 92 to 96 ms after the last key. A separate program starts too late to be sure of 100 ms |
| D1, control | 0.11.0 | Two more names were used as controls: `com.apple.screenIsLockedX` and `com.apple.screenIsUnlocked` |
| D2 | 0.11.0 | Stop at different times (0.1 s, 1 s, 9 s). The 183 MB file is too fast. `huge.json` is in the entry format, and "Mini Diary JSON" imports it |
| D7 | 0.11.0 | Pictures of one window with `screencapture -l` worked after the permission was given. Look at the pictures. The `frames` list alone gives false results, see the traps |
| D8 | 0.11.0 | Start the app through LaunchServices (`start` does this). Then macOS sees Fenmark as the owner of the file access. No question came. The probable reason is that the folder choice in the native dialog gives the access |
| D5 | 0.11.0 | Finder question: works, but macOS first asks for Automation > Finder. Browser: accessibility instead of AppleScript, so no question comes |
| D6 | 0.11.0 | There is no system print dialog. "Print" opens a save dialog and writes the PDF directly. The pages are pictures without a text layer, so a text search in the PDF finds nothing: look at the page PNGs |
| D9 | 0.11.0 | `spctl` says "rejected" before and after `xattr -cr`. This is normal for an app without notarization. After `xattr -cr`, the app starts through LaunchServices. The macOS warning for a marked app was not looked at |
| D1, display sleep | 0.11.0 | With the settings of that Mac, the screen did not lock after 10 s of display sleep. The log line was "auto-locked due to screen sleep". System sleep was not tested |
| 3, 9 | 0.11.0 | `disk.sh exfat` makes the removable volume, and `disk.sh eject` removes it. exFAT also shows `._*` files, which must not show as backups or plugins |
| 11 | 0.11.0 | `lsof -nP -i -a -p <pid>` for the app and its WebKit processes. Crash reports are in `~/Library/Logs/DiagnosticReports` |

### Steps for D8, D5 and D6 (no script)

- **D8:** `mkdir` a uniquely named folder in Documents and one in iCloud Drive. Then `prefs Backups; $ax press "Change folder…" path <folder> press Open sleep 1.5; dialogs`. If the journal already has backups (each unlock can make one), the app asks "Move the existing backups?": answer with `press Move` or `press "Leave them there"`. Without an answer, all later steps say NOT FOUND. Press `Back up now`, restart with `quit; start; unlock`, make another backup, and list the files.
- **D5:** `prefs Backups; $ax press "Open backups folder"`, and `prefs Plugins; $ax press "Open plugins folder"`. Then `osascript -e 'tell application "Finder" to get URL of target of every Finder window'`. Press `Find more plugins` and run `bin/browser <bundle id>`. Before you close a tab or window, make sure that its title or path is yours.
- **D6:** import `print.json`, write an entry with `$ax press "Insert image"; openf <picture.png>`, then `menu Export; $ax press Print sleep 1 path <folder> setname print.pdf press Save sleep 3` and `bin/pdfpages`.

## Traps and solutions

| Trap | Solution |
|---|---|
| With a locked screen, the accessibility tool does not come back | `ax` stops with code 5 before the first call, and has a time limit |
| Native pop-up menus block the press call | `pick` presses in the background, types the first letters, then Return |
| Native file dialogs have no usable path field | `path` sends Cmd+Shift+G, sets the value of the new field, then Return. Wait approx. 1 s before each step |
| An open sheet is modal, but the controls behind it are in the list | `ax` searches only the sheet |
| Keystrokes can go to another app | Each step makes sure that the test app is in front. If not, it stops |
| A press that activates the window takes the focus from a field, and the app closes the field (journal rename) | Put the steps in one `ax` call |
| The app writes `~/Library/Application Support/com.minidiarium/.window-state.json` although `MINI_DIARIUM_APP_DIR` is set | Not solved: this is app behavior. Write down if the folder was there before. Do not delete it if a real installation uses it |
| Theme, language and lock settings are in `~/Library/WebKit/com.minidiarium`, shared with an installed Fenmark | Save `settings.py` before the run, set each change back, compare at the end. Some extra `first-seen-…` keys stay |
| The create dialog makes an empty `~/Documents/Fenmark` | If it was not there before, remove it with `rmdir`, never with `rm -r` |
| The WebKit helper has a relative path that can look like a path in the test folder | The tools also test the executable name `mini-diarium` |
| The release DMG shows a licence text and waits | `disk.sh dmg` answers it |
| The closed sidebar and the hidden second toolbar row have frames | `frames` reports them as outside or overlap. Compare with the picture |
| The window is never narrower than 600, and never wider than the screen permits | Use 600 as the narrow size. `size` prints the real frame: on a 1512 point screen, 1480 became 1156 |
| A question of the app is on top of the preferences | One `esc` closes only the question. Use `esc` again for the preferences |
| `a-lock-typing.sh` prints "NOT FOUND Add another entry…" in round 1 | Correct for an empty day. Only the "passed" line counts |
| `com.apple.screenIsLocked` reaches every app that listens | Tell the maintainer: for example, a password manager can also lock |
| Key events from the tools can change the idle time | `a3-screen-sleep.sh` waits for 300 s without any input, from the tools also |
| Labels are English and change with the app | If a label is not found, run `$ax dump` and correct the label |
| `$name:text` in zsh changes the value | Write `${name}:text` |

## At the end

1. `quit`, then `dialogs` and `ps` to see that nothing of yours runs.
2. Eject the disk images. Compare `./settings.py | sort` with the saved file.
3. Remove only the folders that you made in Documents and iCloud Drive. Look at the content first.

## State of the tools

The tools were cleaned after the 0.11.0 checks and tried again with a new test folder.

| State | Tools |
|---|---|
| Worked after the cleaning | setup commands, `build.sh`, `disk.sh`, `make-files.py`, `settings.py`, `start`, `mk`, `unlock`, `prefs`, `pick`, `path`, `impo`, `count`, `shot`, `dialogs`, `quit`, `a-lock-typing.sh` (3 rounds), `b-import-lock.sh` (1 stop time), `c-layout.sh` (24 pictures, 58 s), `pdfpages`, the time limit of `ax` |
| Worked after the cleaning, without the app | `g-gatekeeper.sh`, `notify`, `disk.sh exfat`, `make-files.py --big` |
| Used in 0.11.0 before the cleaning, not after it | `a3-screen-sleep.sh`, `browser` with a real browser, `lock`, `tolist`, `sel` |
| Never run | the locked-screen stop in `ax` (code 5), `make-files.py --huge` (the same code as `--big`, five times) |
