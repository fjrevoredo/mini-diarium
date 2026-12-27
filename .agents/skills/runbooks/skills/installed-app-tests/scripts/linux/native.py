"""Drive real GTK file choosers on the current private display."""
import os
import re
import subprocess as sp
import time
from pathlib import Path


def run(*args):
    env = dict(os.environ, DISPLAY=os.environ["TEST_DISPLAY"])
    return sp.check_output([*map(str, args)], text=True, env=env)


def xdo(*args):
    return run("xdotool", *args).strip()


def windows():
    rows = run("wmctrl", "-l").splitlines()
    return {int(row.split()[0], 16) for row in rows}


def wait_for(get, seconds=8):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = get()
        if value:
            return value
        time.sleep(0.04)
    raise TimeoutError("GTK window did not change: " + str(windows()))


def click(window, x_fraction=None):
    info = run("xwininfo", "-id", window)
    box = dict(re.findall(
        r"^\s*(Absolute upper-left X|Absolute upper-left Y|Width|Height):\s*(-?\d+)",
        info, re.M,
    ))
    width = int(box["Width"])
    dx, dy = (width - 47, -25) if x_fraction is None else (int(width * x_fraction), -17)
    x = int(box["Absolute upper-left X"]) + dx
    y = int(box["Absolute upper-left Y"]) + int(box["Height"]) + dy
    xdo("mousemove", x, y, "click", 1)


def choose(open_chooser, file_path, *, save=False):
    """Call a visible app control, then operate the native chooser."""
    file_path = Path(file_path).resolve()
    main = int(xdo("getwindowfocus"))
    open_chooser()
    chooser = wait_for(lambda: (win := int(xdo("getwindowfocus"))) != main and win)
    xdo("key", "ctrl+a" if save else "ctrl+l")
    time.sleep(0.12)
    xdo("type", "--clearmodifiers", str(file_path))
    before = windows()
    xdo("key", "Return")
    time.sleep(0.45)

    if save and file_path.exists() and chooser in windows():
        if not windows() - before:
            xdo("key", "Tab", "Return")
            time.sleep(0.45)
        if not windows() - before:
            click(chooser)
        modal = wait_for(lambda: next(iter(windows() - before), 0))
        click(modal, 0.75)
    elif not save and chooser in windows():
        click(chooser)
        time.sleep(0.25)
        if chooser in windows():
            xdo("key", "Return")
    wait_for(lambda: chooser not in windows() and int(xdo("getwindowfocus")) == main)
