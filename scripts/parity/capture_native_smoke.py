#!/usr/bin/env python3
"""Capture real 0.80 desktop startup windows. This does not certify any parity cell."""
from __future__ import annotations

import argparse
from contextlib import contextmanager, ExitStack
import ctypes as C
from datetime import datetime, timezone
import errno
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

from PIL import Image, ImageChops, ImageStat

import product_build
from surface_catalogue import PRODUCT_LINE, SURFACE_PACKAGES
from visual_receipts import VIEWPORTS, pixel_signature

ROOT = Path(__file__).resolve().parents[2]
KIND = "native-desktop-startup-smoke"
SCREEN = "1400x1000x24"
THEME = "dark"
SETTINGS = b"""language = "en-US"
theme = "dark"
notifications_enabled = false
close_to_tray = false
use_bundled_core = false
refresh_current_profile_on_start = false
"""
PROFILE = b"mode: rule\nallow-lan: false\nproxies: []\nproxy-groups: []\nrules:\n  - MATCH,DIRECT\n"
NO_NETWORK_SYSCALLS = (
    "connect", "accept", "accept4", "io_uring_setup",
    "io_uring_enter", "io_uring_register", "pidfd_getfd",
)
FD_LAUNCHER = """
import os, sys
os.dup2(int(sys.argv[1]), 3, inheritable=True)
os.set_inheritable(3, True)
os.environ.update(LISTEN_PID=str(os.getpid()), LISTEN_FDS='1')
os.execv(sys.argv[2], sys.argv[2:])
"""
SEAL_PROBE = """
import errno, os, socket
assert not any('proxy' in key.lower() for key in os.environ)
with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
    try:
        sock.connect(('127.0.0.1', 1))
    except OSError as error:
        assert error.errno == errno.EPERM, error
    else:
        raise RuntimeError('new TCP connection unexpectedly permitted')
    # Rust's TcpListener::bind performs bind + listen to probe port availability.
    # The app must still be unable to accept any client on this socket.
    sock.bind(('127.0.0.1', 0))
    sock.listen(1)
    sock.setblocking(False)
    try:
        sock.accept()
    except OSError as error:
        assert error.errno == errno.EPERM, error
    else:
        raise RuntimeError('TCP accept unexpectedly permitted')
try:
    socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
except OSError as error:
    assert error.errno == errno.EPERM, error
else:
    raise RuntimeError('datagram fence failed')
"""


def run(argv, env, timeout=6, check=True, cwd=None):
    return subprocess.run(argv, env=env, timeout=timeout, check=check,
                          cwd=cwd, text=True, capture_output=True)


def require_loopback_namespace():
    # A TCP port probe may briefly listen; refuse a user/physical network.
    interfaces = {line.split(":", 1)[0].strip()
                  for line in Path("/proc/net/dev").read_text().splitlines()[2:]}
    if interfaces != {"lo"}:
        raise ValueError("capture requires a dedicated loopback-only network namespace")


def runtime_environment(scratch: Path) -> dict[str, str]:
    scratch.mkdir(mode=0o700)
    directories = {"HOME": "home", "XDG_RUNTIME_DIR": "runtime",
                   "XDG_CONFIG_HOME": "config", "XDG_DATA_HOME": "data",
                   "XDG_CACHE_HOME": "cache", "XDG_STATE_HOME": "state",
                   "MIHOMO_HOME": "product", "TMPDIR": "tmp"}
    env = {k: str(scratch / name) for k, name in directories.items()}
    for value in env.values():
        Path(value).mkdir(mode=0o700)
    return {**env, "PATH": os.environ.get("PATH", os.defpath),
            **{key: os.environ[key] for key in ("LD_LIBRARY_PATH",) if key in os.environ},
            "LC_ALL": "C.UTF-8", "TZ": "UTC", "GDK_BACKEND": "x11",
            "XDG_SESSION_TYPE": "x11", "GTK_THEME": "Adwaita:dark", "GTK_A11Y": "none",
            "DBUS_SESSION_BUS_ADDRESS": "disabled:", "DBUS_SYSTEM_BUS_ADDRESS": "disabled:",
            "GSETTINGS_BACKEND": "memory", "NO_AT_BRIDGE": "1", "GSK_RENDERER": "cairo",
            "LIBGL_ALWAYS_SOFTWARE": "1", "GDK_SCALE": "1", "GDK_DPI_SCALE": "1",
            "SLINT_SCALE_FACTOR": "1", "RUST_LOG": "warn"}


