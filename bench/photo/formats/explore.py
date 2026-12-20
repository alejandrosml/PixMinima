"""Exploratory paired trials. Run from repository root with Pillow installed."""

import argparse
import csv
import hashlib
import io
import json
import os
import struct
import subprocess
import tarfile
import zlib
from pathlib import Path

from check import W, inflate, photoshop, require, sha, tiff
from PIL import Image

SOURCE_SHA = "4c54ace7911aaffe13a365c34f650e71dd5bf1be0a58b464e5a7183e3e595d9c"


def choose(archive):
    # Recreate the first 600 unique Flickr IDs from model/bands.py and exclude
    # ALL variants of these IDs, plus the single earlier photo fixture.
    with tarfile.open(archive) as tar:
        manifest = {}
        for member in tar:
            if member.name.endswith(".jpg"):
                data = tar.extractfile(member).read()
                manifest[sha(data)] = member.name
        credits = tar.extractfile("flower_photos/LICENSE.txt").read().decode()
    credits = {s.split(" ")[0]: s for s in credits.splitlines() if " CC-BY " in s}
    used = set()
    for digest, name in sorted(manifest.items(), reverse=True):
        used.add(Path(name).name.split("_")[0])
        if len(used) == 600:
            break
    used.add("13176521023")
    selected = {}
    for digest, name in sorted(manifest.items()):
        flickr_id = Path(name).name.split("_")[0]
        if flickr_id in used:
            continue
        selected[name] = (digest, credits[name.removeprefix("flower_photos/")])
        used.add(flickr_id)
        if len(selected) == 16:
            break
    require(len(selected) == 16, "Incomplete photo selection")
    with tarfile.open(archive) as tar:
        buffers = {m.name: tar.extractfile(m).read() for m in tar if m.name in selected}
    for name, (digest, credit) in selected.items():
        data = buffers[name]
        require(sha(data) == digest, "Unexpected source")
        yield name, digest, credit, Image.open(io.BytesIO(data)).convert("RGB")


def execute(cli, path, dest, fmt, data, verify, rgb):
    result = subprocess.check_output(
        [cli, "--maximum", "--compute", "cpu", "--json", "--output", dest, path],
        env={**os.environ, "RAYON_NUM_THREADS": "1"},
        timeout=120,
        text=True,
    )
    stats = json.loads(result)
    out = dest.read_bytes()
    require(
        stats["format"] == fmt.upper()
        and stats["before"] == len(data)
        and stats["after"] == len(out)
        and 0 < len(out) <= len(data)
        and stats["lossy_used"] is False
        and stats["saved"] == len(data) - len(out),
        "CLI report",
    )
    require(path.read_bytes() == data, "Source modified")
    verify(out)
    if fmt == "tiff":
        with Image.open(dest) as im:
            require(im.mode == "RGB" and im.tobytes() == rgb, "Pillow TIFF mismatch")
    return out


GROUPS = (("tiff", 64), ("psd", 64), ("tiff", 21), ("tiff", 42))


def check_extra(executable, old, new, size):
    """Replay the scalar encoder on the exact bytes fed to DEFLATE."""

    def strip(tiff_data):
        with Image.open(io.BytesIO(tiff_data)) as image:
            (offset,) = image.tag_v2[273]
            (length,) = image.tag_v2[279]
            return tiff_data[offset : offset + length]

    before, after = strip(old), strip(new)
    raw = inflate(before, size)
    require(inflate(after, size) == raw, "TIFF predictor changed")
    extra = subprocess.check_output([executable], input=raw, timeout=120)
    require(extra == after and len(extra) < len(before), "Unexpected TIFF encoder")
    print(f"Matched Extra zlib stream, {len(before)} -> {len(after)} bytes")


