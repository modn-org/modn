"""Shared verifier harness: bootstrap, binaries, app driver and helpers.

Importing this module re-runs the entry script under `uv` when the interpreter
lacks `uiautomation`, then imports the UI Automation driver. The re-run happens
at import time so that the `uia` import below always succeeds.
"""

import json
import os
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

REPO = Path(__file__).resolve().parents[4]
TARGET = Path(os.environ["CARGO_TARGET_DIR"]) if os.environ.get("CARGO_TARGET_DIR") else REPO / "target"


def bootstrap():
    """Re-runs under uv while the interpreter lacks a required package."""
    for name in ("uiautomation", "yaml"):
        try:
            __import__(name)
        except ImportError:
            break
    else:
        return
    if os.environ.get("MODN_UIA_BOOTSTRAP") == "1":
        raise SystemExit(f"{name} is unavailable")
    os.environ["MODN_UIA_BOOTSTRAP"] = "1"
    command = [
        "uv", "run", "--no-project", "--with", "uiautomation", "--with", "blake3",
        "--with", "pyyaml", "python",
        str(Path(sys.argv[0]).resolve()), *sys.argv[1:],
    ]
    raise SystemExit(subprocess.call(command))


bootstrap()

import fixtures  # noqa: E402
import uia  # noqa: E402
from fixtures import Fixture, run, snapshot  # noqa: E402

BLOCKED_PLAN = None


class Binaries:
    """The three executables the journeys drive, with CLI overrides applied."""

    def __init__(self, target=None):
        debug = Path(target or TARGET) / "debug"
        self.app = debug / "modn-desktop.exe"
        self.cli = debug / "modn.exe"
        self.test_backend = debug / "modn-desktop-test-backend.exe"

    def override(self, app=None, cli=None, test_backend=None):
        if app:
            self.app = Path(app)
        if cli:
            self.cli = Path(cli)
        if test_backend:
            self.test_backend = Path(test_backend)

    def paths(self):
        return [self.app, self.cli, self.test_backend]

    def missing(self):
        return [path for path in self.paths() if not path.is_file()]


TEST_OVERRIDES = (b"MODN_APPDATA", b"MODN_STORE_LIBRARIES", b"MODN_TEST_PROVIDER_SERVER")


def lacks_test_overrides(cli):
    """Returns the fixture override names that the CLI binary does not contain.

    The CLI compiles these overrides out unless `modn-core/test-instruction-budget`
    and `modn-core/test-provider-server` are on. Without them it reads the real
    Steam library, installs into the real game folders and asks the real online
    mod site. The names appear in the binary only when the features are on.
    """
    data = Path(cli).read_bytes()
    return [name.decode() for name in TEST_OVERRIDES if name not in data]


VERIFICATION_MARKER = b"MODN_VERIFY_CLIPBOARD_FILE"


def lacks_verification_feature(app):
    """True when the desktop app binary lacks the `verification` feature.

    The marker exists in the binary only with that feature. Without it the app
    writes the real Windows clipboard, which the verifier must never touch.
    """
    return VERIFICATION_MARKER not in Path(app).read_bytes()


BINARIES = Binaries()


def wait_toasts_gone(session, names, context, timeout=15):
    """Waits until no control has one of `names`, so a later wait cannot match it.

    A toast lives for eight seconds, and a toast action removes its toast before
    the action runs. Two operations with the same toast text can overlap, and the
    second wait would then return before its operation ends. Every toast guard
    of the journeys uses this one helper.
    """
    if isinstance(names, str):
        names = (names,)
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if not any(session.exists(name=name) for name in names):
            return
        time.sleep(0.1)
    raise uia.Failure(
        f"A toast named {list(names)!r} was still visible before {context} after {timeout} seconds"
    )


OFFSCREEN = "MODN_VERIFY_OFFSCREEN"
SW_SHOWNOACTIVATE = 4


def no_activate_startupinfo():
    """Asks Windows to show the first app window without activating it."""
    info = subprocess.STARTUPINFO()
    info.dwFlags |= subprocess.STARTF_USESHOWWINDOW
    info.wShowWindow = SW_SHOWNOACTIVATE
    return info