class ArgComparison(C.Structure):
    _fields_ = [("arg", C.c_uint), ("op", C.c_int),
                ("mask", C.c_uint64), ("value", C.c_uint64)]


def load_seal():
    """Linux syscall fence applied to the child before the binary can run."""
    sec = C.CDLL("libseccomp.so.2", use_errno=True)
    sec.seccomp_init.argtypes, sec.seccomp_init.restype = [C.c_uint32], C.c_void_p
    sec.seccomp_syscall_resolve_name.argtypes = [C.c_char_p]
    sec.seccomp_rule_add_array.argtypes = [
        C.c_void_p, C.c_uint32, C.c_int, C.c_uint, C.POINTER(ArgComparison)]
    sec.seccomp_load.argtypes = [C.c_void_p]
    sec.seccomp_release.argtypes = [C.c_void_p]
    sec.seccomp_release.restype = None
    block = 0x00050000 | errno.EPERM

    def seal():
        ctx = sec.seccomp_init(0x7FFF0000)
        if not ctx:
            raise OSError("seccomp_init failed")
        try:
            def deny(name, comparison=None):
                syscall = sec.seccomp_syscall_resolve_name(name.encode())
                if syscall < 0:
                    raise OSError(f"required syscall cannot be fenced: {name}")
                result = sec.seccomp_rule_add_array(
                    ctx, block, syscall, int(comparison is not None),
                    C.byref(comparison) if comparison is not None else None)
                if result:
                    raise OSError(-result, f"seccomp rule for {name}")

            for syscall in NO_NETWORK_SYSCALLS:
                deny(syscall)
            # Bits 0..3 carry SOCK_*; remaining bits hold CLOEXEC/NONBLOCK.
            # 7 is libseccomp's SCMP_CMP_MASKED_EQ.
            for mode in (socket.SOCK_DGRAM, socket.SOCK_RAW, socket.SOCK_RDM,
                         socket.SOCK_SEQPACKET, 10):  # legacy SOCK_PACKET
                deny("socket", ArgComparison(1, 7, 0xF, mode))
            if result := sec.seccomp_load(ctx):
                raise OSError(-result, "seccomp_load")
        finally:
            sec.seccomp_release(ctx)
    return seal


def terminate(process, own_group=False):
    def send(number):
        try:
            if own_group:
                os.killpg(process.pid, number)
            else:
                process.send_signal(number)
        except ProcessLookupError:
            pass

    send(signal.SIGTERM)
    try:
        process.wait(timeout=3)
    except subprocess.TimeoutExpired:
        send(signal.SIGKILL)
        process.wait(timeout=3)
    if own_group:
        send(signal.SIGKILL)


def await_value(get, process, detail, timeout=18):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise ValueError(f"{detail}: process exited with {process.returncode}")
        if value := get():
            return value
        time.sleep(0.15)
    raise TimeoutError(detail)


@contextmanager
def private_xvfb(scratch, out, env):
    xvfb = shutil.which("Xvfb", path=env["PATH"])
    if xvfb is None:
        raise ValueError("Xvfb with systemd socket activation is required")
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(32)
        host, port = listener.getsockname()
        number = port - 6000
        if host != "127.0.0.1" or number < 1:
            raise ValueError("could not establish an authenticated loopback display")
        auth = scratch / "xauth"
        auth.touch(mode=0o600, exist_ok=False)
        env = {**env, "DISPLAY": f"{host}:{number}", "XAUTHORITY": str(auth)}
        run(["xauth", "-f", str(auth), "add", env["DISPLAY"],
             "MIT-MAGIC-COOKIE-1", secrets.token_hex(16)], env)
        cmd = [xvfb, f":{number}", "-screen", "0", SCREEN, "-dpi", "96",
               "-noreset", "-auth", str(auth), "-nolisten", "tcp", "-nolisten",
               "inet", "-nolisten", "inet6", "-nolisten", "unix", "-nolisten", "local"]
        with (out / "xvfb.log").open("wb") as stream:
            child = subprocess.Popen(
                [sys.executable, "-I", "-c", FD_LAUNCHER, str(listener.fileno()), *cmd],
                env=env, pass_fds=(listener.fileno(),), stdout=stream, stderr=stream)
        listener.close()
        try:
            await_value(lambda: run(["xwininfo", "-root"], env, timeout=2, check=False).returncode == 0,
                        child, "authenticated private Xvfb did not become ready")
            rejected = run(["xwininfo", "-root"], {**env, "XAUTHORITY": "/dev/null"}, check=False)
            if rejected.returncode == 0 or not re.search(r"authorization|magic-cookie", rejected.stderr, re.I):
                raise ValueError("could not prove that the X server rejects unauthenticated clients")
            yield env, port
        finally:
            terminate(child)
            if child.poll() is None:
                raise ValueError("private X server did not terminate")


