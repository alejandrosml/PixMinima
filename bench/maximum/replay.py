"""Replay a complete group of Maximum checks from a local directory or ZIP.

The manifest pins input and reference file bytes. Images are not distributed
with the repository. No archive member gets to choose an output pathname.
"""

import argparse
from collections import Counter, defaultdict
from contextlib import nullcontext
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess
import tempfile
import zipfile
import zlib

from PIL import Image

from compare import HERE, checkpoint, measure, now, read, require, sha
from run import compare
from verify import chunks, require_identity, signature


MANIFEST = HERE / "regression.csv"
COUNTS = dict(legacy=1500, commons=13, large=38, crafted=6, formats=14)


def collect(source, group, row):
    key = f"{group}/{row['file']}"
    size = int(row["source_bytes"])
    require(0 < size <= 100_000_000, key)
    if isinstance(source, zipfile.ZipFile):
        info = source.getinfo(key)
        require(info.file_size == size, key)
        data = source.read(info)
    else:
        path = source / key
        require(path.stat().st_size == size, key)
        data = path.read_bytes()
    require(hashlib.sha256(data).hexdigest() == row["input_sha256"], key)
    return data


def rgb(path):
    parts = list(chunks(path.read_bytes()))
    meta = [(k, d) for k, d in parts if k != b"IDAT"]
    header = meta[0][1]
    require(header[8:] == bytes([8, 2, 0, 0, 0]), "expected RGB8")
    w, h = struct.unpack(">II", header[:8])
    require(0 < w * h <= 45_000_000, "unexpected size")
    stride = 3 * w + 1
    decoder = zlib.decompressobj()
    raw = decoder.decompress(b"".join(d for k, d in parts if k == b"IDAT"), stride * h + 1)
    require(decoder.eof and len(raw) == stride * h, "zlib bounds")
    require(not decoder.unused_data and not decoder.unconsumed_tail, "zlib tail")
    require(max(raw[::stride]) < 5, "invalid filter")
    del parts, raw
    with Image.open(path) as image:
        require(image.mode == "RGB" and image.size == (w, h) and image.n_frames == 1, "geometry")
        digest = hashlib.sha256(image.tobytes()).hexdigest()
    run = subprocess.run(
        ["ffmpeg", "-nostdin", "-v", "error", "-threads", "1", "-i", path, "-frames:v",
         "1", "-pix_fmt", "rgb24", "-threads", "1", "-f", "rawvideo", "-"],
        capture_output=True, check=True, timeout=300,
    )
    require(not run.stderr and len(run.stdout) == w * h * 3, "ffmpeg output")
    require(hashlib.sha256(run.stdout).hexdigest() == digest, "decoder disagreement")
    return meta, digest


def replay(binary, suite, inputs, rows, out):
    args = ["--json", "--compute", "cpu", "--maximum", "--output-dir", out, *inputs]
    code, stdout, stderr, usage = measure(binary, args)
    require(code == 0 and not stderr, (code, stderr[:200], stdout[:200]))
    require(set(out.iterdir()) == {out / p.name for p in inputs}, "output names")
    reports = [json.loads(line) for line in stdout.splitlines()]
    index = {Path(r["input"]).name: r for r in reports}
    require(len(index) == len(reports) == len(inputs), "report count")
    formats = set()
    total = smaller = 0
    for p, row in zip(inputs, rows):
        dst = out / p.name
        r = index[p.name]
        require(Path(r["input"]).samefile(p) and Path(r["output"]).samefile(dst), p.name)
        before, after = p.stat().st_size, dst.stat().st_size
        require(r["before"] == before and r["after"] == after, p.name)
        require(before >= after > 0 and r["lossy_used"] is False, p.name)
        require(sha(p) == row["input_sha256"] and sha(dst) == row["v016_sha256"], p.name)
        require(after < before or row["input_sha256"] == row["v016_sha256"], p.name)
        if suite == "large":
            require(rgb(p) == rgb(dst), p.name)
        elif suite != "formats":
            # The seven specialized format verifiers run in bench/photo/formats/check.py.
            status, reason, ok = compare(p, dst, signature(p), require_identity(p))
            require(ok, (p.name, status, reason))
        total += after
        smaller += int(before > after)
        formats.add(r["format"])
    return dict(output=total, equal=len(rows), reduced=smaller,
                formats="|".join(sorted(formats)), **usage)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--binary", type=Path, help="Omit to verify only the inputs.")
    parser.add_argument("--report", type=Path, help="CSV to create or resume, one record per group.")
    parser.add_argument("--suite", choices=COUNTS, action="append")
    opts = parser.parse_args()
    require(bool(opts.binary) == bool(opts.report), "use --binary together with --report")
    rows = read(MANIFEST)
    require(Counter(r["suite"] for r in rows) == COUNTS, "suite sizes")
    require(len({r["input_sha256"] for r in rows}) == len(rows), "duplicate input")
    groups = defaultdict(list)
    for row in rows:
        for field in ("file", "group"):
            require(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_.-]*", row[field]), "filename")
        if not opts.suite or row["suite"] in opts.suite:
            groups[row["suite"], row["group"]].append(row)
    report = []
    if opts.binary:
        binary = opts.binary.resolve()
        binary_digest = sha(binary)
        version = subprocess.check_output([binary, "--version"], text=True).strip()
        require(version.startswith("PixMinima "), "unexpected executable")
        if opts.report.exists():
            report = read(opts.report)
            require(0 < len(report) <= len(groups), "report size")
    source = nullcontext(opts.source) if opts.source.is_dir() else zipfile.ZipFile(opts.source)
    with source as src:
        for i, ((suite, group), members) in enumerate(groups.items()):
            require(len({r["file"].casefold() for r in members}) == len(members), group)
            print(now(), suite, group, len(members), flush=True)
            if not opts.binary:
                for row in members:
                    collect(src, group, row)
                continue
            key = dict(version=version, binary=binary_digest, manifest=sha(MANIFEST),
                       suite=suite, group=group, files=len(members),
                       source=sum(int(r["source_bytes"]) for r in members))
            if i < len(report):
                require(all(report[i][k] == str(v) for k, v in key.items()), "report mismatch")
                require(report[i]["equal"] == str(len(members)), "partial result")
                continue
            with tempfile.TemporaryDirectory(dir=opts.report.parent) as tmp:
                out = Path(tmp) / "out"
                out.mkdir()
                paths = []
                for row in members:
                    path = Path(tmp) / row["file"]
                    path.write_bytes(collect(src, group, row))
                    paths.append(path)
                result = replay(binary, suite, paths, members, out)
                require(sha(binary) == binary_digest, "executable changed")
                report.append({**key, **result})
                checkpoint(opts.report, report)
                print(now(), "checked", group, result["equal"], result["output"], flush=True)
    print("Verified", sum(map(len, groups.values())), "inputs" if not opts.binary else "outputs")


if __name__ == "__main__":
    main()
