"""Files and folders in the Flatpak: python3 -B flatpak-check.py <new profile> <visual.json> [--access]

Without --access, the host folder comes from the document portal. With it, first give saved access:
flatpak override --user --filesystem=$TEST_ROOT/host io.github.fjrevoredo.mini-diarium
"""
import json
import os
from pathlib import Path
import sys
import time

from native import choose
from ui import UI, test_id as tid

ACCESS = "--access" in sys.argv
PROFILE, FIXTURE = [a for a in sys.argv[1:] if a != "--access"]
HOST = Path(os.environ["TEST_ROOT"]) / "host"
HOST.mkdir(exist_ok=True)
PASSWORD = os.environ["TEST_PASSWORD"]
EXPORT = tid("export-overlay")
failed = 0


def check(name, ok, detail=""):
    global failed
    failed += not ok
    print("PASS" if ok else "FAIL", name, detail, flush=True)


def select(app, control, value):
    option = f'{control} option[value="{value}"]'
    app.wait(lambda: app.exists(option))
    app.click(option)


def export(app, form, target, button="Start Export"):
    app.menu("export")
    select(app, "#export-format", form)
    choose(lambda: app.button(button), target, save=True)
    app.wait(lambda: any(w in app.text(EXPORT) for w in ("Export Successful", "Export Failed")), seconds=60)
    done = "Export Successful" in app.text(EXPORT)
    app.click(tid("export-cancel-button"))
    app.wait(lambda: not app.exists(EXPORT))
    return done


def create(app):
    # The Flatpak has a form and no native dialog for a new journal.
    app.wait(lambda: app.exists(tid("journal-picker")))
    app.button("+ Create New Journal")
    app.fill(tid("journal-picker") + ' input[placeholder]:not([placeholder=""])', "Test")
    time.sleep(0.4)
    app.button("Add")
    app.fill(tid("password-create-input"), PASSWORD)
    app.fill(tid("password-repeat-input"), PASSWORD)
    app.click(tid("create-journal-button"))
    app.wait(lambda: app.exists(tid("title-input")))
    for _ in range(12):
        app.js("document.querySelector(arguments[0])?.click()", tid("onboarding-next-btn"))
        time.sleep(0.1)


def run(app):
    check("sandbox", app.invoke("is_flatpak_sandbox") is True)
    create(app)
    app.menu("import")
    select(app, "#format", "builtin:minidiary-json")
    choose(lambda: app.button("Browse"), FIXTURE)
    app.button("Start Import")
    app.wait(lambda: "Entries imported" in app.text(tid("import-overlay")), seconds=60)
    app.click(tid("import-cancel-button"))
    app.wait(lambda: not app.exists(tid("import-overlay")))
    check("import", app.invoke("get_statistics")["total_entries"] == 9)

    target = HOST / f"{PROFILE}.json"
    target.write_text("old content\n")
    done = export(app, "builtin:json", target)
    check("JSON over an existing file", done and len(json.loads(target.read_text())["entries"]) == 9)
    target = HOST / f"{PROFILE}-inline.md"
    check("Markdown (inline images)", export(app, "builtin:markdown-inline", target) and target.exists())
    target = HOST / f"{PROFILE}.pdf"
    check("PDF", export(app, "print", target, "Print") and target.read_bytes()[:4] == b"%PDF")
    # The document portal refuses a new folder, so the folder "assets" needs saved access.
    target = HOST / f"{PROFILE}.md"
    done = export(app, "builtin:markdown", target)
    check("Markdown with a picture", (done, target.exists()) == (ACCESS, ACCESS), f"saved: {done}")
    check("no temporary file stays", not list(HOST.glob("fenmark-incomplete*")))

    folder = HOST / f"{PROFILE}-backups"
    folder.mkdir()
    app.prefs("backups")
    change = tid("backup-folder-change")
    app.wait(lambda: app.exists(change))
    app.js("document.querySelector(arguments[0]).scrollIntoView({block:'center'})", change)
    choose(lambda: app.click(change), folder)
    time.sleep(1.5)
    if "Leave them there" in app.text():
        app.button("Leave them there")
        time.sleep(1.5)
    refused = "only shared with Fenmark temporarily" in app.text()
    button = tid("backups-create-button")
    app.js("document.querySelector(arguments[0]).scrollIntoView({block:'center'})", button)
    app.click(button)
    time.sleep(3)
    arrived = bool(list(folder.rglob("backup-*.db")))
    check("backup folder", (refused, arrived) == (not ACCESS, ACCESS), f"refused: {refused}, backup arrived: {arrived}")


with UI(PROFILE) as app:
    run(app)
sys.exit(1 if failed else 0)
