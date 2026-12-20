"""Recreate the independent Maximum photo inputs outside the checkout."""

import argparse
import csv
import hashlib
import shutil
import sys
import tempfile
import urllib.request
from pathlib import Path

from PIL import Image

SOURCES = Path(__file__).with_name("sources.csv")
BASE = "https://upload.wikimedia.org/wikipedia/commons/"
AGENT = (
    "PixMinima/0.1.6 (compression benchmark; https://github.com/alejandrosml/PixMinima)"
)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def fetch(cache, row):
    target = cache / Path(row["source"]).name
    if not target.exists():
        request = urllib.request.Request(
            BASE + row["source"], headers={"User-Agent": AGENT}
        )
        with tempfile.TemporaryDirectory(dir=cache) as tmp:
            part = Path(tmp) / target.name
            with (
                urllib.request.urlopen(request, timeout=90) as response,
                part.open("xb") as f,
            ):
                shutil.copyfileobj(response, f)
            if digest(part) != row["source_sha256"]:
                raise ValueError(
                    f"Different source from Wikimedia Commons: {target.name}"
                )
            part.rename(target)
    if digest(target) != row["source_sha256"]:
        raise ValueError(f"Source SHA-256 mismatch: {target}")
    return target


def render(source, dest, recipe):
    if recipe == "copy":
        shutil.copyfile(source, dest)
        return
    with Image.open(source) as image:
        if image.mode != "RGB":
            raise ValueError(f"Expected RGB pixels: {source}")
        if recipe in ("png1472", "jpeg1760"):
            side = 1472 if recipe == "png1472" else 1760
            image.thumbnail((side, side), Image.Resampling.LANCZOS)
        image.info.clear()
        if recipe in ("png", "png1472"):
            image.save(dest, "PNG", compress_level=6)
        elif recipe == "jpeg1760":
            image.save(dest, "JPEG", quality=91, subsampling=0)
        elif recipe == "progressive":
            image.save(dest, "JPEG", quality=89, subsampling=2, progressive=True)
        else:
            raise ValueError(f"Unknown recipe: {recipe}")


def build(root, cache, check, strict):
    with SOURCES.open(newline="", encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    if any(
        len({r[key] for r in rows}) != 11
        for key in ("group", "source_sha256", "input_sha256")
    ):
        raise ValueError("Missing or repeated source or input")
    if not check:
        if (root / "inputs").exists():
            raise FileExistsError("Use a new directory or --check")
        root.mkdir(parents=True, exist_ok=True)
        cache.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        folder = root / "inputs" if check else Path(tmp)
        for row in rows:
            dest = folder / row["group"] / row["file"]
            if not check:
                dest.parent.mkdir()
                render(fetch(cache, row), dest, row["recipe"])
            if set(dest.parent.iterdir()) != {dest}:
                raise ValueError(f"Expected one file in {dest.parent}")
            with Image.open(dest) as image:
                if image.mode != "RGB" or image.size != (
                    int(row["width"]),
                    int(row["height"]),
                ):
                    raise ValueError(f"Unexpected image: {dest}")
                image.verify()
            sha = digest(dest)
            if sha != row["input_sha256"]:
                if strict or row["recipe"] == "copy":
                    raise ValueError(f"Different input: {dest.name}")
                print(
                    f"Encoder mismatch for {dest.name}. Compare both versions on this same input.",
                    file=sys.stderr,
                )
            print(row["group"], sha, flush=True)
        if not check:
            # Commit the staged input tree only after checking every image.
            (root / "inputs").mkdir()
            for row in rows:
                (folder / row["group"]).rename(root / "inputs" / row["group"])


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("--cache", type=Path, help="Directory with original Wikimedia files")
    p.add_argument(
        "--check", action="store_true", help="Verify existing inputs offline"
    )
    p.add_argument(
        "--strict",
        action="store_true",
        help="Require reference hashes for all generated inputs",
    )
    args = p.parse_args()
    build(args.root, args.cache or args.root / "source", args.check, args.strict)
