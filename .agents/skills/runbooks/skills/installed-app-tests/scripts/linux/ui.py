"""Minimal WebDriver session for the packaged Fenmark desktop app."""
import base64
import json
import os
import re
from pathlib import Path
import signal
import subprocess as sp
import time
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from native import choose


def test_id(name):
    return f'[data-testid="{name}"]'


class UI:
    def __init__(self, profile):
        if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]*", profile):
            raise ValueError("Use a single synthetic profile name")
        self.home = Path(os.environ["TEST_ROOT"]) / profile
        self.home.mkdir(parents=True, exist_ok=True)
        self.tools = Path(__file__).resolve().parent
        self.address = "http://127.0.0.1:" + os.environ["TEST_PORT"]
        os.environ["DISPLAY"] = os.environ["TEST_DISPLAY"]
        self.log = (self.home / "driver.log").open("ab")
        self.sid = None
        self.process = sp.Popen(
            [str(self.tools / "launch.sh"), profile],
            stdout=self.log, stderr=self.log, start_new_session=True,
        )
        try:
            self.wait(lambda: self.request("GET", "/status", session=False), seconds=8)
            capabilities = {"tauri:options": {"application": str(self.tools / "binary.sh")}}
            result = self.request(
                "POST", "/session", {"capabilities": {"alwaysMatch": capabilities}}, session=False
            )
            self.sid = result["sessionId"]
            self.request("POST", "/url", {"url": "tauri://localhost"})
            self.wait(lambda: self.js(
                "return document.readyState==='complete' && "
                "!!document.querySelector('#root.loaded') && !document.querySelector('#app-loading')"
            ), seconds=30)
        except BaseException:
            self.close()
            raise

    def request(self, method, path, data=None, *, session=True, timeout=40):
        prefix = f"/session/{self.sid}" if session else ""
        body = json.dumps(data).encode() if data is not None else None
        request = Request(self.address + prefix + path, data=body, method=method,
                          headers={"Content-Type": "application/json"})
        try:
            with urlopen(request, timeout=timeout) as response:
                return json.load(response)["value"]
        except HTTPError as error:
            raise RuntimeError(error.read().decode()) from None

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def close(self):
        if self.sid:
            try:
                self.request("DELETE", "", timeout=4)
            except (OSError, RuntimeError):
                pass
            self.sid = None
        try:
            os.killpg(self.process.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        try:
            self.process.wait(timeout=5)
        except sp.TimeoutExpired:
            os.killpg(self.process.pid, signal.SIGKILL)
            self.process.wait()
        self.log.close()

    def wait(self, get, *, seconds=12):
        deadline = time.monotonic() + seconds
        last_error = None
        while time.monotonic() < deadline:
            try:
                result = get()
                if result:
                    return result
            except (OSError, RuntimeError) as error:
                if "invalid session id" in str(error):
                    raise
                last_error = error
            time.sleep(0.04)
        raise TimeoutError(f"Waited {seconds}s. Last driver error: {last_error}")

    def js(self, script, *args):
        return self.request("POST", "/execute/sync", {"script": script, "args": args})

    def exists(self, selector):
        return self.js("return !!document.querySelector(arguments[0])", selector)

    def element(self, selector):
        result = self.request("POST", "/element", {"using": "css selector", "value": selector})
        return next(iter(result.values()))

    def click(self, selector):
        element = self.wait(lambda: self.element(selector))
        self.request("POST", f"/element/{element}/click", {})

    def button(self, text):
        selector = '[data-test-target="true"]'
        script = """
        const b = [...document.querySelectorAll('button')].find(
          b => b.innerText.trim() === arguments[0] && b.getBoundingClientRect().width && !b.disabled
        );
        if (!b) return false;
        b.dataset.testTarget = 'true';
        return true;
        """
        self.wait(lambda: self.js(script, text))
        try:
            self.click(selector)
        finally:
            self.js("document.querySelector(arguments[0])?.removeAttribute('data-test-target')",
                    selector)

    def fill(self, selector, text):
        element = self.wait(lambda: self.element(selector))
        self.request("POST", f"/element/{element}/clear", {})
        self.request("POST", f"/element/{element}/value", {"text": text, "value": list(text)})

    def key(self, key):
        actions = [{"type": kind, "value": key} for kind in ("keyDown", "keyUp")]
        self.request("POST", "/actions", {"actions": [
            {"type": "key", "id": "test-keyboard", "actions": actions}
        ]})

    def menu(self, action):
        self.click(test_id("header-more-menu-trigger"))
        self.click(test_id(f"header-more-menu-{action}-item"))

    def prefs(self, tab):
        self.menu("preferences")
        self.click(f"#pref-tab-{tab}")

    def text(self, selector="body"):
        return self.js("return document.querySelector(arguments[0])?.innerText || ''", selector)

    def invoke(self, name, **args):
        """Use for synthetic fixture setup or read-only assertions."""
        script = """
        const [name, args, done] = arguments;
        window.__TAURI_INTERNALS__.invoke(name, args).then(
          value => done({value}), error => done({error: String(error)})
        );
        """
        result = self.request("POST", "/execute/async", {"script": script, "args": [name, args]})
        if "error" in result:
            raise RuntimeError(result["error"])
        return result.get("value")

    def snapshot(self, path):
        Path(path).write_bytes(base64.b64decode(self.request("GET", "/screenshot")))

    def create(self, name, password):
        choose(lambda: self.button("+ Create New Journal"), self.home / f"{name}.db", save=True)
        self.fill(test_id("journal-picker") + " input[type=text]", name)
        self.key("\ue007")
        self.fill(test_id("password-create-input"), password)
        self.fill(test_id("password-repeat-input"), password)
        self.click(test_id("create-journal-button"))
        self.wait(lambda: self.exists(test_id("title-input")))
        # The tour spotlight can cover the button in WebDriver hit testing.
        for _ in range(10):
            if not self.js("const next=document.querySelector(arguments[0]); "
                           "if (!next) return false; next.click(); return true;",
                           test_id("onboarding-next-btn")):
                break
        self.wait(lambda: not self.exists(test_id("onboarding-next-btn")))

    def unlock(self, password):
        self.fill(test_id("password-unlock-input"), password)
        self.click(test_id("unlock-journal-button"))
        self.wait(lambda: self.exists(test_id("title-input")))