def native_window(pid, env):
    output = run(["xdotool", "search", "--onlyvisible", "--pid", str(pid)], env, check=False)
    windows = []
    for window in output.stdout.splitlines():
        info = run(["xwininfo", "-id", window], env, check=False).stdout
        size = window_size(info)
        if "Map State: IsViewable" in info and size and min(size) >= 400:
            windows.append(window)
    if len(windows) > 1:
        raise ValueError(f"ambiguous owned native window: {windows}")
    return windows[0] if windows else None


def window_size(info):
    width, height = [re.search(rf"(?m)^  {dimension}: ([0-9]+)$", info)
                     for dimension in ("Width", "Height")]
    return (int(width[1]), int(height[1])) if width and height else None


def fully_painted(path, expected):
    """An X window can resize before GL/native canvas ever paints the new area."""
    with Image.open(path) as shot:
        if shot.size != expected:
            return False
        bounds = shot.convert("RGB").getbbox()
        return bounds == (0, 0, *expected)


def theme_observation(path):
    """The fixture requests dark; measure the client content rather than its label."""
    with Image.open(path) as shot:
        w, h = shot.size
        main = shot.convert("L").crop((w // 3, h // 10, 19 * w // 20, 9 * h // 10))
        median = int(ImageStat.Stat(main).median[0])
    return {"appearance": "dark" if median < 90 else "light" if median > 165 else "unclear",
            "content_luma_median": median}


def settings_fixture(env):
    data = Path(env["MIHOMO_HOME"])
    (data / "settings.toml").write_bytes(SETTINGS)
    configs = data / "configs/engines/mihomo"
    configs.mkdir(parents=True, mode=0o700)
    (configs / "default.yaml").write_bytes(PROFILE)


@contextmanager
def native_product_window(surface, product, workspace, out, xenv, port, channel, seal,
                          prepare=settings_fixture):
    workspace.mkdir(mode=0o700, exist_ok=True)
    env = runtime_environment(workspace / surface)
    for key in ("DISPLAY", "XAUTHORITY"):
        env[key] = xenv[key]
    prepare(env)
    binary, cwd = product["binary_path"], product["working_directory"]
    with ExitStack() as resources:
        sockets = [resources.enter_context(socket.create_connection(("127.0.0.1", port), timeout=3))
                   for _ in range(6)]
        for sock in sockets:
            sock.setblocking(True)
        fds = tuple(sock.fileno() for sock in sockets)
        env.update(LD_PRELOAD=str(channel), MUSICFROG_CAPTURE_X11_PORT=str(port),
                   MUSICFROG_CAPTURE_X11_FDS=",".join(map(str, fds)))
        stream = resources.enter_context((out / f"{surface}.log").open("wb"))
        process = subprocess.Popen(
            [str(binary)], cwd=cwd, env=env, preexec_fn=seal, pass_fds=fds,
            stdout=stream, stderr=stream, start_new_session=True)
        resources.callback(terminate, process, True)
        for sock in sockets:
            sock.close()
        window = await_value(lambda: native_window(process.pid, xenv), process,
                             f"{surface}: no visible product window")
        identity = run(["xprop", "-id", window, "_NET_WM_PID", "WM_NAME", "WM_CLASS"], xenv).stdout
        if not re.search(rf"(?m)^_NET_WM_PID\(CARDINAL\) = {process.pid}$", identity):
            raise ValueError(f"{surface}: native window PID does not match the product")
        if not Path(f"/proc/{process.pid}/exe").samefile(binary):
            raise ValueError(f"{surface}: window process is not the selected executable")
        yield process, window, env, identity


def capture_surface(surface, product, workspace, out, xenv, port, channel, seal):
    frames = []
    with native_product_window(surface, product, workspace, out, xenv, port, channel, seal) as (
            process, window, _, identity):
        run(["xdotool", "mousemove", "1375", "975"], xenv)
        for viewport, (width, height) in VIEWPORTS.items():
            run(["xdotool", "windowsize", window, str(width), str(height)], xenv)
            def expected_size():
                info = run(["xwininfo", "-id", window], xenv).stdout
                return info if window_size(info) == (width, height) else None
            native = await_value(expected_size, process, f"{surface}: expected {width}x{height}")
            time.sleep(1.8)  # time for the first observed owner's snapshot and renderer/layout
            path = out / f"{surface}-{viewport}.png"
            sample = path.with_suffix(".pending.png")
            previous = None

            def settled():
                nonlocal previous
                run(["import", "-silent", "-window", window, str(sample)], xenv, timeout=12)
                if not fully_painted(sample, (width, height)) or not expected_size():
                    previous = None
                    return None
                measured_theme = theme_observation(sample)
                if measured_theme["appearance"] != THEME:
                    previous = None
                    return None
                try:
                    signature = {**pixel_signature(sample), "theme": measured_theme}
                except ValueError:
                    previous = None
                    return None
                key = signature["luma_grid_sha256"]
                stable = key == previous
                previous = key
                return signature if stable else None

            try:
                signature = await_value(settled, process,
                                        f"{surface}: no fully painted stable {THEME} {width}x{height} frame", timeout=15)
                sample.replace(path)
            finally:
                sample.unlink(missing_ok=True)
            frames.append({"surface": surface, "viewport": viewport, "screen": SCREEN,
                           "app_pid": process.pid, "window": int(window), "window_properties": identity,
                           "native_geometry": native, "png": path.name,
                           "png_sha256": product_build.digest(path), "pixels": signature})
    return frames


def product_tree_clean(env, root=ROOT):
    return not run(["git", "status", "--porcelain", "--untracked-files=normal",
                    "--", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", ".cargo",
                    "crates"], env, cwd=root).stdout.strip()


def product_info(surface, binary, manifest, root=ROOT):
    if manifest:
        record = product_build.verify(root, manifest, surface)
        if product_build.impact(root, record)["status"] != "unchanged":
            raise ValueError(f"{surface}: build inputs no longer match this checkout")
        return {"binary_path": root / record["binary"],
                "working_directory": root / record["runtime"] if record["runtime_files"] else root,
                "build_id": record["build_id"], "build_metadata_sha256": product_build.digest(manifest),
                "binary_sha256": record["binary_sha256"], "source_binding": "verified-Cargo-inputs"}
    path = (binary or root / "target/debug" / SURFACE_PACKAGES[surface]).resolve()
    if path.name != SURFACE_PACKAGES[surface] or not path.is_file():
        raise ValueError(f"{surface}: expected a native {SURFACE_PACKAGES[surface]} binary")
    return {"binary_path": path, "working_directory": root, "build_id": None,
            "binary_sha256": product_build.digest(path), "source_binding": "unverified-existing-binary"}


def fonts(env):
    inventory = run(["fc-list", "-f", "%{file}\n"], env).stdout.splitlines()
    return {file: product_build.digest(file) for file in sorted(set(inventory)) if Path(file).is_file()}


def checked_sha(sha, env, root=ROOT):
    if not re.fullmatch(r"[0-9a-f]{40}", sha) or run(
            ["git", "rev-parse", "HEAD"], env, cwd=root).stdout.strip() != sha:
        raise ValueError("checkout must match the exact full --sha")
    return run(["git", "rev-parse", "HEAD^{tree}"], env, cwd=root).stdout.strip()


def compare(baseline, out, candidate, limit):
    old = json.loads(baseline.read_text())
    for key in ("kind", "product_line", "theme", "dpi", "font_sha256",
                "scenario", "fixture_sha256", "capture_stack"):
        if old.get(key) != candidate[key]:
            raise ValueError(f"cannot compare different visual fixture/stack field: {key}")
    keys = lambda frame: (frame["surface"], frame["viewport"])
    frames = {keys(frame): frame for frame in old["frames"]}
    wanted = {(surface, view) for surface in SURFACE_PACKAGES for view in VIEWPORTS}
    if len(old["frames"]) != len(wanted) or set(frames) != wanted:
        raise ValueError("baseline must contain just one frame per surface and viewport")
    comparison = []
    for frame in candidate["frames"]:
        original = frames[keys(frame)]
        reference = (baseline.parent / original["png"]).resolve()
        if not reference.is_relative_to(baseline.parent.resolve()) or product_build.digest(reference) != original["png_sha256"]:
            raise ValueError("baseline frame escaped its bundle or its content digest changed")
        with Image.open(reference) as left, Image.open(out / frame["png"]) as right:
            if left.size != right.size:
                raise ValueError("baseline viewport size differs")
            diff = ImageChops.difference(left.convert("RGB"), right.convert("RGB"))
            r, g, b = diff.split()
            channel_max = ImageChops.lighter(ImageChops.lighter(r, g), b)
            fraction = 1.0 - channel_max.histogram()[0] / (right.width * right.height)
        comparison.append({"surface": frame["surface"], "viewport": frame["viewport"],
                           "pixel_difference_fraction": fraction, "within_limit": fraction <= limit})
    return comparison


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sha", required=True)
    parser.add_argument("--out", type=Path, required=True, help="new scratch evidence directory")
    for surface in SURFACE_PACKAGES:
        choice = parser.add_mutually_exclusive_group()
        choice.add_argument(f"--{surface}-binary", type=Path)
        choice.add_argument(f"--{surface}-build", type=Path, help="archived product_build.py manifest")
    parser.add_argument("--baseline", type=Path, help="previous smoke receipt.json, same visual fixture")
    parser.add_argument("--max-changed-fraction", type=float, default=0.0)
    args = parser.parse_args(argv)
    if not 0.0 <= args.max_changed_fraction <= 1.0:
        parser.error("--max-changed-fraction must be between 0 and 1")
    if not sys.platform.startswith("linux"):
        parser.error("native smoke requires Linux, Xvfb/systemd sockets and libseccomp")
    if bool(args.nsh_build) != bool(args.slint_build):
        parser.error("use both archived build manifests or neither")
    if args.nsh_build:
        os.environ["CARGO_NET_OFFLINE"] = "true"
    out = args.out.resolve()
    try:
        with tempfile.TemporaryDirectory(prefix="native-ui-smoke-") as scratch:
            work = Path(scratch)
            base_env = runtime_environment(work / "driver")
            require_loopback_namespace()
            tree = checked_sha(args.sha, base_env)
            clean = product_tree_clean(base_env)
            if args.nsh_build and not clean:
                raise ValueError("pinned product capture requires clean Cargo inputs")
            products = {surface: product_info(surface, getattr(args, f"{surface}_binary"),
                                               getattr(args, f"{surface}_build"))
                        for surface in SURFACE_PACKAGES}
            seal = load_seal()
            subprocess.run([sys.executable, "-I", "-c", SEAL_PROBE],
                           env=base_env, preexec_fn=seal, check=True, timeout=8)
            out.mkdir(parents=True, exist_ok=False)
            channel = work / "native_x11_channel.so"
            run(["cc", "-shared", "-fPIC", "-O2", "-Wall", "-Wextra", "-Werror",
                 str(Path(__file__).with_name("native_x11_channel.c")), "-o", str(channel)],
                base_env, timeout=30)
            frames = []
            font_sha256 = fonts(base_env)
            if not font_sha256:
                raise ValueError("fontconfig reported no available fonts")
            with private_xvfb(work, out, base_env) as (xenv, port):
                for surface, product in products.items():
                    frames.extend(capture_surface(surface, product, work, out, xenv, port, channel, seal))
            if checked_sha(args.sha, base_env) != tree or (args.nsh_build and not product_tree_clean(base_env)) or any(
                    product_build.digest(product["binary_path"]) != product["binary_sha256"]
                    for product in products.values()):
                raise ValueError("checkout or product executable changed during capture")
            report = {
                "kind": KIND, "product_line": PRODUCT_LINE, "certifies_parity": False,
                "captured_at_utc": datetime.now(timezone.utc).isoformat(timespec="seconds"),
                "commit": args.sha, "tree": tree, "product_tree_clean": clean,
                "scenario": "startup-overview/no-user-data", "requested_language": "en-US",
                "theme": THEME, "dpi": 96, "font_sha256": font_sha256,
                "fixture_sha256": hashlib.sha256(SETTINGS + b"\0" + PROFILE).hexdigest(),
                "capture_stack": {"server": product_build.digest(shutil.which("Xvfb", path=base_env["PATH"])),
                                  "capture": product_build.digest(shutil.which("import", path=base_env["PATH"])),
                                  "dpi_scale": 1, "GTK": "GSK Cairo", "Slint": "winit/femtovg software GL"},
                "egress": "seccomp before exec; pre-established authenticated X11 loopback sockets only",
                "tool_sha256": {tool.name: product_build.digest(tool) for tool in (
                    Path(__file__), Path(__file__).with_name("native_x11_channel.c"))},
                "log_sha256": {path.name: product_build.digest(path) for path in sorted(out.glob("*.log"))},
                "products": {surface: {k: v for k, v in product.items() if not isinstance(v, Path)}
                             for surface, product in products.items()},
                "frames": frames,
            }
            if args.baseline:
                report["regression"] = compare(args.baseline, out, report, args.max_changed_fraction)
            (out / "receipt.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
            print(f"{KIND}: {len(frames)} real native frames; {out / 'receipt.json'} (not parity certification)")
            if not all(cell["within_limit"] for cell in report.get("regression", [])):
                return 1
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"{KIND}: refused: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
