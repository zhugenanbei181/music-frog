#!/usr/bin/env python3
"""Typed Linux TUN probe over a locked Mihomo binary.

The result is one of four explicit variants. No boolean or optional flag
combination encodes a fifth, implicit state:

* ``Proven`` -- digest, capabilities, PATCH and controller readback all hold;
* ``PermissionRequired`` -- the binary lacks a required capability or the
  controller denied the TUN write for an authorization reason;
* ``Unsupported`` -- an input, dependency, transport or core capability is
  absent or malformed, including a readback that did not become true;
* ``ExternalTunConflict`` -- a pre-existing TUN or route owner was observed.

``Proven`` is deliberately narrow. It does not prove a real desktop session,
traffic through the tunnel, or Bevy/Slint target behavior.
"""

from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass
import hashlib
import json
import os
from pathlib import Path
import pwd
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from typing import Callable
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen

EXPECTED_CAPABILITIES = "cap_net_admin,cap_net_bind_service+ep"
TARGET_TRIPLE = "x86_64-unknown-linux-gnu"
DIGEST_PATTERN = re.compile(r"[0-9a-f]{64}\Z")
CAPABILITY_PATTERN = re.compile(r"([a-z_][a-z0-9_]*)(?:\+([a-z]+))?")

PROVEN = "Proven"
PERMISSION_REQUIRED = "PermissionRequired"
UNSUPPORTED = "Unsupported"
EXTERNAL_TUN_CONFLICT = "ExternalTunConflict"
RESULTS = (PROVEN, PERMISSION_REQUIRED, UNSUPPORTED, EXTERNAL_TUN_CONFLICT)

CONTROLLER_CONFLICT_MARKERS = (
    "tun conflict",
    "tun already",
    "external tun",
    "route conflict",
    "route exists",
    "device exists",
    "tun device already",
    "file exists",
)
AUTHORIZATION_MARKERS = (
    "permission denied",
    "unauthorized",
    "operation not permitted",
    "cap_net_admin",
    "cap_net_bind_service",
    "forbidden",
    "401",
    "403",
)


@dataclass(frozen=True)
class ProbeResult:
    """The typed terminal result of one probe run."""

    result: str
    reason: str
    digest: str = ""
    capabilities: str = ""
    readback: str = "unobserved"
    result_exits: dict[str, int] | None = None

    def as_dict(self) -> dict[str, object]:
        payload = asdict(self)
        if payload["result_exits"] is None:
            payload.pop("result_exits")
        return payload


class ResultReached(Exception):
    """Internal control flow carrying one terminal typed result."""

    def __init__(self, result: ProbeResult) -> None:
        super().__init__(result.reason)
        self.probe_result = result


