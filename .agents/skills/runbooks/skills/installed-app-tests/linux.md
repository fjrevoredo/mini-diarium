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
until DISPLAY=$TEST_DISPLAY wmctrl -m >/dev/null 2>&1; do sleep .1; done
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

Copy the program from the unpacked `.deb` to `target/release/mini-diarium` in a clone of the same commit. This tests the file that ships, without a release build. The stateful suite runs two times on the same data:

```bash
export DISPLAY=$TEST_DISPLAY E2E_STATEFUL_ROOT=$TEST_ROOT/e2e-stateful
dbus-run-session -- bash -c 'bun run test:e2e && bun run test:e2e:stateful && bun run test:e2e:stateful'
```

## Methods

All methods were used for 0.11.0, except where the table says so.

| Check | Method |
|---|---|
| Lost text | `kill_app` at several times after the last key. Text is safe only after the autosave delay (500 ms): 0 of 5 at 0 and 300 ms, 5 of 5 at 1,500 ms. |
| 3, 9 | Rename the folder to simulate a missing drive. |
| D3 | Set the preference, then `move_focus()`. |
| D4 | `freeze(app.home, 60)`, also during a large import. |
| D5 | `TEST_OPENERS=1`. For the AppImage, also do the [browser check](#browser-from-the-appimage). |
| D6 | **Print** opens a GTK save dialog, and the app writes the PDF. `pdftoppm -png -r 90`, then look at each page, the last one also. |
| D7 | Close the tour. `wmctrl` or `TEST_SCREEN` for the size, `scrot` for the picture. Measure overlaps with `getBoundingClientRect()`. |
| D8 | Not applicable: the test user has no synchronized folder. Use the Flatpak check for a folder with limited access. |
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

## Flatpak

Do this for each release that changes files, folders, dialogs, or portals. CI builds the Flatpak but does not start it. Do not test the program of the `.deb` in a Flatpak instead: the real build has a different compiler, runtime libraries, fonts, and dictionaries. The sandbox differs from the `.deb`: each file from a native dialog comes through the document portal, and the app sees no other folder of the user.

```bash
./flatpak-package.sh <commit> <absolute work folder>     # the real build from the manifest; needs uv, Node, and approx. 10 GB
source ./setup.sh /absolute/test-folder "$PWD/flatpak-run.sh" :87 18779 18780
export TEST_PASSWORD='an invented password' TEST_PORTAL=1 TEST_REAL_SESSION=1
python3 -B fixtures.py visual "$TEST_ROOT/visual.json"
./display.sh &
until DISPLAY=$TEST_DISPLAY wmctrl -m >/dev/null 2>&1; do sleep .1; done
python3 -B flatpak-check.py portal "$TEST_ROOT/visual.json"
flatpak override --user --filesystem="$TEST_ROOT/host" io.github.fjrevoredo.mini-diarium   # Flatseal does the same
python3 -B flatpak-check.py access "$TEST_ROOT/visual.json" --access
```

| Check | Portal only | With saved access |
|---|---|---|
| Import; JSON, PDF, and inline Markdown export; attachments; recovery from a backup file; plugin from a file | Works | Works |
| Markdown with pictures or attachments | Refused, no file stays: the portal permits no new folder, so `assets` fails. **Markdown (inline images)** works. | Works |
| Backup folder; journal outside the sandbox | Refused, with the instruction to give permanent access | Works, also after a restart |

After the tag, Flathub builds the file that users get. Install the test build that `flathubbot` links in the update PR, repeat `flatpak-check.py`, and only then merge the PR.

Also test by hand with `ui.py`: open the backups and plugins folders (`TEST_OPENERS=1`), the start of a journal from the previous release, and the 180 MB import.

`TEST_REAL_SESSION=1` uses the session bus of the test user, so do only one run at a time. Never use it as a user with an open desktop.

At the end: `flatpak uninstall --user --delete-data io.github.fjrevoredo.mini-diarium`, `flatpak remote-delete --user fenmark-test`, `flatpak override --user --reset io.github.fjrevoredo.mini-diarium`, and `flatpak document-unexport --doc-id <id>` for each line of `flatpak documents --columns=id,application` with this app.

## Traps

- Flatpak, "Loader process exited early" at the first dialog: the bus does not know the user installation. It needs `FLATPAK_USER_DIR` or the real session bus.
- Flatpak, "A file operation failed" for every file: the runtime folder is not `/run/user/<uid>`, so the portal gives a path that the sandbox does not have.
- Flatpak, a folder with access is refused: two branches of the app are installed, or the access came from `flatpak run --filesystem`. The portal reads only saved permissions. Test with `flatpak info --file-access=<folder> io.github.fjrevoredo.mini-diarium`.
- Wait for the autosave before you check the data, not only for the editor.
- Set the idle lock back after an idle-lock check, because it stops later checks.
- Without the private bus of `launch.sh`, the desktop portal can delay each start on an invisible screen by about 30 seconds.
- If WebDriver reports an invalid session before you typed, start a new session and do that sample again.
- Some GTK dialogs need a second click on **Open**. If the folder dialog does not accept the path, set the backup folder with the IPC command and write that in the report.
- A stub for `xdg-open` must be a shell script. In the AppImage environment, a Python stub fails before it writes its record.
- When you remove a journal directly after a large import and a lock, the app can refuse: "More backups wait on this device than you agreed to delete." A new backup came into the queue after the question opened. This is correct. Try again.
