"""Stage NSH's Android Java peer from the exact crate linked into the APK."""

from __future__ import annotations

import argparse
import hashlib
import io
import os
from pathlib import Path
import re
import tarfile
import tomllib
import urllib.request

PACKAGE = "nsh-platform-android"
JAVA = "com/longbridge/nsh"


def pinned_archive(lock: Path, offline: bool) -> tuple[str, bytes]:
    packages = tomllib.loads(lock.read_text(encoding="utf-8"))["package"]
    (pin,) = (pkg for pkg in packages if pkg["name"] == PACKAGE)
    version = pin["version"]
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError("NSH must be a stable release")
    stem = f"{PACKAGE}-{version}"
    crate = f"{stem}.crate"
    cache = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
    cached = next(cache.glob(f"*/{crate}"), None)
    if cached is not None:
        data = cached.read_bytes()
    elif offline:
        raise FileNotFoundError(f"Cargo has not cached {crate}; run cargo fetch --locked first")
    else:
        with urllib.request.urlopen(
            f"https://static.crates.io/crates/{PACKAGE}/{crate}", timeout=60
        ) as response:
            data = response.read()
    if hashlib.sha256(data).hexdigest() != pin["checksum"]:
        raise ValueError(f"{crate} does not match Cargo.lock")
    return stem, data


def stage(lock: Path, output: Path, offline: bool) -> None:
    stem, data = pinned_archive(lock, offline)
    sources: dict[str, bytes] = {}
    prefix = f"{stem}/java/{JAVA}/"
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        for member in archive:
            if not member.isfile() or not member.name.startswith(prefix):
                continue
            name = member.name.removeprefix(prefix)
            if not re.fullmatch(r"[a-zA-Z0-9_]+\.java", name):
                continue
            stream = archive.extractfile(member)
            if stream is None or name in sources:
                raise ValueError(f"Unreadable or duplicate NSH source: {name}")
            sources[name] = stream.read()

    # Android loads the bridge once per process via MihomoApplication. NSH is
    # linked inside it, not in a second libnsh.so with its own Rust registries.
    loader = b'System.loadLibrary("nsh");'
    if sources.get("Native.java", b"").count(loader) != 1 or "NshView.java" not in sources:
        raise ValueError("Upstream NSH Java bootstrap changed; review the host integration")
    sources["Native.java"] = sources["Native.java"].replace(
        loader, b'// MusicFrog: NSH is loaded by MihomoApplication in libinfiltrator_android.so.'
    )
    target = output / JAVA
    target.mkdir(parents=True, exist_ok=True)
    for old in target.glob("*.java"):
        if old.name not in sources:
            old.unlink()
    for name, source in sources.items():
        (target / name).write_bytes(source)
    print(f"Staged {len(sources)} Java sources from Cargo-verified {stem}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lock", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--offline", action="store_true")
    args = parser.parse_args()
    stage(args.lock, args.output, args.offline)