class App:
    """One launched `modn-desktop.exe`, addressed only by its process id."""

    def __init__(self, fixture, backend, extra_env=None):
        self.fixture = fixture
        self.backend = Path(backend).resolve()
        self.extra_env = extra_env or {}
        self.process = None
        self.session = None
        self.stderr = None

    def launch_environment(self):
        """The app environment: fixture paths plus the off-screen request.

        `MODN_VERIFY_OFFSCREEN=1` makes a verification build open its window
        off-screen, inactive and without a taskbar button.
        """
        env = self.fixture.environment()
        env.update(self.extra_env)
        env[OFFSCREEN] = "1"
        return env

    def launch(self, timeout=40):
        env = self.launch_environment()
        self.stderr = open(self.fixture.evidence / "app-stderr.txt", "w", encoding="utf-8")
        args = [
            str(BINARIES.app),
            "--backend", str(self.backend),
            "--state-dir", str(self.fixture.state),
            "--data-dir", str(self.fixture.data),
            "--evidence-dir", str(self.fixture.evidence / "backend"),
        ]
        if self.fixture.modules.is_dir() and any(self.fixture.modules.iterdir()):
            args += ["--module-dir", str(self.fixture.modules)]
        self.process = subprocess.Popen(
            args, env=env, stdout=self.stderr, stderr=self.stderr,
            creationflags=subprocess.CREATE_NO_WINDOW,
            startupinfo=no_activate_startupinfo(),
        )
        self.stderr.close()
        (self.fixture.evidence / "launch.json").write_text(
            json.dumps({"args": args, "pid": self.process.pid}, indent=2), encoding="utf-8")
        try:
            self.session = uia.Session(self.process.pid, self.fixture.evidence).attach(timeout)
        except Exception:
            self.kill()
            raise
        return self

    def close(self, timeout=45):
        if self.process is None or self.process.poll() is not None:
            return self.process.returncode if self.process else None
        for dialog in self.session.extra_windows():
            answered = False
            for answer in ("OK", "Cancel"):
                if answer in uia.dialog_buttons(dialog):
                    try:
                        uia.answer_dialog(dialog, self.session, answer, timeout=2)
                        answered = True
                        break
                    except Exception:
                        continue
            if answered:
                continue
            for control in uia._walk(dialog):
                if control.Name == "Close":
                    try:
                        self.session.activate(control)
                        break
                    except Exception:
                        continue
        self.session.request_close()
        try:
            self.process.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait(timeout=10)
        return self.process.returncode

    def kill(self):
        if self.process is None:
            return
        if self.process.poll() is None:
            self.process.kill()
        try:
            self.process.wait(timeout=10)
        except subprocess.TimeoutExpired as error:
            raise uia.Failure(f"App process {self.process.pid} did not exit") from error


class Runner:
    def __init__(self, args):
        self.args = args
        self.assertions = 0
        self.results = []
        self.cleanup = []
        self.measures = {}

    def check(self, condition, message):
        uia.require(condition, message)
        self.assertions += 1

    def measure(self, name, seconds):
        self.measures[name] = seconds
        print(f"    {name}: {seconds} s")

    def journey(self, name, function):
        started = time.monotonic()
        mark = len(self.cleanup)
        evidence_mark = len(fixtures.CREATED)
        error_message = None
        self.measures = {}
        try:
            function()
        except Exception as error:  # noqa: BLE001 - every failure is recorded
            error_message = f"{type(error).__name__}: {error}" if str(error) else type(error).__name__
        actions = self.cleanup[mark:]
        del self.cleanup[mark:]
        failures = self.clean(actions)
        if error_message and failures:
            status = f"failed: {error_message}; cleanup: {'; '.join(failures)}"
        elif error_message:
            status = f"failed: {error_message}"
        elif failures:
            status = f"failed: cleanup: {'; '.join(failures)}"
        else:
            status = "passed"
        evidence = [str(path) for path in fixtures.CREATED[evidence_mark:]]
        self.results.append({
            "journey": name,
            "status": status,
            "seconds": round(time.monotonic() - started, 1),
            "evidence": evidence,
            **({"measures": self.measures} if self.measures else {}),
        })
        print(f"  {name}: {status}")
        for path in evidence:
            print(f"  evidence: {path}")

    def clean(self, actions=None):
        failures = []
        remaining = self.cleanup if actions is None else actions
        for action in reversed(remaining):
            try:
                action()
            except Exception as error:  # noqa: BLE001 - each cleanup failure is reported
                failures.append(f"{action}: {error}")
        if actions is None:
            self.cleanup.clear()
        return failures


def cli(fixture, *args):
    return run(
        [BINARIES.cli, "--json", "--state-dir", fixture.state, *args],
        env=fixture.environment(),
    )


