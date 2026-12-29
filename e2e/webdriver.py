"""A tiny W3C WebDriver client (standard library only) for driving the app through
tauri-driver. See e2e/README.md."""

import http.client
import json
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import time
import urllib.error
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent


def app_path(
    env: dict[str, str] | None = None,
    root: pathlib.Path = ROOT,
    platform: str | None = None,
) -> str:
    """Returns the debug app path (`APP_BIN`, else `target/debug/app` or `app.exe` on Windows)."""
    source = os.environ if env is None else env
    explicit = source.get("APP_BIN", "").strip()
    if explicit:
        return explicit
    plat = sys.platform if platform is None else platform
    binary = "app.exe" if plat.startswith("win") else "app"
    return str(root / "target" / "debug" / binary)


def native_driver(
    env: dict[str, str] | None = None,
    platform: str | None = None,
    which=shutil.which,
) -> str:
    """Finds the OS WebDriver binary for `tauri-driver --native-driver`."""
    source = os.environ if env is None else env
    plat = sys.platform if platform is None else platform
    if plat.startswith("win"):
        for key in ("MSEDGEDRIVER", "NATIVE_DRIVER"):
            val = source.get(key, "").strip()
            if val:
                return val
        found = which("msedgedriver.exe") or which("msedgedriver")
        if found:
            return found
        for key in ("EDGEWEBDRIVER", "EdgeWebDriver"):
            folder = source.get(key, "").strip()
            if folder:
                return str(pathlib.Path(folder) / "msedgedriver.exe")
        return "msedgedriver.exe"
    explicit = source.get("WEBKIT_WEBDRIVER", "").strip()
    if explicit:
        return explicit
    return which("WebKitWebDriver") or "WebKitWebDriver"


def tauri_capabilities(
    application: str | None = None,
    *,
    env: dict[str, str] | None = None,
    root: pathlib.Path = ROOT,
    platform: str | None = None,
) -> dict:
    """Builds the WebDriver `alwaysMatch` capabilities naming the Tauri application."""
    return {"tauri:options": {"application": application or app_path(env=env, root=root, platform=platform)}}


def edge_attach_capabilities(debugger_address: str) -> dict:
    """Builds Edge WebDriver capabilities to attach to an already-launched WebView2 app."""
    return {
        "browserName": "webview2",
        "ms:edgeChromium": True,
        "ms:edgeOptions": {"debuggerAddress": debugger_address},
    }


def start_driver(
    port: int,
    env: dict[str, str],
    log,
    *,
    native: str | None = None,
    driver_bin: str | None = None,
) -> subprocess.Popen:
    """Starts `tauri-driver` on `port` wired to the OS native WebDriver."""
    exe = driver_bin or shutil.which("tauri-driver") or ("tauri-driver.exe" if sys.platform.startswith("win") else "tauri-driver")
    return subprocess.Popen(
        [exe, "--port", str(port), "--native-driver", native or native_driver(env)],
        env=env,
        stdout=log,
        stderr=subprocess.STDOUT,
    )


class WebDriverError(Exception):
    pass


def running_copies(application: str) -> list[int]:
    """The processes that run `application` now (Linux; elsewhere none are looked for)."""
    want = os.path.realpath(application)
    found = []
    for entry in os.listdir("/proc") if sys.platform == "linux" else []:
        if entry.isdigit():
            try:
                exe = os.readlink(f"/proc/{entry}/exe")
            except OSError:  # it ended, or is another user's
                continue
            if exe.removesuffix(" (deleted)") == want:
                found.append(int(entry))
    return found


def wait_until_gone(application: str, timeout: float = 30.0) -> None:
    """Waits for the copy an earlier session left closing. The app runs once per desktop: a
    second start hands over to the first and ends, and the driver then waits for a page that
    never comes, for as long as it is let."""
    deadline = time.monotonic() + timeout
    while pids := running_copies(application):
        if time.monotonic() > deadline:
            raise WebDriverError(f"another copy of {application} is still running: {pids}")
        time.sleep(0.05)


