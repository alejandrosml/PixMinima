"""Reproduce the Maximum single-file comparison on checksum-pinned RGB8 stills.

Requires Python 3.11+, Pillow, ffmpeg and macOS for wait4 RSS in bytes.
All inputs are local. Only temporary output copies and the CSV are written.
"""

import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from datetime import datetime, timezone

from PIL import Image

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from verify import chunks


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def read(path):
    with path.open(encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f))


def checkpoint(path, records):
    """Commit only complete, verified measurements, including both halves of a pair."""
    with tempfile.NamedTemporaryFile(
        "w", dir=path.parent, encoding="utf-8", newline="", delete=False,
    ) as f:
        w = csv.DictWriter(f, fieldnames=records[0], lineterminator="\n")
        w.writeheader()
        w.writerows(records)
    os.replace(f.name, path)


def now():
    return datetime.now(timezone.utc).isoformat(timespec="milliseconds")


def verify_png(path, row):
    """Verify the complete non-image envelope, zlib boundaries and RGB samples."""
    width, height = int(row["width"]), int(row["height"])
    require(0 < width * height <= 50_000_000, "unexpected size")
    require(0 < path.stat().st_size <= 256 << 20, "unexpected input length")
    parts = list(chunks(path.read_bytes()))
    ancillary = [(t, b) for t, b in parts if t != b"IDAT"]
    require([t for t, b in ancillary] == [b"IHDR", b"cICP", b"IEND"], "metadata layout")
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    require(parts[0] == (b"IHDR", ihdr) and parts[-1] == (b"IEND", b""), "header")
    require(parts[1][0] == b"cICP" and len(parts[1][1]) == 4, "color profile")
    stride = 3 * width + 1
    stream = zlib.decompressobj()
    raw = stream.decompress(b"".join(b for t, b in parts if t == b"IDAT"), stride * height + 1)
    require(len(raw) == stride * height and stream.eof, "truncated or oversized zlib stream")
    require(not stream.unconsumed_tail and not stream.unused_data, "zlib tail")
    require(max(raw[::stride]) <= 4, "invalid row filter")
    filtered = hashlib.sha256(raw).hexdigest()
    del parts, raw
    with Image.open(path) as image:
        require(image.format == "PNG" and image.mode == "RGB", "pixel format")
        require(image.size == (width, height) and image.n_frames == 1, "frame layout")
        pixels = hashlib.sha256(image.tobytes()).hexdigest()
    decoded = subprocess.run(
        ["ffmpeg", "-nostdin", "-v", "error", "-threads", "1", "-i", path, "-frames:v",
         "1", "-pix_fmt", "rgb24", "-threads", "1", "-f", "rawvideo", "-"],
        capture_output=True, timeout=300, check=True,
    )
    require(not decoded.stderr and len(decoded.stdout) == width * height * 3, "ffmpeg output")
    require(hashlib.sha256(decoded.stdout).hexdigest() == pixels, "independent decoder disagreement")
    return ancillary, pixels, filtered


def measure(binary, args, targets=(), probe=None):
    """Collect wall time and the CPU and maximum resident size of one process."""
    with tempfile.TemporaryFile() as stdout, tempfile.TemporaryFile() as stderr:
        actions = [
            (os.POSIX_SPAWN_DUP2, stdout.fileno(), 1),
            (os.POSIX_SPAWN_DUP2, stderr.fileno(), 2),
        ]
        load = round(os.getloadavg()[0], 3)
        utc = now()
        argv = [str(binary)] + [str(arg) for arg in args]
        start = time.monotonic_ns()
        pid = os.posix_spawn(argv[0], argv, os.environ, file_actions=actions)
        first = {}
        counters = {}
        try:
            # Leave the child waitable until both macOS counters and wait4 have
            # been read. The separate counter reader runs outside the timing.
            flags = os.WEXITED | os.WNOWAIT
            while targets:
                visible = next((p for p in targets if p.is_file()), None)
                if visible:
                    first = dict(first_ns=time.monotonic_ns() - start, first_file=visible.name)
                    break
                event = os.waitid(os.P_PID, pid, flags | os.WNOHANG)
                if event is not None and event.si_pid == pid:
                    break
                time.sleep(0.05)
            event = os.waitid(os.P_PID, pid, flags)
            wall = time.monotonic_ns() - start
            require(event.si_pid == pid, "wrong task")
            if probe is not None:
                values = subprocess.check_output([probe, str(pid)], text=True, timeout=30)
                columns = ("energy_nj", "penergy_nj", "cycles", "instructions", "footprint_bytes")
                counters = dict(zip(columns, map(int, values.split()), strict=True))
                require(all(x >= 0 for x in counters.values()), "invalid task counters")
        except BaseException:
            try:
                os.kill(pid, 9)
            except ProcessLookupError:
                pass
            raise
        finally:
            waited, status, usage = os.wait4(pid, 0)
        require(pid == waited, "unexpected process")
        stdout.seek(0)
        stderr.seek(0)
        return (
            os.waitstatus_to_exitcode(status), stdout.read(), stderr.read(),
            dict(utc=utc, load1=load, wall_ns=wall,
                 cpu_us=round(1e6 * (usage.ru_utime + usage.ru_stime)), rss_bytes=usage.ru_maxrss,
                 **counters, **first),
        )