def wait_control(self, name=None, prefix=None, control_type=None, timeout=90):
    """Waits for a control and returns the node the wait found.

    Re-renders can replace a node between a wait and a second lookup, so
    callers activate the returned node instead of searching again.
    """
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        matches = self.find_all(name=name, prefix=prefix, control_type=control_type)
        if matches:
            return matches[0]
        time.sleep(0.2)
    raise uia.Failure(f"Timed out waiting for control {name or prefix}")


def wait_cards(self, prefix, timeout=90):
    """Waits for one Home card whose accessible name starts with `prefix`."""
    return self.wait_control(prefix=prefix, control_type="ButtonControl", timeout=timeout)


uia.Session.wait_control = wait_control
uia.Session.wait_cards = wait_cards

TDM_CLICK_BUTTON = 0x0400 + 102


def _dialog_window(dialog, session):
    """The HWND of the live dialog, refreshed after a stale UIA node."""
    try:
        handle = dialog.NativeWindowHandle
    except Exception:
        handle = 0
    if handle and uia._win32().IsWindow(handle):
        return handle
    for window in uia.titled_windows(session):
        try:
            candidate = window.NativeWindowHandle
        except Exception:
            continue
        if candidate and uia._win32().IsWindow(candidate):
            return candidate
    return 0


def _dialog_button(dialog, session, name):
    """The live answer button, rebuilt from the dialog window handle.

    A UI Automation proxy can disconnect while its dialog is still open, so
    every attempt starts from a fresh element instead of reusing a node.
    """
    handle = _dialog_window(dialog, session)
    if not handle:
        return None, 0
    try:
        window = uia.auto.ControlFromHandle(handle)
    except Exception:
        return None, handle
    for control in uia._walk(window):
        if uia._answer_role(control) == name:
            return control, handle
    return None, handle


def answer_dialog(dialog, session, name, timeout=15):
    """Answers a native dialog with `name`: OK, Cancel, Yes or No.

    The button resolves by Win32 control id, so a localized label still
    selects the intended answer. The confirmation is a TaskDialog, whose UI
    Automation Invoke can be dropped while the dialog stays open, so the answer
    first posts the documented TaskDialog button message and only falls back to
    Invoke. The answer counts only once the dialog window is gone; an
    unanswered dialog is retried with a fresh element.
    """
    uia.require(name in uia.DIALOG_BUTTON_IDS, f"Unknown dialog answer {name!r}")
    control_id = int(uia.DIALOG_BUTTON_IDS[name])
    deadline = time.monotonic() + timeout
    last = "it did not open"
    while time.monotonic() < deadline:
        control, handle = _dialog_button(dialog, session, name)
        if not handle:
            return None
        if control is None:
            last = f"it has no {name} button"
            time.sleep(0.1)
            continue
        uia._win32().PostMessageW(handle, TDM_CLICK_BUTTON, control_id, 0)
        until = time.monotonic() + min(3.0, deadline - time.monotonic())
        while time.monotonic() < until:
            if not uia._win32().IsWindow(handle):
                return control
            time.sleep(0.05)
        try:
            session.activate(control)
        except Exception as error:  # noqa: BLE001 - a retry uses a fresh node
            last = f"activation failed: {error}"
        until = time.monotonic() + min(3.0, deadline - time.monotonic())
        while time.monotonic() < until:
            if not uia._win32().IsWindow(handle):
                return control
            time.sleep(0.05)
        last = f"it stayed open after {name}"
    raise uia.Failure(f"Cannot answer the dialog with {name}: {last}")


def dismiss(dialog, session, name="OK"):
    return answer_dialog(dialog, session, name)


uia.answer_dialog = answer_dialog
uia.dismiss = dismiss


def open_page(session, name):
    """Opens one page of the current game: Home, Browse, Installed or Collections."""
    session.activate(session.wait_control(name=name, control_type="HyperlinkControl"))
    session.wait_for(
        lambda s: s.find_all(name=name, control_type="TextControl"), f"the {name} page"
    )


def install_via_dialog(session, archive):
    session.click(prefix="Install a local archive in")
    uia.set_file_dialog(uia.dialog_for(session), archive, session)


def test_backend_state(fixture, mode):
    fixture.state.mkdir(parents=True, exist_ok=True)
    (fixture.state / "test-backend.marker").write_text("disposable", encoding="utf-8")
    (fixture.state / "mode").write_text(mode, encoding="utf-8")
    (fixture.state / "game").mkdir(exist_ok=True)
    (fixture.state / "game" / "TestGame.exe").write_bytes(b"fixture")
