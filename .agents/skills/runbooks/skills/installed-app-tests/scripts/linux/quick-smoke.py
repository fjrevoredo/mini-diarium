"""Quick release smoke test for Linux (.deb, AppImage, or CI Flatpak bundle).

Uses WebDriver DOM selectors (data-testid) instead of raw screen coordinates,
avoiding the 25 px top menu-bar offset trap on Linux window managers.

Usage (after sourcing setup.sh and starting display.sh):
    python3 -B quick-smoke.py <profile-name>
"""
import os
import sys
import time

from ui import UI, test_id


def main():
    if len(sys.argv) < 2:
        print("Usage: python3 -B quick-smoke.py <profile-name>", file=sys.stderr)
        sys.exit(2)

    profile = sys.argv[1]
    password = os.environ.get("TEST_PASSWORD", "throwaway-Pass-1")
    run_id = f"linux-smoke-{int(time.time())}"

    with UI(profile) as app:
        app.create(f"Smoke {run_id}", password)
        app.click(".ProseMirror")
        app.type(f"Linux quick smoke entry {run_id}")
        time.sleep(1.2)  # Wait for autosave.

        app.click(test_id("lock-journal-button"))
        app.wait(lambda: app.exists(test_id("password-unlock-input")), seconds=8)
        app.unlock(password)

        stats = app.invoke("get_statistics")
        assert stats["total_entries"] >= 1, f"Expected >= 1 entry, got {stats}"

        shot_path = app.home / f"{run_id}.png"
        app.snapshot(shot_path)
        print(
            f"linux quick-smoke: PASS ({run_id}, entries={stats['total_entries']}, screenshot={shot_path})",
            flush=True,
        )


if __name__ == "__main__":
    main()