def terminate(
    result: str,
    reason: str,
    *,
    digest: str = "",
    capabilities: str = "",
    readback: str = "unobserved",
) -> None:
    assert result in RESULTS
    raise ResultReached(ProbeResult(
        result=result,
        reason=reason,
        digest=digest,
        capabilities=capabilities,
        readback=readback,
    ))


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def locked_binary(asset_lock: Path) -> tuple[str, str]:
    """Read the version and the locked Linux amd64 digest from the asset lock."""
    try:
        payload = json.loads(asset_lock.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        terminate(UNSUPPORTED, f"the Mihomo asset lock is unreadable: {error}")
    version = payload.get("version")
    if not isinstance(version, str) or not re.fullmatch(r"v\d+\.\d+\.\d+", version):
        terminate(UNSUPPORTED, "the Mihomo asset lock has no canonical version")
    matches = [
        asset for asset in payload.get("assets", [])
        if isinstance(asset, dict) and asset.get("target") == TARGET_TRIPLE
    ]
    if len(matches) != 1:
        terminate(UNSUPPORTED, "the Mihomo asset lock has no unique Linux amd64 asset")
    digest = matches[0].get("binary_sha256")
    if not isinstance(digest, str) or not DIGEST_PATTERN.fullmatch(digest):
        terminate(UNSUPPORTED, "the Mihomo asset lock has no valid Linux amd64 binary digest")
    return version, digest


def read_capabilities(binary: Path) -> str:
    """Read file capabilities without mutating the executable."""
    getcap = shutil.which("getcap")
    if getcap is None:
        terminate(UNSUPPORTED, "getcap is unavailable; capabilities cannot be observed")
    try:
        completed = subprocess.run(
            [getcap, str(binary)], capture_output=True, text=True, check=False, timeout=10)
    except (OSError, subprocess.SubprocessError) as error:
        terminate(UNSUPPORTED, f"getcap failed: {error}")
    if completed.returncode != 0:
        terminate(UNSUPPORTED, f"getcap exited {completed.returncode}: {completed.stderr.strip()}")
    raw = completed.stdout.strip()
    if not raw or " no capabilities" in raw.lower():
        return "none"
    return raw.split(" = ", 1)[-1].strip()


def capability_set(capabilities: str) -> dict[str, str]:
    if capabilities == "none":
        return {}
    if " = " in capabilities:
        capabilities = capabilities.split(" = ", 1)[-1].strip()
    if capabilities.endswith("+ep"):
        capabilities = capabilities[:-3]
    found = {
        name: (flags or "ep").lower()
        for name, flags in CAPABILITY_PATTERN.findall(capabilities)
        if name.startswith("cap_")
    }
    return found


def capability_state(binary: Path, digest: str = "") -> str:
    capabilities = read_capabilities(binary)
    observed = capability_set(capabilities)
    required = capability_set(EXPECTED_CAPABILITIES)
    missing = sorted(name for name, value in required.items() if observed.get(name) != value)
    if missing:
        terminate(
            PERMISSION_REQUIRED,
            "locked Mihomo binary lacks required file capabilities: " + ", ".join(missing),
            digest=digest,
            capabilities=capabilities,
        )
    return capabilities


def classify_controller_error(status: int | None, detail: str) -> None:
    """Map an observed controller failure to one terminal typed result."""
    lowered = detail.lower()
    if any(marker in lowered for marker in CONTROLLER_CONFLICT_MARKERS):
        terminate(EXTERNAL_TUN_CONFLICT, f"controller reported an external TUN conflict: {detail}")
    if status in (401, 403) or any(marker in lowered for marker in AUTHORIZATION_MARKERS):
        terminate(PERMISSION_REQUIRED, f"controller denied the TUN write: {detail}")
    terminate(UNSUPPORTED, f"controller rejected the TUN write: {detail}")


def controller_request(
    url: str,
    secret: str,
    method: str,
    body: dict[str, object] | None,
    timeout: float,
) -> dict[str, object]:
    """Issue one authenticated controller request and return its JSON body."""
    payload = None if body is None else json.dumps(body).encode("utf-8")
    request = Request(url, data=payload, method=method)
    request.add_header("Authorization", f"Bearer {secret}")
    if payload is not None:
        request.add_header("Content-Type", "application/json")
    try:
        with urlopen(request, timeout=timeout) as response:
            raw = response.read().decode("utf-8", errors="replace")
    except HTTPError as error:
        raw = error.read().decode("utf-8", errors="replace")
        classify_controller_error(error.code, raw or str(error))
    except (URLError, TimeoutError, OSError, ValueError) as error:
        classify_controller_error(None, str(error))
    if not raw.strip():
        return {}
    try:
        decoded = json.loads(raw)
    except ValueError:
        terminate(UNSUPPORTED, "the controller returned a non-JSON response")
    if not isinstance(decoded, dict):
        terminate(UNSUPPORTED, "the controller returned a non-object response")
    return decoded


def free_loopback_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        listener.bind(("127.0.0.1", 0))
        return int(listener.getsockname()[1])


def wait_for_controller(url: str, secret: str, timeout: float) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            controller_request(url + "/version", secret, "GET", None, 1.0)
            return
        except ResultReached as reached:
            if reached.probe_result.result == EXTERNAL_TUN_CONFLICT:
                raise
        time.sleep(0.05)
    terminate(UNSUPPORTED, "the temporary Mihomo controller did not become ready")


def observed_tun_enable(payload: dict[str, object]) -> object:
    tun = payload.get("tun")
    if not isinstance(tun, dict):
        return None
    return tun.get("enable")


def probe_takeover(
    binary: Path,
    version: str,
    digest: str,
    capabilities: str,
) -> ProbeResult:
    """Start one temporary core, request TUN and require controller readback."""
    try:
        uid = os.getuid()
    except AttributeError:
        terminate(UNSUPPORTED, "the platform has no POSIX uid; this probe is Linux-only")
    if uid == 0:
        print("[WARN] running as root is not a desktop-user TUN proof", file=sys.stderr)
    else:
        try:
            pwd.getpwuid(uid)
        except KeyError:
            terminate(UNSUPPORTED, f"the probe uid {uid} has no passwd entry")

    with tempfile.TemporaryDirectory(prefix="music-frog-linux-tun-") as temporary:
        work = Path(temporary)
        data_dir = work / "data"
        data_dir.mkdir(mode=0o700)
        controller_port = free_loopback_port()
        socks_port = free_loopback_port()
        secret = hashlib.sha256(os.urandom(32)).hexdigest()
        config = work / "config.yaml"
        config.write_text(
            "\n".join((
                f"port: 0",
                f"socks-port: {socks_port}",
                "redir-port: 0",
                "tproxy-port: 0",
                "mixed-port: 0",
                "allow-lan: false",
                "mode: rule",
                "log-level: info",
                "ipv6: false",
                "external-controller: 127.0.0.1:" + str(controller_port),
                f"secret: '{secret}'",
                "tun:",
                "  enable: false",
                "  stack: system",
                "proxies: []",
                "proxy-groups: []",
                "rules:",
                "  - MATCH,DIRECT",
                "",
            )),
            encoding="utf-8",
        )
        log_path = work / "mihomo.log"
        with log_path.open("wb") as log:
            try:
                process = subprocess.Popen(
                    [str(binary), "-d", str(data_dir), "-f", str(config)],
                    stdout=log,
                    stderr=subprocess.STDOUT,
                    cwd=str(work),
                )
            except OSError as error:
                terminate(UNSUPPORTED, f"the locked Mihomo binary could not start: {error}")
        try:
            base_url = f"http://127.0.0.1:{controller_port}"
            try:
                wait_for_controller(base_url, secret, 10.0)
            except ResultReached as reached:
                if reached.probe_result.result == EXTERNAL_TUN_CONFLICT:
                    return reached.probe_result
                raise

            controller_request(
                base_url + "/configs", secret, "PATCH", {"tun": {"enable": True}}, 5.0)
            after = controller_request(base_url + "/configs", secret, "GET", None, 5.0)
            readback = observed_tun_enable(after)
            if readback is not True:
                terminate(
                    UNSUPPORTED,
                    f"controller readback of tun.enable was {readback!r}, not true",
                    digest=digest,
                    capabilities=capabilities,
                    readback=json.dumps(readback, ensure_ascii=False),
                )
            print(
                f"[INFO] TUN enable=true observed on the temporary controller for {version} "
                f"(uid={uid}); this does not prove real desktop traffic"
            )
            return ProbeResult(
                result=PROVEN,
                reason=(
                    "locked binary digest, required capabilities, controller PATCH and "
                    "controller readback of tun.enable=true were observed"
                ),
                digest=digest,
                capabilities=capabilities,
                readback="true",
            )
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=5)


