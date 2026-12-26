# Linux method

## Machine

The tests run as a separate user on an invisible screen, so they do not disturb the desktop of the maintainer. That user cannot see the real desktop and cannot mount a drive.

The maintainer installs these packages one time:

```bash
sudo apt install --no-install-recommends webkit2gtk-driver xvfb openbox xdotool wmctrl x11-utils scrot python3-gi poppler-utils desktop-file-utils
```

The test user installs Rust, Node, and Bun in the versions of the repository, and `tauri-driver` (`cargo install tauri-driver --locked`).

## Start

The tools are in [`scripts/linux/`](scripts/linux/). They need Python 3 and no Node or Bun. Unpack the `.deb` with `dpkg-deb -x`: an installation is not necessary. Test the original AppImage file also.

Use an unused display number and two free ports. Run in Bash, from `scripts/linux/`:

```bash
source ./setup.sh /absolute/test-folder /absolute/path/to/mini-diarium :87 18779 18780
export TEST_PASSWORD='an invented password'
python3 -B fixtures.py visual "$TEST_ROOT/visual.json"
python3 -B fixtures.py large "$TEST_ROOT/large.json" --entries 1800   # approx. 180 MB
./display.sh &                                                        # invisible screen and window manager
TEST_OPENERS=1 python3 -B smoke.py smoke "$TEST_ROOT/visual.json"     # shows that the tools work
```

`launch.sh` gives each profile its own home, app data, WebView data, and temporary folder in the test folder. Kill the `display.sh` process at the end.

## Tools

| File | Use |
|---|---|
| `ui.py` | WebDriver for the app. `with UI("new-profile") as app:`, then `app.click(test_id("…"))`, `app.button("Browse")`, `app.snapshot(path)`. The `data-testid` values are in `src/CLAUDE.md`. |
| `native.py` | Real GTK file dialogs: `native.choose(lambda: app.button("Browse"), path)`, with `save=True` for a save dialog. |
| `processes.py` | `freeze(app.home, 60)`, `kill_app(app.home)`, and `with move_focus():`. They touch only the processes of that profile. |
| `launch.sh <profile> direct` | Starts the app without WebDriver. `TEST_PORTAL=1` also starts a private desktop portal. `TEST_EXTRACT=1` runs an AppImage without FUSE. |
| `TEST_OPENERS=1` | Records what the app opens: `file-manager.py` for folders, and `xdg-open-stub` for addresses, with the environment of the started program. |
| `smoke.py` | Tries all of the tools above in one run. |

## E2E suite with the shipped program

Copy the program from the unpacked `.deb` to `target/release/mini-diarium` in a clone of the same commit. Run `bun run test:e2e` one time and `bun run test:e2e:stateful` two times in the same bus session, with `E2E_STATEFUL_ROOT` set. This tests the file that ships, without a release build.

## Methods

All methods were used for 0.11.0.

| Check | Method |
|---|---|
| Lost text | `kill_app` at several times after the last key. Text is safe only after the autosave delay (500 ms): 0 of 5 at 0 and 300 ms, 5 of 5 at 1,500 ms. |
| 3, 9 | Rename the folder to simulate a missing drive. |
| D3 | Set the preference, then `move_focus()`. |
| D4 | `freeze(app.home, 60)`, also during a large import. |
| D5 | `TEST_OPENERS=1`. For the AppImage, also do the [browser check](#browser-from-the-appimage). |
| D6 | **Print** opens a GTK save dialog, and the app writes the PDF. `pdftoppm -png -r 90`, then look at each page, the last one also. |
| D7 | Close the tour. `wmctrl` or `TEST_SCREEN` for the size, `scrot` for the picture. Measure overlaps with `getBoundingClientRect()`. |
| D9 | `apt-get -s install <file.deb>` (simulation), `desktop-file-validate`, and decode the icons. |
| Start time | Time from the start to a visible window, with and without the portal: 0.3 to 0.6 seconds. |

### Browser from the AppImage

The AppImage gives its own `LD_LIBRARY_PATH`, `PYTHONHOME`, and GTK paths to each program that it starts. The host `gio` and Python fail with these values, but `xdg-open` then uses a different way, and the browser opens. So a failure of `gio` alone is not a fault of the app. Test the result:

1. Unpack the new and the previous AppImage with `--appimage-extract`.
2. In each copy, replace `usr/bin/mini-diarium` with a script that runs `xdg-open https://example.invalid/`.
3. Set a new `HOME` with a `.desktop` file and a `mimeapps.list` that send `x-scheme-handler/https` to a script that writes a line to a file.
4. Run `AppRun` of each copy with `XDG_CURRENT_DESKTOP` set to `X-Cinnamon`, `GNOME`, and `XFCE`. The line must be there. KDE needs a machine with the KDE tools.
5. In the same environment, run `firefox --version` to see that a real browser can start.

0.11.0 and 0.10.1 gave the same result on Linux Mint 22: all three desktops opened the address.

## Traps

- Wait for the autosave before you check the data, not only for the editor.
- Set the idle lock back after an idle-lock check, because it stops later checks.
- Without the private bus of `launch.sh`, the desktop portal can delay each start on an invisible screen by about 30 seconds.
- If WebDriver reports an invalid session before you typed, start a new session and do that sample again.
- Some GTK dialogs need a second click on **Open**. If the folder dialog does not accept the path, set the backup folder with the IPC command and write that in the report.
- A stub for `xdg-open` must be a shell script. In the AppImage environment, a Python stub fails before it writes its record.
- When you remove a journal directly after a large import and a lock, the app can refuse: "More backups wait on this device than you agreed to delete." A new backup came into the queue after the question opened. This is correct. Try again.
