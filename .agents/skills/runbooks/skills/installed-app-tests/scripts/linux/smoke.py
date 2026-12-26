"""Check the reusable tools against a fresh synthetic Fenmark journal."""
import os
from pathlib import Path
import sys

from native import choose
from processes import freeze, kill_app, move_focus
from ui import UI, test_id


def main():
    profile, fixture_arg, *extra = sys.argv[1:]
    fixture = Path(fixture_arg).resolve()
    password = os.environ["TEST_PASSWORD"]
    with UI(profile) as app:
        app.create("Smoke", password)
        app.menu("import")
        choose(lambda: app.button("Browse"), fixture)
        app.button("Start Import")
        app.wait(lambda: "Entries imported" in app.text(test_id("import-overlay")))
        app.click(test_id("import-cancel-button"))
        app.wait(lambda: not app.exists(test_id("import-overlay")))
        expected = 9
        if extra:
            app.menu("import")
            choose(lambda: app.button("Browse"), extra[0])
            app.button("Start Import")
            app.wait(lambda: "Entries imported" in app.text(test_id("import-overlay")))
            app.click(test_id("import-cancel-button"))
            app.wait(lambda: not app.exists(test_id("import-overlay")))
            expected += 3
        assert app.invoke("get_statistics")["total_entries"] == expected
        print("Real GTK save and open dialogs, new journal and fixture import passed", flush=True)

        print("Resumed", freeze(app.home, 1), flush=True)
        assert app.invoke("get_statistics")["total_entries"] == expected
        app.prefs("security")
        assert app.js("""
          const label = [...document.querySelectorAll('label')].find(
            x => x.innerText.includes('Lock when the window loses focus'));
          if (!label) return false;
          label.querySelector('input').dataset.testFocus = 'true';
          return true;
        """)
        if not app.js("return document.querySelector('[data-test-focus]').checked"):
            app.click("[data-test-focus]")
        app.key("\ue00c")
        app.wait(lambda: not app.exists(test_id("preferences-overlay")))
        with move_focus():
            app.wait(lambda: app.exists(test_id("password-unlock-input")), seconds=8)
        app.unlock(password)
        print("Private focus target locked the app and unlock passed", flush=True)

        app.prefs("backups")
        button = test_id("backups-create-button")
        app.js("document.querySelector(arguments[0]).scrollIntoView({block:'center'})", button)
        app.click(button)
        app.wait(lambda: list(app.home.rglob("backup-*.db")))
        reveal = test_id("backups-reveal-button")
        app.js("document.querySelector(arguments[0]).scrollIntoView({block:'center'})", reveal)
        app.click(reveal)
        handoff = app.home / "file-manager.jsonl"
        app.wait(lambda: handoff.exists() and "backup-" in handoff.read_text())
        app.key("\ue00c")
        app.wait(lambda: not app.exists(test_id("preferences-overlay")))
        app.prefs("plugins")
        app.click(test_id("plugins-open-folder"))
        app.wait(lambda: "/plugins/README.md" in handoff.read_text())
        app.click(test_id("plugins-find-more"))
        browser = app.home / "browser-handoff.log"
        app.wait(lambda: browser.exists() and "https://fenmark.app/plugins/" in browser.read_text())
        print("Private D-Bus FileManager1 and shell opener stubs passed", flush=True)

        kill_app(app.home)
        app.sid = None
    with UI(profile) as restarted:
        restarted.unlock(password)
        assert restarted.invoke("get_statistics")["total_entries"] == expected
        restarted.snapshot(restarted.home / "smoke.png")
        print("SIGKILL and restart preserved all entries. Screenshot captured.", flush=True)


if __name__ == "__main__":
    main()