def run_probe(repo_root: Path, asset_lock: Path, binary: Path) -> ProbeResult:
    """Run the real probe, converting only defects into a non-result failure."""
    expected_version, expected_digest = locked_binary(asset_lock)
    if not binary.is_file() or not os.access(binary, os.X_OK):
        terminate(UNSUPPORTED, f"the Mihomo binary is not executable: {binary}")
    actual_digest = sha256_file(binary)
    if actual_digest != expected_digest:
        terminate(
            UNSUPPORTED,
            f"Mihomo digest {actual_digest} does not match locked {expected_digest}",
            digest=actual_digest,
        )
    capabilities = capability_state(binary, actual_digest)
    return probe_takeover(binary, expected_version, expected_digest, capabilities)


def self_test() -> int:
    """Exercise typed transitions, denial paths and malformed-input paths."""
    assert RESULTS == (PROVEN, PERMISSION_REQUIRED, UNSUPPORTED, EXTERNAL_TUN_CONFLICT)
    assert ProbeResult(PROVEN, "ok").as_dict()["result"] == PROVEN
    assert "result_exits" not in ProbeResult(PROVEN, "ok").as_dict()

    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        lock = root / "mihomo-assets.json"
        good_digest = "a" * 64
        lock.write_text(json.dumps({
            "version": "v1.19.34",
            "assets": [{
                "target": TARGET_TRIPLE,
                "binary_sha256": good_digest,
            }],
        }), encoding="utf-8")
        binary = root / "mihomo"
        binary.write_bytes(b"not a real core")
        binary.chmod(0o755)

        assert locked_binary(lock) == ("v1.19.34", good_digest)

        def result_of(action: Callable[[], ProbeResult]) -> ProbeResult:
            try:
                return action()
            except ResultReached as reached:
                return reached.probe_result

        rejected = result_of(lambda: run_probe(root, root / "missing.json", binary))
        assert rejected.result == UNSUPPORTED, rejected
        assert "asset lock" in rejected.reason

        lock.write_text(json.dumps({
            "version": "1.19.34",
            "assets": [{"target": TARGET_TRIPLE, "binary_sha256": good_digest}],
        }), encoding="utf-8")
        rejected = result_of(lambda: run_probe(root, lock, binary))
        assert rejected.result == UNSUPPORTED and "canonical version" in rejected.reason

        lock.write_text(json.dumps({
            "version": "v1.19.34",
            "assets": [
                {"target": TARGET_TRIPLE, "binary_sha256": good_digest},
                {"target": TARGET_TRIPLE, "binary_sha256": good_digest},
            ],
        }), encoding="utf-8")
        rejected = result_of(lambda: run_probe(root, lock, binary))
        assert rejected.result == UNSUPPORTED and "unique" in rejected.reason

        lock.write_text(json.dumps({
            "version": "v1.19.34",
            "assets": [{"target": TARGET_TRIPLE, "binary_sha256": "not-a-digest"}],
        }), encoding="utf-8")
        rejected = result_of(lambda: run_probe(root, lock, binary))
        assert rejected.result == UNSUPPORTED and "digest" in rejected.reason

        lock.write_text(json.dumps({
            "version": "v1.19.34",
            "assets": [{"target": TARGET_TRIPLE, "binary_sha256": good_digest}],
        }), encoding="utf-8")
        rejected = result_of(lambda: run_probe(root, lock, root / "missing-binary"))
        assert rejected.result == UNSUPPORTED and "executable" in rejected.reason

        rejected = result_of(lambda: run_probe(root, lock, binary))
        assert rejected.result == UNSUPPORTED and "digest" in rejected.reason

        binary.write_bytes(b"a" * len(good_digest.encode()))
        binary.chmod(0o755)
        actual = sha256_file(binary)
        assert DIGEST_PATTERN.fullmatch(actual)
        assert capability_set(EXPECTED_CAPABILITIES) == {
            "cap_net_admin": "ep",
            "cap_net_bind_service": "ep",
        }
        assert capability_set("/usr/bin/mihomo = cap_net_admin,cap_net_bind_service+ep") == {
            "cap_net_admin": "ep",
            "cap_net_bind_service": "ep",
        }

        denied = result_of(lambda: classify_controller_error(403, "permission denied"))
        assert denied.result == PERMISSION_REQUIRED, denied
        denied = result_of(lambda: classify_controller_error(401, "unauthorized"))
        assert denied.result == PERMISSION_REQUIRED, denied
        denied = result_of(lambda: classify_controller_error(500, "needs cap_net_admin"))
        assert denied.result == PERMISSION_REQUIRED, denied
        conflict = result_of(lambda: classify_controller_error(500, "external tun detected"))
        assert conflict.result == EXTERNAL_TUN_CONFLICT, conflict
        unsupported = result_of(lambda: classify_controller_error(500, "internal error"))
        assert unsupported.result == UNSUPPORTED, unsupported

        missing_cap = result_of(lambda: capability_state(binary))
        assert missing_cap.result == PERMISSION_REQUIRED, missing_cap

        assert observed_tun_enable({"tun": {"enable": True}}) is True
        assert observed_tun_enable({"tun": {"enable": False}}) is False
        assert observed_tun_enable({"tun": {}}) is None

        shell = Path(__file__).with_suffix(".sh")
        usage = subprocess.run(
            ["bash", str(shell), "--not-an-option"],
            capture_output=True, text=True, check=False, timeout=10)
        assert usage.returncode == 2, usage

        summary = root / "typed-result.json"
        invocation = subprocess.run(
            ["bash", str(shell), "--binary", str(root / "missing-binary"),
             "--summary-file", str(summary)],
            capture_output=True, text=True, check=False, timeout=30)
        assert invocation.returncode == 0, invocation
        recorded = json.loads(summary.read_text(encoding="utf-8"))
        assert recorded["result"] == UNSUPPORTED, recorded
        assert "result_exits" not in recorded

        default_invocation = subprocess.run(
            ["bash", str(shell), "--binary", str(root / "missing-binary")],
            capture_output=True, text=True, check=False, timeout=30)
        assert default_invocation.returncode == 0, default_invocation
        assert json.loads(default_invocation.stdout)["result"] == UNSUPPORTED

    print("linux tun probe self-test: OK")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--repo-root", type=Path, default=Path.cwd())
    parser.add_argument("--asset-lock", type=Path)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--summary-file", type=Path)
    arguments = parser.parse_args()
    if arguments.self_test:
        return self_test()

    repo_root = arguments.repo_root.resolve()
    asset_lock = arguments.asset_lock or repo_root / "packaging" / "mihomo-assets.json"
    binary = arguments.binary or repo_root / "vendor" / "mihomo-linux-amd64"
    try:
        result = run_probe(repo_root, asset_lock, binary.resolve())
    except ResultReached as reached:
        result = reached.probe_result
    except Exception as error:  # never fabricate success from a probe defect
        result = ProbeResult(UNSUPPORTED, f"the probe could not complete: {error}")
        print(f"[FAIL] {result.reason}", file=sys.stderr)

    payload = json.dumps(result.as_dict(), ensure_ascii=False, indent=2) + "\n"
    print(payload, end="")
    if arguments.summary_file:
        if arguments.summary_file.is_dir():
            print(
                f"[FAIL] summary file path is a directory: {arguments.summary_file}",
                file=sys.stderr,
            )
            return 1
        arguments.summary_file.write_text(payload, encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
