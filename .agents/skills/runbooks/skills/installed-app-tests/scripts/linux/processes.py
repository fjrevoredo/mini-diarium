"""Signal only the app and WebKit workers of a disposable profile."""
from contextlib import contextmanager
import os
from pathlib import Path
import signal
import subprocess as sp
import time


def targets(profile):
    profile = Path(profile).resolve()
    root = Path(os.environ["TEST_ROOT"]).resolve()
    if profile.parent != root:
        raise ValueError("Expected a profile directly under TEST_ROOT")
    marker = b"PROFILE=" + os.fsencode(profile)
    result = {}
    for entry in Path("/proc").iterdir():
        if not entry.name.isdecimal():
            continue
        try:
            if marker not in (entry / "environ").read_bytes().split(b"\0"):
                continue
            command = Path(os.readlink(entry / "exe")).name
        except OSError:
            continue
        if command in {"mini-diarium", "WebKitNetworkProcess", "WebKitWebProcess", "WebKitGPUProcess"}:
            result[int(entry.name)] = command
    return result


def kill_app(profile):
    apps = [pid for pid, command in targets(profile).items() if command == "mini-diarium"]
    if len(apps) != 1:
        raise RuntimeError(f"Expected one test app PID, got {apps}")
    os.kill(apps[0], signal.SIGKILL)


def freeze(profile, seconds):
    processes = targets(profile)
    if "mini-diarium" not in processes.values() or "WebKitWebProcess" not in processes.values():
        raise RuntimeError("The test app and WebKit web process must both be ready")
    stopped = []
    try:
        for pid in processes:
            os.kill(pid, signal.SIGSTOP)
            stopped.append(pid)
        time.sleep(seconds)
    finally:
        for pid in stopped:
            try:
                os.kill(pid, signal.SIGCONT)
            except ProcessLookupError:
                pass
    return processes


@contextmanager
def move_focus():
    env = dict(os.environ, DISPLAY=os.environ["TEST_DISPLAY"])
    target = sp.Popen(["xmessage", "-title", "Test focus target", "Synthetic focus target"], env=env)
    try:
        for _ in range(100):
            windows = sp.check_output(["wmctrl", "-lp"], text=True, env=env).splitlines()
            for row in windows:
                if row.endswith(" Test focus target"):
                    window = row.split()[0]
                    sp.run(["wmctrl", "-ia", window], env=env, check=True)
                    yield
                    return
            time.sleep(0.03)
        raise TimeoutError("The test focus window did not appear")
    finally:
        target.terminate()
        target.wait(timeout=5)
