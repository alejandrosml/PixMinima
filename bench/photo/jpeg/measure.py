#!/usr/bin/env python3
"""Alternating, serial comparison of two JPEG probes. Outputs are never overwritten."""
import argparse
import csv
from datetime import datetime, timezone
import hashlib
import os
from pathlib import Path
import subprocess
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from verify import jpeg_info


def identity(path):
    dct = subprocess.check_output(["jpegtran", "-copy", "none", "-progressive", "-optimize", str(path)])
    samples = subprocess.check_output([
        "ffmpeg", "-v", "error", "-filter_threads", "1", "-threads", "1", "-noautorotate",
        "-i", str(path), "-map", "0:v:0", "-threads", "1", "-pix_fmt", "rgba64be",
        "-f", "hash", "-hash", "sha256", "-",
    ]).strip().decode().removeprefix("SHA256=")
    return (hashlib.sha256(dct).hexdigest(), samples, jpeg_info(path.read_bytes()))


def probe(exe, image, dest):
    with subprocess.Popen([exe, image, dest], stdout=subprocess.PIPE) as p:
        _, status, usage = os.wait4(p.pid, 0)
        p.returncode = os.waitstatus_to_exitcode(status)
        if p.returncode:
            raise RuntimeError(f"probe returned {p.returncode}")
        geometry = p.stdout.read().decode().strip().split()
    rss = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
    return [*geometry, f"{usage.ru_utime + usage.ru_stime:.6f}", rss]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("old", type=Path)
    parser.add_argument("new", type=Path)
    parser.add_argument("inputs", type=Path)
    parser.add_argument("dest", type=Path)
    parser.add_argument("--rounds", default=2, type=int)
    args = parser.parse_args()
    inputs = sorted(args.inputs.glob("*.jpg"), key=lambda p: (-p.stat().st_size, p.name))
    if not inputs or args.rounds < 1:
        parser.error("Provide at least one .jpg image and a positive round count")
    args.dest.mkdir(parents=True, exist_ok=False)
    emit = csv.writer(sys.stdout, lineterminator="\n")
    emit.writerow(["utc", "photo", "round", "engine", "width", "height", "initial", "final",
                   "module_s", "cpu_s", "max_rss_bytes", "sha_source", "sha_output",
                   "canonical_jpeg", "rgba64be", "markers_equal"])
    for img in inputs:
        original = hashlib.sha256(img.read_bytes()).hexdigest()
        signature = identity(img)
        history = {}
        for step in range(1, args.rounds + 1):
            order = [("0.1.5", args.old), ("candidate", args.new)]
            if step % 2 == 0:
                order.reverse()
            for name, exe in order:
                when = datetime.now(timezone.utc).isoformat(timespec="milliseconds")
                output = args.dest / f"{img.stem}-{step}-{name}.jpg"
                metrics = probe(exe.resolve(), img, output)
                result = hashlib.sha256(output.read_bytes()).hexdigest()
                if signature != identity(output) or original != hashlib.sha256(img.read_bytes()).hexdigest():
                    raise RuntimeError(f"{img.name}: identity failed")
                observation = (output.stat().st_size, result)
                if observation[0] >= img.stat().st_size and result != original:
                    raise RuntimeError(f"{img.name}: changed without a size gain")
                if history.setdefault(name, observation) != observation:
                    raise RuntimeError(f"{img.name}: output changed between runs")
                emit.writerow([when, img.name, step, name, *metrics, original, result,
                               signature[0], signature[1], True])
                sys.stdout.flush()
            if history["candidate"][0] > history["0.1.5"][0]:
                raise RuntimeError(f"{img.name}: size regression")


if __name__ == "__main__":
    main()
