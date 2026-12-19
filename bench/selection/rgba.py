"""Generate an RGBA8 stress set from previously unused, indexed Twemoji."""

import argparse
import csv
import io
import sys
import tempfile
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from verify import chunks, png_semantics

from build import (
    SOURCE_FINGERPRINT,
    SOURCES,
    fingerprint,
    members,
    prepare,
    require_identity,
    sha,
    signature,
)

REFERENCE = "2659f2c9081bdbeaf40aa25fd86e3ab599b5bb31299da7c2c87a52e47c46b4a9"
COUNT = 187


def create(root, cache, strict):
    dest = root / "inputs" / "rgba"
    manifest = root / "rgba.csv"
    if dest.exists() or manifest.exists():
        raise FileExistsError("Choose a directory without an RGBA set")
    with (root / "selection.csv").open(newline="", encoding="utf-8") as f:
        previous = list(csv.DictReader(f))
    if fingerprint(previous, "source_sha256") != SOURCE_FINGERPRINT:
        raise ValueError("Build the original selection before extending it")
    reserved = {r["source_sha256"] for r in previous}
    archive = "twemoji.tgz"
    prepare(cache, {archive: SOURCES[archive]})
    rasters = set()
    rows = []
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        stage = Path(tmp) / "rgba"
        stage.mkdir()
        # The same Twemoji archive and ordering are used by build.py.
        for name, data in members(cache / archive, ".png"):
            with Image.open(io.BytesIO(data)) as original:
                pixels = original.convert("RGBA")
            raster = sha(pixels.tobytes())
            if raster in rasters:
                continue
            rasters.add(raster)
            if sha(data) in reserved or data[25] != 3 or pixels.size != (72, 72):
                continue
            colors = pixels.getcolors(maxcolors=256)
            if not colors or len(colors) < 2:
                continue
            hidden = sum(n for n, rgba in colors if not rgba[3] and any(rgba[:3]))
            if not hidden:
                continue
            pixels.info.clear()
            out = stage / f"rgba-{len(rows) + 1:03}.png"
            pixels.save(out, "PNG", compress_level=6)
            encoded = out.read_bytes()
            if (
                encoded[24:29] != bytes([8, 6, 0, 0, 0])
                or require_identity(out)
                or any(t not in (b"IHDR", b"IDAT", b"IEND") for t, _ in chunks(encoded))
            ):
                raise ValueError(f"Unexpected PNG layout: {out}")
            # Independent decoding includes invisible RGB and indexed tRNS.
            if signature(out) != png_semantics(data):
                raise ValueError(f"PNG semantics changed: {name}")
            with Image.open(out) as decoded:
                if decoded.tobytes() != pixels.tobytes():
                    raise ValueError(f"RGBA mismatch: {name}")
            rows.append(
                {
                    "file": out.name,
                    "member": name,
                    "colors": len(colors),
                    "hidden_rgb_pixels": hidden,
                    "source_sha256": sha(data),
                    "sha256": sha(encoded),
                    "rgba_sha256": raster,
                    "bytes": len(encoded),
                }
            )
            if len(rows) == COUNT:
                break
        if len({r["sha256"] for r in rows}) != COUNT:
            raise ValueError("Insufficient distinct indexed sources")
        key = fingerprint(rows, "sha256")
        print(f"{COUNT} verified, {sum(r['bytes'] for r in rows)} bytes, SHA-256 {key}")
        if key != REFERENCE:
            message = "PNG bytes differ from the reference build"
            if strict:
                raise ValueError(message)
            print("Warning:", message, file=sys.stderr)
        with (Path(tmp) / manifest.name).open("w", encoding="utf-8", newline="") as f:
            writer = csv.DictWriter(f, fieldnames=rows[0].keys())
            writer.writeheader()
            writer.writerows(rows)
        dest.parent.mkdir(parents=True, exist_ok=True)
        stage.rename(dest)
        (Path(tmp) / manifest.name).rename(manifest)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Directory containing selection.csv")
    parser.add_argument("--cache", type=Path)
    parser.add_argument("--strict", action="store_true")
    args = parser.parse_args()
    create(args.root, args.cache or args.root / "source", args.strict)
