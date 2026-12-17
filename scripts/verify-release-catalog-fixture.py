#!/usr/bin/env python3
"""Check local synthetic catalog files, never publish or fetch an artifact.

The fixture directory holds expected.json, release-manifest.json, latest.json
and a dist/ that contains only the declared synthetic files. expected.json
has fixture="music-frog-release-catalog-v1", version, repository (owner/name),
and an artifacts list of name, product, target_triple and pkg_type. Set these
identities independently of the generated catalogs. Each dist file contains
exactly "binary content for <filename>\n", as in the packaging quality fixture.
"""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import stat
import sys

FIXTURE = "music-frog-release-catalog-v1"
BASENAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._+-]*")
REPOSITORY = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*/[A-Za-z0-9][A-Za-z0-9._-]*")
IDENTITY_FIELDS = ("product", "target_triple", "pkg_type")


class FixtureError(ValueError):
    """An input is not a valid synthetic release catalog."""


def check_path(path, kind):
    try:
        metadata = path.lstat()
    except OSError as error:
        raise FixtureError(f"{path.name}: missing or unreadable") from error
    is_kind = stat.S_ISDIR if kind == "directory" else stat.S_ISREG
    if not is_kind(metadata.st_mode):
        raise FixtureError(f"{path.name}: expected a local {kind}, not a symlink")
    return metadata


def unique_keys(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise FixtureError(f"duplicate JSON key {key!r}")
        obj[key] = value
    return obj


def read_object(path):
    if check_path(path, "file").st_size > 1_048_576:
        raise FixtureError(f"{path.name}: exceeds the fixture JSON size limit")
    try:
        obj = json.loads(path.read_bytes(), object_pairs_hook=unique_keys)
    except (OSError, ValueError) as error:
        raise FixtureError(f"{path.name}: {error}") from error
    if not isinstance(obj, dict):
        raise FixtureError(f"{path.name}: expected an object")
    return obj


def by_filename(records, label):
    if not isinstance(records, list):
        raise FixtureError(f"{label}: expected a list")
    indexed = {}
    for item in records:
        name = item.get("name") if isinstance(item, dict) else None
        if not isinstance(name, str) or not BASENAME.fullmatch(name):
            raise FixtureError(f"{label}: expected a plain filename")
        if name in indexed:
            raise FixtureError(f"{label}: duplicate filename {name!r}")
        indexed[name] = item
    return indexed


def require_names(actual, expected, label):
    missing, unexpected = sorted(expected - actual), sorted(actual - expected)
    if missing or unexpected:
        raise FixtureError(f"{label}: missing={missing}; unexpected={unexpected}")


def expected_records(root, spec):
    if spec.get("fixture") != FIXTURE:
        raise FixtureError("expected.json: unrecognized fixture marker")
    version, repository = spec.get("version"), spec.get("repository")
    if not isinstance(version, str) or not BASENAME.fullmatch(version):
        raise FixtureError("expected.json: invalid fixture version")
    if not isinstance(repository, str) or not REPOSITORY.fullmatch(repository):
        raise FixtureError("expected.json: expected a fixture owner/repository")
    expected = by_filename(spec.get("artifacts"), "expected.artifacts")
    if not expected:
        raise FixtureError("expected.artifacts: empty fixture")
    dist = root / "dist"
    check_path(dist, "directory")
    require_names({path.name for path in dist.iterdir()}, set(expected), "dist")
    for name in sorted(expected):
        item = expected[name]
        if any(not isinstance(item.get(key), str) or not item[key].strip()
               for key in IDENTITY_FIELDS):
            raise FixtureError(f"expected.artifacts: invalid identity for {name!r}")
        path = dist / name
        marker = f"binary content for {name}\n".encode()
        size = check_path(path, "file").st_size
        if size != len(marker) or (content := path.read_bytes()) != marker:
            raise FixtureError(f"{name}: not the declared synthetic fixture bytes")
        expected[name] = {
            **{key: item[key] for key in IDENTITY_FIELDS},
            "sha256": sha256(content).hexdigest(),
            "size": size,
            "url": f"https://github.com/{repository}/releases/download/v{version}/{name}",
        }
    return expected


def verify_rows(rows, expected, label, *, size_key, url_key):
    actual = by_filename(rows, label)
    require_names(set(actual), set(expected), label)
    for name, want in sorted(expected.items()):
        for field, value in want.items():
            key = {"size": size_key, "url": url_key}.get(field, field)
            observed = actual[name].get(key)
            if type(observed) is not type(value) or observed != value:
                raise FixtureError(f"{label}: {name!r} {key} differs from expected fixture")


def verify(root: Path) -> int:
    check_path(root, "directory")
    spec = read_object(root / "expected.json")
    expected = expected_records(root, spec)
    manifest = read_object(root / "release-manifest.json")
    latest = read_object(root / "latest.json")
    if latest.get("artifacts") != {}:
        raise FixtureError("latest.artifacts: expected exactly an empty object")
    for label, catalog in (("release-manifest", manifest), ("latest", latest)):
        if catalog.get("version") != spec["version"]:
            raise FixtureError(f"{label}.version: differs from expected fixture")
    verify_rows(manifest.get("artifacts"), expected, "release-manifest.artifacts",
                size_key="size_bytes", url_key="download_url")
    verify_rows(latest.get("packages"), expected, "latest.packages",
                size_key="size", url_key="url")
    return len(expected)


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--fixture-root", required=True, type=Path,
                        help="local directory of synthetic inputs, as described in the script")
    args = parser.parse_args(argv)
    try:
        count = verify(args.fixture_root)
    except (OSError, FixtureError) as error:
        print(f"release catalog fixture: {error}", file=sys.stderr)
        return 1
    print(f"release catalog fixture: OK ({count} packages, legacy artifacts empty)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