def run(binary, src, out, expect_limit, probe=None):
    args = ["--json", "--compute", "cpu", "--output", out, "--maximum", src]
    code, stdout, stderr, usage = measure(binary, args, probe=probe)
    if expect_limit:
        require(code == 1 and not out.exists() and b"128 MiB decoded frame limit" in stdout + stderr,
                "reference must refuse this frame without writing")
        return {"status": "frame-limit", "size": "", "sha256_out": "", **usage}
    require(code == 0 and out.is_file(), (code, stderr[:300], stdout[:300]))
    info = json.loads(stdout)
    size = out.stat().st_size
    require(info["format"] == "PNG" and not info["lossy_used"], "expected a lossless PNG")
    require(info["before"] == src.stat().st_size and info["after"] == size, "wrong file sizes")
    require(0 < size <= src.stat().st_size, "size increased")
    digest = sha(out)
    require(size < src.stat().st_size or digest == sha(src), "input must win ties")
    return {"status": "verified", "size": size, "sha256_out": digest, **usage}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("inputs", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("--split", choices=["validate", "test", "train", "all"], default="all")
    parser.add_argument("--reverse", action="store_true", help="Invert version order for a repeat")
    parser.add_argument("--probe", type=Path, help="Local macOS counter reader compiled from usage.c")
    opts = parser.parse_args()
    require(sys.platform == "darwin", "RSS units in this protocol assume macOS")
    bins = {"0.1.6": opts.reference.resolve(), "0.1.7": opts.candidate.resolve()}
    hashes = {v: sha(p) for v, p in bins.items()}
    for version, binary in bins.items():
        name = subprocess.check_output([binary, "--version"], text=True).strip()
        require(name == "PixMinima " + version, name)
    rows = [r for r in read(HERE / "inputs.csv") if opts.split in ("all", r["split"])]
    require(len(rows) == len({r["sha256"] for r in rows}) > 0, "input list")
    files = {r["id"]: opts.inputs / (r["id"] + ".png") for r in rows}
    for r in rows:
        require(sha(files[r["id"]]) == r["sha256"], r["id"])
    path = opts.report
    path.parent.mkdir(parents=True, exist_ok=True)
    records = read(path) if path.exists() else []
    probe = opts.probe.resolve(strict=True) if opts.probe else None
    require(all(("energy_nj" in r) == bool(probe) for r in records), "incompatible probe settings")
    # Only resume whole verified pairs with the same binaries and order.
    sets = {}
    for i, row in enumerate(rows):
        key = row["group"]
        offset = sets.get(key, 0)
        sets[key] = offset + 1
        versions = list(bins)
        if bool(offset % 2) != opts.reverse:
            versions.reverse()
        if 2 * i < len(records):
            previous = records[2 * i:2 * i + 2]
            require(len(previous) == 2, "incomplete pair")
            for version, rec in zip(versions, previous):
                require(rec["id"] == row["id"] and rec["version"] == version
                        and rec["sha256_in"] == row["sha256"]
                        and rec["binary"] == hashes[version], "incompatible report")
            continue
        src = files[row["id"]]
        expected = verify_png(src, row)
        large = (3 * int(row["width"]) + 1) * int(row["height"]) > 128 << 20
        results = []
        with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
            for version in versions:
                print(now(), row["id"], version, flush=True)
                out = Path(tmp) / (version + ".png")
                result = run(bins[version], src, out, large and version == "0.1.6", probe)
                require(sha(src) == row["sha256"], "input changed")
                results.append(dict(id=row["id"], group=key, split=row["split"], version=version,
                                    binary=hashes[version], sha256_in=row["sha256"],
                                    rgb_sha256=expected[1], **result))
                print(now(), row["id"], version, result["status"], result["size"],
                      round(result["wall_ns"] / 1e9, 3), result["rss_bytes"], flush=True)
            if not large:
                require(results[0]["sha256_out"] == results[1]["sha256_out"], "bitstream changed")
            actual = verify_png(Path(tmp) / "0.1.7.png", row)
            require(actual[:2] == expected[:2], "pixels or metadata changed")
            if large:
                require(actual[2] == expected[2], "repacked scanlines changed")
        records.extend(results)
        checkpoint(path, records)
        print(now(), row["id"], "pair checked", flush=True)
    require(len(read(path)) == 2 * len(rows), "report length")


if __name__ == "__main__":
    main()