def measure(folder, tools, photos, extra):
    for fmt, height in GROUPS:
        for index, (name, digest, credit, image) in enumerate(photos, start=1):
            x, y = (image.width - W) // 2, (image.height - height) // 2
            require(x >= 0 and y >= 0, "Crop out of bounds")
            rgb = image.crop((x, y, x + W, y + height)).tobytes()
            key = f"{index:02}-{height}.{fmt}"
            row = {
                "case": key,
                "source": name,
                "source_sha256": digest,
                "pixel_sha256": sha(image.tobytes()),
                "credit": credit,
                "width": W,
                "height": height,
                "x": x,
                "y": y,
                "rgb_sha256": sha(rgb),
                "raw_bytes": len(rgb),
                "input_bytes": "",
                "input_sha256": "",
                "old_bytes": "",
                "new_bytes": "",
                "saved": "",
                "old_sha256": "",
                "new_sha256": "",
                "error": "",
            }
            try:
                if fmt == "tiff":
                    data, blocks, verify = tiff(rgb, level=6, height=height)
                else:
                    data, blocks, verify = photoshop(rgb, False, level=6)
                require(
                    blocks == [len(rgb)] and 6144 < len(rgb) < 1048576,
                    "Incorrect payload",
                )
                verify(data)
                path = folder / ("in-" + key)
                path.write_bytes(data)
                row.update(input_bytes=len(data), input_sha256=sha(data))
                old, new = [
                    execute(
                        cli, path, folder / (tag + "-" + key), fmt, data, verify, rgb
                    )
                    for tag, cli in zip(("old", "new"), tools, strict=True)
                ]
                row.update(
                    old_bytes=len(old),
                    new_bytes=len(new),
                    saved=len(old) - len(new),
                    old_sha256=sha(old),
                    new_sha256=sha(new),
                )
                if extra and fmt == "tiff" and len(new) < len(old):
                    check_extra(extra, old, new, len(rgb))
            except (
                OSError,
                ValueError,
                KeyError,
                subprocess.SubprocessError,
                zlib.error,
                struct.error,
            ) as error:
                row["error"] = repr(error)
            yield row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path, help="TF Flowers flower_photos.tgz")
    parser.add_argument("old", type=Path, help="0.1.5 CLI")
    parser.add_argument("new", type=Path, help="0.1.6 CLI")
    parser.add_argument("out", type=Path, help="New output directory")
    parser.add_argument(
        "--extra", type=Path, help="Optional compiled extra.rs replay helper"
    )
    args = parser.parse_args()
    digest = hashlib.sha256()
    with args.archive.open("rb") as stream:
        while chunk := stream.read(1 << 20):
            digest.update(chunk)
    require(digest.hexdigest() == SOURCE_SHA, "Unexpected TF Flowers archive")
    photos = list(choose(args.archive))
    tools = [args.old.resolve(strict=True), args.new.resolve(strict=True)]
    versions = [
        subprocess.check_output([exe, "--version"], text=True).strip() for exe in tools
    ]
    require(
        versions == ["PixMinima 0.1.5", "PixMinima 0.1.6"], "Unexpected CLI versions"
    )
    args.out.mkdir(exist_ok=False, parents=True)
    with (args.out / "tools.csv").open("x", newline="") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(["version", "sha256"])
        for exe, ver in zip(tools, versions, strict=True):
            writer.writerow([ver, sha(exe.read_bytes())])
    rows = []
    with (args.out / "results.csv").open("x", newline="", encoding="utf-8") as stream:
        for row in measure(
            args.out,
            tools,
            photos,
            args.extra.resolve(strict=True) if args.extra else None,
        ):
            if not rows:
                writer = csv.DictWriter(
                    stream, fieldnames=row.keys(), lineterminator="\n"
                )
                writer.writeheader()
            writer.writerow(row)
            stream.flush()
            rows.append(row)
            print(row["case"], row["error"] or row["saved"], flush=True)
    require(
        len(rows) == 64 and all(not row["error"] for row in rows),
        "Incomplete or failed cases",
    )
    require(all(row["saved"] >= 0 for row in rows), "At least one size regression")


if __name__ == "__main__":
    main()
