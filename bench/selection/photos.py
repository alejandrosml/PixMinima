"""Build a separate set of 18 photographic RGB8 test images."""

import argparse
import csv
import sys
import tempfile
from pathlib import Path

from PIL import Image

from build import fingerprint, prepare, require_identity, sha, signature

REFERENCE = "4abb23580564620a02c9e631f75b8f00e4e36c559732fb2eb60333aa0f9bf780"
KODAK = "https://r0k.us/graphics/kodak/kodak/"
OPENCV = "https://raw.githubusercontent.com/opencv/opencv/4.11.0/samples/data/"
# A nonzero value is the long edge in pixels after downsampling.
PHOTOS = {
    "kodim02.png": (
        256,
        "4f4b74a79237e311d72cad958237b5f7088d8bce1c82305ebefe1a70e3022dfd",
    ),
    "kodim03.png": (
        268,
        "e25ca1ff2f0c0cb5fdfd5f9b0a0bb21ac4c3de3c84a67f35b09a85d3306249db",
    ),
    "kodim06.png": (
        280,
        "363510303b715d4cbc384e1ce227e466b613a09e1b71ae985882bf8e7fbd9b18",
    ),
    "kodim08.png": (
        292,
        "ba23983c76b4832ee0e8af0592664756841a16779acd69f792e268fb6d13d6e7",
    ),
    "kodim09.png": (
        304,
        "6a4361c2fc194feb4edaa9f9a4a0620fb9943e460ac7fdf037fb0f6dd6607a7d",
    ),
    "kodim11.png": (
        316,
        "7936814b58b5387fce2e4e2488b4ec830dadd95fa9520f358ddb30990b50f2b6",
    ),
    "kodim12.png": (
        328,
        "d78c37c2f04f23761ed2367dd77e2db584ddd4c3950833fecf89f199a8126980",
    ),
    "kodim16.png": (
        340,
        "a89c7268ccd4718ba424a99fc4643c572cf692ca6eae887185ceb4e9f11d2e54",
    ),
    "kodim19.png": (
        352,
        "b7450b264b1b0a411390d8931b112c27905a992520fc90569dc4b920aa32bbdc",
    ),
    "kodim21.png": (
        364,
        "ac958597c82073f6bb65129c68f72b651db5b9efd82e11547d07350214bc268b",
    ),
    "kodim22.png": (
        376,
        "1cee58eb1f2d9c7ebb254d208a03c783ce6cf2c4d8c2cf45e235dd23b4ce1b29",
    ),
    "kodim23.png": (
        384,
        "e3111a2fd4da24af15d6459ef9eacfe54106b38e27b4a21821b75c3f5d2d5baf",
    ),
    "baboon.jpg": (
        0,
        "1a1dd18d78eec44420af3b0b7f08ee3d41c982916cae3ce203d7ff35d754cc0f",
    ),
    "fruits.jpg": (
        0,
        "9c031d80a1c52da5eca790db896baffec6a7e52bf786cdb7bbfca5c7f880e6a1",
    ),
    "home.jpg": (0, "23b8cf46a1965d0ec33459b875aed43187802834db49e0daa9fa2cc842e9d8d2"),
    "kodim01.png": (
        0,
        "a56e27cbf5f843c048b6af1d6e090760e9c92fadba88b7dee0205918a37523bd",
    ),
    "kodim13.png": (
        0,
        "bc34a3ce58dea09dce1704c997171602de90cb34d0c8503a988b77f473d39b08",
    ),
    "kodim24.png": (
        0,
        "1071c68372cc5a01435c2c225a5cf7d4bb803846ec08bb6b3d6721b156d7cb96",
    ),
}


def create(root, cache, strict):
    dest = root / "inputs" / "photos"
    manifest = root / "photos.csv"
    if dest.exists() or manifest.exists():
        raise FileExistsError("Choose a fresh output directory for photos")
    sources = {
        name: ((KODAK if name.endswith(".png") else OPENCV) + name, key)
        for name, (_, key) in PHOTOS.items()
    }
    prepare(cache, sources)
    rows = []
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        stage = Path(tmp) / "photos"
        stage.mkdir()
        for name, (side, key) in PHOTOS.items():
            src = cache / name
            with Image.open(src) as im:
                if im.mode != "RGB":
                    raise ValueError(f"Expected RGB photograph: {name}")
                w, h = im.size
                if side:
                    im.thumbnail((side, side), Image.Resampling.LANCZOS)
                size = im.width * im.height * 3
                category = "reduced" if side else "large" if size > 2**20 else "native"
                out = stage / f"{category}-{src.stem}.png"
                if src.suffix == ".png" and not side:
                    out.write_bytes(src.read_bytes())
                else:
                    im.save(out, "PNG", compress_level=6)
                data = out.read_bytes()
                if data[24:29] != bytes([8, 2, 0, 0, 0]) or require_identity(out):
                    raise ValueError(f"Unexpected PNG layout: {out}")
                if (
                    signature(out)["shape"] != im.size
                    or Image.open(out).tobytes() != im.tobytes()
                ):
                    raise ValueError(f"PNG pixels differ: {out}")
                rows.append(
                    {
                        "file": out.name,
                        "category": category,
                        "source": sources[name][0],
                        "source_width": w,
                        "source_height": h,
                        "width": im.width,
                        "height": im.height,
                        "raster_bytes": size,
                        "source_sha256": key,
                        "sha256": sha(data),
                        "bytes": len(data),
                    }
                )
        if (
            len({r["sha256"] for r in rows}) != 18
            or len({r["source_sha256"] for r in rows}) != 18
        ):
            raise ValueError("Duplicate photograph")
        key = fingerprint(rows, "sha256")
        print(f"18 verified, {sum(r['bytes'] for r in rows)} bytes, SHA-256 {key}")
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
    parser.add_argument("root", type=Path)
    parser.add_argument("--cache", type=Path)
    parser.add_argument("--strict", action="store_true")
    args = parser.parse_args()
    args.root.mkdir(parents=True, exist_ok=True)
    create(args.root, args.cache or args.root / "source", args.strict)
