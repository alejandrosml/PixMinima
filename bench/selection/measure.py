"""Measure a Maximum batch on a Mac. Source and output directories must be distinct."""
import argparse
import csv
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import resource
import subprocess
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from run import compare
from verify import require_identity, signature


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def emit(path, row):
    with path.open("a", encoding="utf-8", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=row, lineterminator="\n")
        if not f.tell():
            writer.writeheader()
        writer.writerow(row)


def measure(exe, directory, root, series):
    lot = directory.name
    target = root / series / lot
    target.mkdir(exist_ok=False, parents=True)
    inputs = sorted(p for p in directory.iterdir() if p.is_file() and not p.name.startswith("."))
    if not inputs:
        raise ValueError(f"No inputs for {lot}")
    sha_exe = digest(exe)
    print(f"Checking {len(inputs)} inputs in {lot}", flush=True)
    expected = {p: (digest(p), signature(p), require_identity(p)) for p in inputs}
    common = dict(serie=series, profil="cpu", effort="maximum", lot=lot, cas="LOT")
    command = [exe, "--json", "--compute", "cpu", "--output-dir", target, "--maximum", *inputs]
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    date = datetime.now(timezone.utc).isoformat(timespec="seconds")
    start = time.monotonic_ns()
    run = subprocess.run(command, capture_output=True, text=True, timeout=3600)
    elapsed = (time.monotonic_ns() - start) / 1e9
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    if run.returncode:
        raise RuntimeError(run.stderr + run.stdout)
    reports = [json.loads(line) for line in run.stdout.splitlines()]
    if len(reports) != len(inputs) or any(row["lossy_used"] for row in reports):
        raise RuntimeError("Missing or lossy result")
    if set(p.name for p in target.iterdir()) != set(p.name for p in inputs):
        raise RuntimeError("Output list differs from inputs")
    rows = []
    for path, (sha, original, sensitive) in expected.items():
        out = target / path.name
        status, details, ok = compare(path, out, original, sensitive)
        initial, final = path.stat().st_size, out.stat().st_size
        if not ok or digest(path) != sha or final > initial:
            raise RuntimeError(f"Failed verification on {path}: {status} {details}")
        rows.append(dict(**common, fichier=path.name, initial=initial, final=final,
                         controle=status, sha_initial=sha, sha_final=digest(out)))
    total = sum(row["final"] for row in rows)
    if total != sum(row["after"] for row in reports):
        raise RuntimeError("JSON and on-disk sizes differ")
    for row in rows:
        emit(root / "fichiers.csv", row)
    emit(root / "usage.csv", dict(**common, utilisateur=round(after.ru_utime-before.ru_utime, 6),
                                   systeme=round(after.ru_stime-before.ru_stime, 6)))
    emit(root / "temps.csv", dict(**common, debut_utc=date, secondes=round(elapsed, 6),
                                   octets=total, sha_exe=sha_exe))
    print(date, series, lot, f"{elapsed:.3f}s", total, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("series")
    parser.add_argument("groups", type=Path, nargs="+")
    args = parser.parse_args()
    if Path(args.series).name != args.series or args.series in ("", ".", ".."):
        parser.error("Use a single directory name for the series")
    for directory in args.groups:
        measure(args.executable.resolve(), directory.resolve(), args.output.resolve(), args.series)
