"""Verify a single ephemeral dev-capture candidate, not a released corpus.

Run in the workflow checkout after all three disconnected synthetic batches:
CARGO_NET_OFFLINE=true python3 -B scripts/quality/verify_formal_capture.py "$batch"
The workflow starts with an empty captures directory and one HEAD anchor. Only
the full run explicitly selected for each surface is eligible; the two layout
trials and filtered preflight are never publications. Exit 0 means identity
passed, 1 means identity needs review, 2 means evidence could not be verified.
Only changed digest suggestions for existing pairs are emitted (one-based
record numbers excluding the header and blank lines). No evidence is rewritten.
"""
import contextlib
import csv
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import time
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[2]
CAPTURES = ROOT / ".evidence/captures"


def require(condition):
    if not condition:
        raise ValueError


def guard(name):
    return SimpleNamespace(**runpy.run_path(str(ROOT / "scripts/quality" / name)))


def regular(path):
    require(path.resolve() == path and path.is_file())
    return path


def table(path):
    with regular(path).open(encoding="utf-8", newline="") as stream:
        reader = csv.DictReader(stream, delimiter="\t", strict=True)
        header, rows = tuple(reader.fieldnames or ()), list(reader)
    require(rows and len(set(header)) == len(header))
    require(all(None not in row and None not in row.values() for row in rows))
    return header, rows


def verify_surface(surface, batch, integrity, receipts, head, stamp, start, end):
    name = surface.name
    matrix = regular(ROOT / surface.matrix)
    require(matrix.read_bytes() == regular(batch / "candidate" / surface.matrix).read_bytes())
    _, cases = table(matrix)
    expected = [case["name"] for case in cases]
    require(len(set(expected)) == len(expected))
    require(all(re.fullmatch("[a-z0-9-]+", key) for key in expected))

    def fresh(path):
        require(start < regular(path).stat().st_mtime_ns < end)
        return path

    runs = CAPTURES / name
    selected = fresh(batch / name / "formal-run").read_text().strip()
    run = ROOT / selected
    require(run.resolve() == run and run.parent == runs)
    require(re.fullmatch(r"[0-9]{8}T[0-9]{6}Z_" + head + r"_(clean|dirty)_[0-9]+", run.name))
    # Require exactly one unfiltered run against the actual candidate matrix.
    eligible = []
    for path in runs.iterdir():
        raw = fresh(path / "capture-metadata.txt").read_text().splitlines()
        meta = dict(line.split("=", 1) for line in raw)
        require(len(raw) == len(meta))
        if meta["matrix"] == str(matrix) and not (path / "scenarios-selected.tsv").exists():
            eligible.append((path, meta))
    ((actual, meta),) = eligible
    require(actual == run and meta["run_id"] == run.name and meta["git_head"] == head)
    require(meta["source_fingerprint"] == stamp and meta["scenario_count"] == str(len(cases)))
    require(meta["command"] == f"bash scripts/capture-{name}-matrix.sh")
    require(re.fullmatch(r"\.evidence/builds/[0-9a-f]{64}/build\.json", meta["build_manifest"]))
    build = regular(ROOT / meta["build_manifest"])
    require(build.read_bytes() == fresh(run / "product-build.json").read_bytes())
    require(meta["binary"] == str(build.parent.relative_to(ROOT) / "binary"))
    archived, product = receipts.run_identity(ROOT, run, name)
    require(archived == meta and build.parent.name == product["build_id"])
    require(product["binary"] == meta["binary"])

    out = ROOT / surface.out_dir
    index = fresh(out / "manifest.tsv")
    require(index.read_bytes() == fresh(run / "capture-manifest.tsv").read_bytes())
    fields, rows = table(index)
    require(fields == integrity.MANIFEST_FIELDS + (("locale",) if name == "slint" else ()))
    require([row["scenario"] for row in rows] == expected)
    files = {out / (key + ".png") for key in expected}
    require(not any(p.is_symlink() for p in out.rglob("*")))
    require({p for p in out.rglob("*") if p.suffix.lower() == ".png"} == files)
    for case, row in zip(cases, rows, strict=True):
        key = case["name"]
        require(row["status"] == "ok" and row["skin"] == case["skin"])
        require(row["page"] == case.get("shape", case["page"]))
        require(row["requested_window"] == case["window_size"] == row["width"] + "x" + row["height"])
        require(row.get("locale") == case.get("locale"))
        require(int(row["app_pid"]) > 0 and row["window_id"] and int(row["bytes"]) > 0)
        fresh(out / (key + ".png"))
        require(integrity.sha256(fresh(run / key / "image.png")) == row["sha256"])
    # Reuse the product guard for published SHA, byte count and actual IHDR.
    require(not integrity.corpus_findings(surface, ROOT, {}))
    return {str(surface.out_dir / (r["scenario"] + ".png")): r["sha256"] for r in rows}


def suggestions(identity, hashes):
    regular(ROOT / identity.ALIAS_MANIFEST)
    rows = identity.read_alias_manifest(ROOT)
    declared = {row["file"] for row in rows}
    require(len(declared) == len(rows))
    result = []
    for number, row in enumerate(rows, 1):
        alias, canonical = row["file"], row["canonical"]
        base = identity.SCREENSHOT_ROOTS[row["surface"]]
        require(alias in hashes and canonical in hashes and canonical not in declared)
        require(Path(alias).parent == Path(canonical).parent == base)
        require(row["reason"].strip() and identity.SHA_RE.fullmatch(row["sha256"]))
        digest = hashes[alias]
        require(identity.SHA_RE.fullmatch(digest))
        if digest == hashes[canonical] and digest != row["sha256"]:
            result.append(f"alias_record={number} sha256={digest}")
    problems, count = identity.violations(ROOT)
    require(count == len(hashes) and count > 0)
    return int(bool(problems or result)), result


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, check=True, capture_output=True,
                          text=True).stdout.strip()


def verify(batch):
    integrity = guard("capture-corpus-integrity-guard.py")
    identity = guard("screenshot-identity-guard.py")
    import visual_receipts as receipts

    require(os.environ.get("CARGO_NET_OFFLINE") == "true")
    git("diff", "--quiet", "HEAD", "--", str(identity.ALIAS_MANIFEST))
    begin = regular(CAPTURES / "formal.begin")
    require(begin.read_text() == git("rev-parse", "HEAD") + "\n")
    head = git("rev-parse", "--short=12", "HEAD")
    start, end = begin.stat().st_mtime_ns, time.time_ns()
    stamp = receipts.source_fingerprint(ROOT)
    hashes = {}
    require(tuple(s.name for s in integrity.SURFACES) == ("slint", "iced", "bevy"))
    for surface in integrity.SURFACES:
        hashes.update(verify_surface(surface, batch, integrity, receipts, head, stamp, start, end))
        start = (ROOT / surface.out_dir / "manifest.tsv").stat().st_mtime_ns
    slint_run = ROOT / regular(batch / "slint/formal-run").read_text().strip()
    require(guard("receipt-freshness-guard.py").latest_run(ROOT) == slint_run)
    require(guard("slint-dock-material-guard.py").find_latest_published_run(slint_run) == slint_run)
    return suggestions(identity, hashes)


def main():
    try:
        with open(os.devnull, "w") as sink, contextlib.redirect_stdout(sink), contextlib.redirect_stderr(sink):
            code, rows = verify(Path(sys.argv[1]).resolve())
    except Exception:
        return 2
    for row in rows:
        print(row)
    return code


if __name__ == "__main__":
    sys.exit(main())
