#!/usr/bin/env python3
"""Inspect local NSH/Slint Debug APKs without adb or a connected device.

This verifies packaged identity, signature, launcher and VPN service ownership,
and the actual ELF payload, not screen rendering or a working VPN session.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from zipfile import BadZipFile, ZipFile


ROOT = Path(__file__).resolve().parents[2]
ANDROID_NS = "{http://schemas.android.com/apk/res/android}"
ABI_MACHINE = {"arm64-v8a": 183, "x86_64": 62}
HOST = "libinfiltrator_android.so"
ENGINE = "libmihomo.so"
JNI = "libjnidispatch.so"
PRODUCTS = {"nsh": "NshActivity", "slint": "SlintActivity"}
MAX_NATIVE_BYTES = 128 * 1024 * 1024


def load_module(name: str, path: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def execute(*argv: str | Path) -> str:
    result = subprocess.run(argv, text=True, capture_output=True, timeout=120, check=False)
    if result.returncode != 0:
        raise RuntimeError(f"{Path(argv[0]).name} failed: {result.stderr.strip() or result.stdout.strip()}")
    return result.stdout


def prefixed(name: str, namespace: str) -> str:
    return namespace + name if name.startswith(".") else name


def manifest_problems(xml: str, flavor: str, identity: dict[str, str], pins: dict[str, str]) -> list[str]:
    manifest = ET.fromstring(xml)
    namespace = identity["android.namespace"]
    package = identity[f"{flavor}.application_id"]
    app = manifest.find("application")
    sdk = manifest.find("uses-sdk")
    if app is None or sdk is None:
        return ["Missing application or uses-sdk"]
    problems = []
    if manifest.get("package") != package:
        problems.append("Unexpected application ID")
    if app.get(ANDROID_NS + "debuggable") != "true":
        problems.append("Expected a Debug APK")
    if app.get(ANDROID_NS + "extractNativeLibs") != "true":
        problems.append("Mihomo requires APK native libraries extracted to nativeLibraryDir")
    for label, key in (("minSdkVersion", "android.min.sdk"), ("targetSdkVersion", "android.target.sdk")):
        if sdk.get(ANDROID_NS + label) != pins[key]:
            problems.append(f"{label} differs from the repository pin")

    launcher = []
    for node in list(app.findall("activity")) + list(app.findall("activity-alias")):
        for intent in node.findall("intent-filter"):
            actions = {action.get(ANDROID_NS + "name") for action in intent.findall("action")}
            categories = {cat.get(ANDROID_NS + "name") for cat in intent.findall("category")}
            if {"android.intent.action.MAIN"} <= actions and {"android.intent.category.LAUNCHER"} <= categories:
                launcher.append(node)
    expected_launcher = prefixed(identity[f"{flavor}.launcher_activity"], namespace)
    if len(launcher) != 1 or prefixed(launcher[0].get(ANDROID_NS + "name", ""), namespace) != expected_launcher:
        problems.append(f"APK must expose only {expected_launcher} as the launcher")
    elif launcher[0].get(ANDROID_NS + "exported") != "true":
        problems.append("Launcher must be exported")

    for service, exported, permission in (
        ("MihomoControlService", "false", None),
        ("MihomoVpnService", "true", "android.permission.BIND_VPN_SERVICE"),
    ):
        nodes = [
            n for n in app.findall("service")
            if prefixed(n.get(ANDROID_NS + "name", ""), namespace) == f"{namespace}.{service}"
        ]
        if len(nodes) != 1:
            problems.append(f"Expected one {service}, got {len(nodes)}")
            continue
        node = nodes[0]
        if node.get(ANDROID_NS + "process") not in {":vpn", f"{package}:vpn"}:
            problems.append(f"{service} must live in the application-private :vpn process")
        if node.get(ANDROID_NS + "exported") != exported or node.get(ANDROID_NS + "permission") != permission:
            problems.append(f"{service} exported/permission boundary differs")
    return problems


def elf_facts(data: bytes, abi: str) -> dict[str, object]:
    if len(data) < 64 or data[:7] != b"\x7fELF\x02\x01\x01":
        raise ValueError("expected a little-endian ELF64")
    kind, machine = struct.unpack_from("<HH", data, 16)
    if kind != 3 or machine != ABI_MACHINE[abi]:
        raise ValueError(f"expected {abi} ELF ET_DYN, found type={kind}, machine={machine}")
    phoff = struct.unpack_from("<Q", data, 32)[0]
    size, count = struct.unpack_from("<HH", data, 54)
    if phoff < 64 or size != 56 or count == 0 or phoff + size * count > len(data):
        raise ValueError("invalid ELF program-header table")
    alignments = []
    interpreter = None
    congruent_16k = True
    for i in range(count):
        ptype, _, offset, addr, _, filesz, _, align = struct.unpack_from("<IIQQQQQQ", data, phoff + size * i)
        if offset + filesz > len(data):
            raise ValueError("ELF segment extends past the payload")
        if ptype == 1:
            alignments.append(align)
            congruent_16k &= offset % 16384 == addr % 16384
        elif ptype == 3:
            interpreter = data[offset:offset + filesz].rstrip(b"\0").decode("ascii")
    if not alignments:
        raise ValueError("ELF has no load segments")
    return {
        "machine": machine,
        "interpreter": interpreter,
        "load_alignment_min": min(alignments),
        "load_layout_16k": min(alignments) >= 16384 and congruent_16k,
    }


def archive_native(archive: ZipFile, abis: set[str]) -> dict[str, dict[str, str]]:
    members: dict[str, dict[str, str]] = {}
    for entry in archive.infolist():
        if not entry.filename.startswith("lib/") or entry.is_dir():
            continue
        m = re.fullmatch(r"lib/([\w-]+)/(lib[\w.-]+\.so)", entry.filename)
        if m is None or entry.file_size > MAX_NATIVE_BYTES:
            raise ValueError(f"Invalid native ZIP member {entry.filename}")
        abi, name = m.groups()
        if name in members.setdefault(abi, {}):
            raise ValueError(f"Duplicate native ZIP member {entry.filename}")
        members[abi][name] = entry.filename
    if set(members) != abis:
        raise ValueError(f"Expected APK ABIs {sorted(abis)}, got {sorted(members)}")
    for abi, libraries in members.items():
        if set(libraries) != {HOST, ENGINE, JNI}:
            raise ValueError(f"{abi} has a different native library set: {sorted(libraries)}")
    return members


def dex_problems(archive: ZipFile, flavor: str, namespace: str) -> list[str]:
    classes = {
        name: f"L{namespace.replace('.', '/')}/{name};".encode()
        for name in PRODUCTS.values()
    }
    classes["NshView"] = b"Lcom/longbridge/nsh/NshView;"
    seen = set()
    for entry in archive.infolist():
        if not re.fullmatch(r"classes(?:[1-9][0-9]*)?\.dex", entry.filename):
            continue
        if entry.file_size > MAX_NATIVE_BYTES:
            raise ValueError(f"Excessive DEX size: {entry.filename}")
        dex = archive.read(entry)
        if dex[:4] != b"dex\n":
            raise ValueError(f"Invalid DEX header: {entry.filename}")
        for label, descriptor in classes.items():
            if descriptor + b"\0" in dex:
                seen.add(label)
    wanted = {"NshActivity", "NshView"} if flavor == "nsh" else {"SlintActivity"}
    return [] if seen == wanted else [f"Unexpected renderer DEX descriptors: {sorted(seen)}"]


def inspect(
    apk: Path, flavor: str, abis: set[str], sdk: Path, pins: dict[str, str],
    identity_api, native_api, mihomo: dict[str, str], require_16k: bool,
) -> dict[str, object]:
    identity = identity_api.read_properties()
    tools = sdk / "build-tools" / pins["android.build.tools"]
    ndk = sdk / "ndk" / pins["android.ndk.version"] / "toolchains/llvm/prebuilt"
    nm_paths = list(ndk.glob("*/bin/llvm-nm")) + list(ndk.glob("*/bin/llvm-nm.exe"))
    if len(nm_paths) != 1:
        raise ValueError("Expected exactly one host NDK llvm-nm executable")
    analyzer = sdk / "cmdline-tools/latest/bin/apkanalyzer"
    problems = identity_api.apk_problems(flavor, apk, tools / "aapt", identity)
    xml = execute(analyzer, "manifest", "print", apk)
    problems += manifest_problems(xml, flavor, identity, pins)
    execute(tools / "apksigner", "verify", "--verbose", apk)

    facts = {}
    with ZipFile(apk) as archive, tempfile.TemporaryDirectory(prefix="musicfrog-apk-verify-") as temporary:
        problems += dex_problems(archive, flavor, identity["android.namespace"])
        for abi, paths in archive_native(archive, abis).items():
            tmp = Path(temporary) / abi
            tmp.mkdir()
            facts[abi] = {}
            for name, path in paths.items():
                data = archive.read(path)
                result = elf_facts(data, abi)
                result["sha256"] = hashlib.sha256(data).hexdigest()
                if require_16k and not result["load_layout_16k"]:
                    problems.append(f"{abi}/{name}: PT_LOAD layout does not support 16 KiB pages")
                if name == ENGINE:
                    if result["sha256"] != mihomo[abi] or result["interpreter"] != "/system/bin/linker64":
                        problems.append(f"{abi}/{name}: not the locked Android engine executable")
                elif result["interpreter"] is not None:
                    problems.append(f"{abi}/{name}: expected a shared library, not an executable")
                if name == HOST:
                    host = tmp / HOST
                    host.write_bytes(data)
                    problems += native_api.linked_host_problems(flavor, host, nm_paths[0])
                facts[abi][name] = result
    if problems:
        raise ValueError(f"{apk.name}: " + "; ".join(problems))
    with apk.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    return {"apk": apk.name, "flavor": flavor, "sha256": digest, "native": facts}


def read_pins() -> dict[str, str]:
    return dict(
        line.split("=", 1) for line in (ROOT / "android/toolchain.properties").read_text().splitlines()
        if line and not line.startswith("#") and "=" in line
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sdk", type=Path, default=os.getenv("ANDROID_HOME") or os.getenv("ANDROID_SDK_ROOT"))
    parser.add_argument("--flavor", action="append", choices=PRODUCTS, help="Verify one flavor instead of both")
    parser.add_argument("--apks", type=Path, default=ROOT / "android/app/build/outputs/apk")
    parser.add_argument("--apk", type=Path, help="Inspect one APK instead of the flavor's full split matrix")
    parser.add_argument("--abi", choices=ABI_MACHINE, help="Expected ABI of the single --apk")
    parser.add_argument("--require-16k", action="store_true", help="also require 16 KiB load alignment for every packaged ELF")
    args = parser.parse_args(argv)
    if args.sdk is None:
        parser.error("Set --sdk or ANDROID_HOME to the pinned SDK")
    if args.apk is not None and (args.abi is None or len(args.flavor or ()) != 1):
        parser.error("--apk requires an explicit --abi and exactly one --flavor")
    if args.apk is None and args.abi is not None:
        parser.error("--abi requires --apk; the default mode verifies the full split matrix")
    try:
        pins = read_pins()
        identity_api = load_module("mobile_identity", "scripts/quality/android-product-identity-guard.py")
        native_api = load_module("mobile_native", "scripts/quality/android-so-combination-guard.py")
        locked = json.loads((ROOT / "packaging/mihomo-assets.json").read_text())["assets"]
        target = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}
        mihomo = {abi: next(a["binary_sha256"] for a in locked if a["target"] == t) for abi, t in target.items()}
        if args.apk is not None:
            result = inspect(
                args.apk, args.flavor[0], {args.abi}, args.sdk, pins, identity_api,
                native_api, mihomo, args.require_16k,
            )
            print(json.dumps({"evidence_class": "package-only", "packages": [result]}, indent=2))
            return 0

        selected = tuple(dict.fromkeys(args.flavor or PRODUCTS))
        results = []
        for flavor in selected:
            for abi in (*ABI_MACHINE, "universal"):
                apk = args.apks / flavor / "debug" / f"app-{flavor}-{abi}-debug.apk"
                expected = set(ABI_MACHINE) if abi == "universal" else {abi}
                results.append(inspect(apk, flavor, expected, args.sdk, pins, identity_api, native_api, mihomo, args.require_16k))
        for flavor in selected:
            pair = [r for r in results if r["flavor"] == flavor]
            universal = pair[-1]["native"]
            for split in pair[:-1]:
                for abi, libraries in split["native"].items():
                    if libraries != universal[abi]:
                        raise ValueError(f"{flavor}: {abi} split and universal native payloads differ")
        print(json.dumps({"evidence_class": "package-only", "packages": results}, indent=2))
    except (BadZipFile, ET.ParseError, OSError, RuntimeError, ValueError, subprocess.SubprocessError) as error:
        print(f"APK verification failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
