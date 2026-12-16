#!/usr/bin/env python3
"""Local NSH preview only: inspect the registry or stage a transient host build.

No installation, product launch, publication, or evidence promotion. We do not
accept arbitrary binary paths: only Cargo's selected host artifact is eligible.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib

from product_identity import product_ids, read_properties

ROOT = Path(__file__).resolve().parents[1]
NAME = "infiltrator-nsh"
MANIFEST = Path("crates") / NAME / "Cargo.toml"
FEATURE = "desktop-backend"


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def inspect_tree(root: Path) -> str:
    registry = read_properties(root / "product-identity.properties")
    for surface in ("desktop", "android"):
        products = product_ids(registry, surface)
        require(set(products) == {"nsh", "slint"}, f"unexpected {surface} product set")
    require(registry["desktop.nsh.binary_name"] == NAME, "mismatched NSH product binary")
    names = [s.strip() for s in registry["rust.non_product_binaries"].split(",")]
    require(NAME not in names, "NSH cannot also be a non-product binary")
    release = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
    require(f"--bin {NAME}" in release and ":app:assembleNshRelease" in release,
            "release must build NSH desktop and Android separately")
    neutral = (root / ".github/workflows/release-neutral-crates.yml").read_text(encoding="utf-8")
    require(NAME not in neutral, "desktop product cannot ship in the neutral crate set")
    manifest = root / MANIFEST
    crate = tomllib.loads(manifest.read_text(encoding="utf-8"))
    package = crate["package"]
    require(package["name"] == NAME and package["publish"] is False
            and package["version"] == {"workspace": True}, "unexpected package identity")
    require(FEATURE in crate["features"]["default"], "desktop backend not enabled")
    bins = [b for b in crate.get("bin", []) if b["name"] == NAME]
    require(len(bins) == 1 and bins[0]["path"] == "src/main.rs"
            and (manifest.parent / "src/main.rs").is_file(), "expected one NSH executable")
    return registry["version.name"]


def select_binary(messages: list[dict], package_id: str, source: Path, expected: Path) -> Path:
    require(bool(messages) and messages[-1].get("reason") == "build-finished"
            and messages[-1].get("success") is True, "no successful Cargo build")
    matches = [m for m in messages if m.get("reason") == "compiler-artifact"
               and m.get("package_id") == package_id and m["target"]["name"] == NAME
               and m["target"]["kind"] == ["bin"] and FEATURE in m["features"]
               and Path(m["target"]["src_path"]).resolve() == source.resolve()]
    require(len(matches) == 1, "expected one matching NSH desktop artifact")
    path = Path(matches[0]["executable"])
    require(path == expected and not path.is_symlink() and path.is_file()
            and path.stat().st_size > 0 and os.access(path, os.X_OK),
            "unexpected, linked, empty or non-executable artifact")
    return path


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def stage(binary: Path, preview: Path) -> str:
    destination = preview / "bin" / binary.name
    destination.parent.mkdir(parents=True, exist_ok=False)
    original = digest(binary)
    shutil.copy(binary, destination)
    require(os.access(destination, os.X_OK) and digest(destination) == original, "preview digest mismatch")
    return original


def local_build(root: Path, workspace: Path, version: str, reuse: bool = False) -> dict:
    target = workspace.resolve() / "target"
    if reuse:
        target = Path(os.environ["CARGO_TARGET_DIR"])
        require(target.is_absolute() and target.is_dir() and not target.is_symlink(),
                "expected an existing absolute Cargo target directory")
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_NET_OFFLINE="true")

    def output(*args: str) -> str:
        return subprocess.check_output(args, cwd=root, env=env, text=True).strip()

    commit = output("git", "rev-parse", "HEAD")
    dirty = bool(output("git", "status", "--porcelain"))
    host = next((line[6:] for line in output("rustc", "-vV").splitlines()
                 if line.startswith("host: ")), "")
    require(bool(host) and any(s in host for s in ("-linux-", "-windows-", "-apple-darwin"))
            and Path(host).name == host, "unsupported desktop host")
    metadata = json.loads(output("cargo", "metadata", "--offline", "--locked",
                                 "--no-deps", "--format-version", "1"))
    packages = [p for p in metadata["packages"] if p["name"] == NAME and p["version"] == version
                and Path(p["manifest_path"]).resolve() == (root / MANIFEST).resolve()]
    require(len(packages) == 1, "workspace package identity mismatch")
    target_flags = [] if reuse else ["--target", host]
    lines = output("cargo", "build", "--offline", "--locked", *target_flags,
                   "-p", NAME, "--bin", NAME, "--message-format=json")
    name = NAME + (".exe" if "-windows-" in host else "")
    binary = select_binary([json.loads(line) for line in lines.splitlines()], packages[0]["id"],
                           (root / MANIFEST).parent / "src/main.rs", (target if reuse else target / host) / "debug" / name)
    require(binary.resolve().is_relative_to(target.resolve()) and not target.is_symlink(),
            "artifact outside Cargo target")
    checksum = stage(binary, workspace / "preview")
    return dict(host=host, reused_target=reuse, commit=commit, dirty=dirty, sha256=checksum, preview="copied-and-verified")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", action="store_true", help="compile offline in a fresh temporary directory")
    parser.add_argument("--reuse-target", action="store_true",
                        help="with --build, reuse CARGO_TARGET_DIR for the default host build")
    args = parser.parse_args()
    if args.reuse_target and not args.build:
        parser.error("--reuse-target requires --build")
    try:
        version = inspect_tree(ROOT)
        summary = dict(version=version, product=NAME, scope="non-release", preview="not-built")
        if args.build:
            with tempfile.TemporaryDirectory(prefix="nsh-preview-") as temp:
                summary.update(local_build(ROOT, Path(temp), version, args.reuse_target))
        print(json.dumps(summary, sort_keys=True))
    except (OSError, subprocess.CalledProcessError, ValueError, KeyError, TypeError) as error:
        print(f"NSH preflight incomplete: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