def end_copies(application: str, timeout: float = 5.0) -> None:
    """Sees the app out after a session. WebKitWebDriver answers "deleted" while another of its
    threads is still about to kill the app: a driver ended right then leaves the app open."""
    try:
        wait_until_gone(application, timeout)
    except WebDriverError:
        for pid in running_copies(application):
            try:
                os.kill(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        wait_until_gone(application)


class Session:
    def __init__(self, base: str, capabilities: dict):
        self.base = base.rstrip("/")
        self.application = capabilities.get("tauri:options", {}).get("application")
        if self.application:
            wait_until_gone(self.application)
        r = self._req("POST", "/session", {"capabilities": {"alwaysMatch": capabilities}})
        self.id = r["sessionId"]

    def _req(self, method: str, path: str, body=None):
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(self.base + path, data=data, method=method)
        req.add_header("Content-Type", "application/json")
        for attempt in range(3):
            try:
                with urllib.request.urlopen(req, timeout=600) as resp:
                    payload = json.loads(resp.read().decode() or "{}")
                return payload.get("value", payload)
            except urllib.error.HTTPError as e:
                raise WebDriverError(f"{method} {path}: {e.code} {e.read().decode()[:500]}") from None
            except (ConnectionError, http.client.RemoteDisconnected, urllib.error.URLError) as e:
                # WebKitWebDriver occasionally drops a connection; the session survives.
                if attempt == 2:
                    raise WebDriverError(f"{method} {path}: {e}") from None
                time.sleep(1.0)
        raise WebDriverError("unreachable")

    def _s(self, path: str) -> str:
        return f"/session/{self.id}{path}"

    def quit(self):
        try:
            self._req("DELETE", self._s(""))
        except Exception:
            pass
        if self.application:
            end_copies(self.application)

    def window_handles(self) -> list[str]:
        return list(self._req("GET", self._s("/window/handles")) or [])

    def switch_to_window(self, handle: str) -> None:
        self._req("POST", self._s("/window"), {"handle": handle})

    def current_url(self) -> str:
        return str(self._req("GET", self._s("/url")) or "")

    def execute(self, script: str, *args):
        return self._req("POST", self._s("/execute/sync"), {"script": script, "args": list(args)})

    def execute_async(self, script: str, *args):
        return self._req("POST", self._s("/execute/async"), {"script": script, "args": list(args)})

    def invoke(self, command: str, args: dict | None = None):
        """Calls a Tauri command through the webview's IPC, as the UI does."""
        result = self.execute_async(
            """
            const [cmd, args, done] = arguments;
            window.__TAURI_INTERNALS__.invoke(cmd, args)
              .then(v => done({ok: true, value: v}))
              .catch(e => done({ok: false, error: e}));
            """,
            command,
            args or {},
        )
        if not result.get("ok"):
            raise WebDriverError(f"{command} failed: {json.dumps(result.get('error'))[:800]}")
        return result.get("value")

    def find(self, css: str):
        r = self._req("POST", self._s("/element"), {"using": "css selector", "value": css})
        return next(iter(r.values()))

    def find_all(self, css: str):
        r = self._req("POST", self._s("/elements"), {"using": "css selector", "value": css})
        return [next(iter(e.values())) for e in r]

    def click(self, element_id: str):
        self._req("POST", self._s(f"/element/{element_id}/click"), {})

    def type(self, element_id: str, text: str):
        self._req("POST", self._s(f"/element/{element_id}/value"), {"text": text})

    def text(self, element_id: str) -> str:
        return self._req("GET", self._s(f"/element/{element_id}/text"))

    def page_text(self) -> str:
        return self.execute("return document.body.innerText;")

    def screenshot(self, path: str):
        import base64

        png = self._req("GET", self._s("/screenshot"))
        with open(path, "wb") as f:
            f.write(base64.b64decode(png))

    def wait_for(self, predicate, timeout: float = 60, what: str = "condition"):
        end = time.time() + timeout
        last = None
        while time.time() < end:
            try:
                last = predicate()
                if last:
                    return last
            except WebDriverError:
                pass
            time.sleep(0.25)
        raise WebDriverError(f"timed out waiting for {what} (last: {str(last)[:200]})")

    def wait_text(self, needle: str, timeout: float = 60):
        return self.wait_for(lambda: needle in self.page_text(), timeout, f"text {needle!r}")

    def click_menu_item(self, label: str, timeout: float = 20):
        """Clicks the item of the open menu whose text contains `label`. Use this, not
        `click_button`, when a button elsewhere on the page can carry the same text (a
        model's name is also on the menu's own trigger and on the welcome screen)."""

        def find():
            el = self.execute(
                """
                const label = arguments[0];
                return [...document.querySelectorAll('[role=menuitem]')]
                  .find(b => (b.innerText || '').includes(label)) || null;
                """,
                label,
            )
            return el or False

        el = self.wait_for(find, timeout, f"menu item {label!r}")
        self._pointer_click(find, el)

    def _pointer_click(self, find, el, wait: float = 5.0):
        """A real pointer click on `el` (as `find` returned it). A click refused because a
        dialog or menu that is closing still covers the element (its fade-out ends later on a
        busy machine) is tried again, with the element found afresh, until nothing covers it,
        for up to `wait` seconds; a refused click sends no events, so none is doubled. If the
        element is scrolled outside its scroll container (for example a lower Settings section
        tab), scroll it into view once and retry the real pointer click before falling back to a
        DOM click (menu triggers and tabs act on pointer down, not DOM click)."""
        end = time.time() + wait
        scrolled = False
        while True:
            try:
                self.click(next(iter(el.values())))
                return
            except WebDriverError as e:
                if "element click intercepted" in str(e) and time.time() < end:
                    time.sleep(0.2)
                    el = find() or el
                    continue
                if not scrolled:
                    scrolled = True
                    try:
                        self.execute(
                            "arguments[0].scrollIntoView({block: 'center', inline: 'nearest'});",
                            el,
                        )
                        time.sleep(0.1)
                        el = find() or el
                        continue
                    except WebDriverError:
                        pass
                self.execute("arguments[0].click();", el)
                return

    def click_button(self, label: str, timeout: float = 20):
        """Clicks (with a real pointer click) the first visible button or menu item whose
        text contains `label` or whose aria-label equals it."""

        def find():
            el = self.execute(
                """
                const label = arguments[0];
                const visible = e => !!(e.offsetWidth || e.offsetHeight || e.getClientRects().length);
                return [...document.querySelectorAll('button,[role=menuitem],[role=menuitemcheckbox],[role=menuitemradio],[role=radio],[role=option]')]
                  .find(b => visible(b) && ((b.innerText || '').includes(label) || (b.getAttribute('aria-label') || '') === label)) || null;
                """,
                label,
            )
            return el or False

        el = self.wait_for(find, timeout, f"button {label!r}")
        self._pointer_click(find, el)


def settings_tab(s, tab: str):
    """Opens section `tab` of the open Settings dialog and waits until it shows. In wide windows
    the tab is found among the dialog's own tabs, scrolled into view and given a real pointer
    click; below 800 px (`max-[800px]:hidden`, B15.3) the list gives way to the `Settings section`
    drop-down, which this helper opens instead."""

    hidden = s.execute(
        """
        const list = document.querySelector('[role=dialog] [role=tablist][aria-label="Settings sections"]');
        return !list || list.getBoundingClientRect().width < 1;
        """
    )
    if hidden:
        def find_combo():
            return s.execute(
                """
                return document.querySelector('[role=dialog] [data-settings-picker] [role=combobox]') || null;
                """
            ) or False

        combo = s.wait_for(find_combo, 10, "Settings section combobox")
        s._pointer_click(find_combo, combo)

        def find_option():
            return s.execute(
                """
                return [...document.querySelectorAll('[role=listbox] [role=option]')]
                  .find(o => o.innerText.trim() === arguments[0]) || null;
                """,
                tab,
            ) or False

        opt = s.wait_for(find_option, 10, f"settings option {tab!r}")
        s._pointer_click(find_option, opt)
    else:
        def find():
            el = s.execute(
                """
                return [...document.querySelectorAll(
                  '[role=dialog] [role=tablist][aria-label="Settings sections"] [role=tab]')]
                  .find(t => t.innerText.trim() === arguments[0]) || null;
                """,
                tab,
            )
            return el or False

        el = s.wait_for(find, 10, f"settings tab {tab!r}")
        s.execute("arguments[0].scrollIntoView({block: 'center', inline: 'nearest'});", el)
        time.sleep(0.1)
        s._pointer_click(find, el)

    # The page must really open, or a script would pass without loading it.
    s.wait_for(
        lambda: s.execute(
            "return [...document.querySelectorAll('[role=dialog] [role=tab][aria-selected=true]')]"
            ".some(t => t.innerText.trim() === arguments[0]);",
            tab,
        ),
        10,
        f"settings page {tab!r}",
    )


def close_settings(s):
    """Closes the Settings dialog with its own Close button and waits until it is gone."""
    s.execute("document.querySelector('[role=dialog] button[aria-label=\"Close settings\"]').click();")
    s.wait_for(
        lambda: s.execute("return !document.querySelector('[aria-label=\"Settings sections\"]');"),
        10,
        "Settings closed",
    )


def studio_tab(s, label: str):
    """Studio's [Pictures | Video | Remix] tab `label` (the top bar's), with a real pointer click,
    once it is chosen."""
    tabs = '[data-studio-view] header [role=tablist][aria-label="Pictures, video, or remix"] [role=tab]'

    def find():
        el = s.execute(
            f"return [...document.querySelectorAll('{tabs}')].find(t => t.innerText.trim() === arguments[0]) || null;",
            label,
        )
        return el or False

    el = s.wait_for(find, 10, f"Studio tab {label!r}")
    s._pointer_click(find, el)
    s.wait_for(
        lambda: s.execute(
            f"""
            return [...document.querySelectorAll('{tabs}')]
              .some(t => t.innerText.trim() === arguments[0] && t.getAttribute('aria-selected') === 'true');
            """,
            label,
        ),
        10,
        f"Studio tab {label!r} chosen",
    )
