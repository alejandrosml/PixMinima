"""Generate and independently validate the two PixMinima selection sets."""

import argparse
import csv
import hashlib
import io
import shutil
import struct
import sys
import tarfile
import tempfile
import urllib.request
from pathlib import Path

from PIL import Image, PngImagePlugin

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from verify import require_identity, signature

SOURCES = {
    "twemoji.tgz": (
        "https://codeload.github.com/twitter/twemoji/tar.gz/refs/tags/v14.0.2",
        "27dc3087fd067d321aff3e859056773aca748510b18b8b058276f6fa57e7f16c",
    ),
    "lucide.tgz": (
        "https://registry.npmjs.org/lucide-static/-/lucide-static-0.468.0.tgz",
        "d87c47325f0b2ac3ad2d6f056889da32b8f1216eafe4ed6534bc02786effe8cc",
    ),
    "flowers.tgz": (
        "https://storage.googleapis.com/download.tensorflow.org/example_images/flower_photos.tgz",
        "4c54ace7911aaffe13a365c34f650e71dd5bf1be0a58b464e5a7183e3e595d9c",
    ),
    "srgb.icc": (
        "https://raw.githubusercontent.com/saucecontrol/Compact-ICC-Profiles/bdd84663061bc4ae95ca70decff54f581e27f702/profiles/sRGB-v4.icc",
        "c56e1685d888f5edb92fe07f2750f387f8fe8e91b32ff8fb0b56bfbbb9458353",
    ),
}
# Separate source selection from encoder-dependent bytes.
SOURCE_FINGERPRINT = "b65e330008b120502225f25137b3aa5b8c8769959b2ed2312c87da0423d1cb64"
EXPECTED = {
    "exploration": (
        1000,
        "e7ead251c8ff75b190cb612763c788d3a2dd7e71052d25307c8475d98d93f74e",
    ),
    "validation": (
        250,
        "603e1123ddd384bbcd4807de92c8fe559fe5ce23c9182980697ebe48e7c0be3c",
    ),
}
COLUMNS = [
    "suite",
    "file",
    "case",
    "original",
    "source",
    "member",
    "source_sha256",
    "sha256",
    "bytes",
]
CASES = (
    ["png"] * 70
    + ["svg"] * 30
    + ["jpg"] * 30
    + ["jpeg"] * 15
    + ["webp"] * 20
    + ["gif"] * 15
    + ["tif"] * 10
    + ["bmp", "tga", "ppm", "ico", "cur", "apng"] * 5
    + ["gray", "gray16", "icc", "meta", "alpha", "palette"] * 5
)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def members(path, suffix):
    pool = {}
    with tarfile.open(path) as a:
        for m in a:
            if m.isfile() and m.name.endswith(suffix):
                data = a.extractfile(m).read()
                if suffix == ".jpg" and max(Image.open(io.BytesIO(data)).size) > 240:
                    continue
                pool.setdefault(sha(data), (m.name, data))
    return iter(pool[k] for k in sorted(pool))


def checksum(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def prepare(cache, sources=SOURCES):
    cache.mkdir(parents=True, exist_ok=True)
    for name, (url, key) in sources.items():
        path = cache / name
        if not path.exists():
            with (
                urllib.request.urlopen(url, timeout=120) as response,
                tempfile.NamedTemporaryFile(dir=cache, delete=False) as f,
            ):
                shutil.copyfileobj(response, f)
            partial = Path(f.name)
            if checksum(partial) != key:
                raise ValueError(f"Bad download: {name}")
            partial.replace(path)
        if checksum(path) != key:
            raise ValueError(name)


def source(kind, j):
    if kind == "svg":
        return "lucide"
    if kind in ("jpg", "jpeg", "gray", "gray16", "icc", "meta", "palette"):
        return "flowers"
    if kind in ("webp", "gif", "tif", "bmp", "tga", "ppm") and j % 2:
        return "flowers"
    return "twemoji"


def render(raw, src, kind, j, icc):
    im = Image.open(io.BytesIO(raw)).convert("RGBA" if src == "twemoji" else "RGB")
    im.thumbnail((41 + j % 37, 43 + j % 41), Image.Resampling.LANCZOS)
    b = io.BytesIO()
    if kind == "jpeg":
        im.save(
            b, "JPEG", quality=72 + j % 22, progressive=bool(j % 2), subsampling=j % 3
        )
    elif kind == "webp":
        im.save(b, "WEBP", lossless=j % 5 != 0, method=j % 5, exact=True)
    elif kind == "gif":
        im.save(b, "GIF", optimize=bool(j % 2))
    elif kind == "tif":
        im.convert("RGB").save(b, "TIFF", compression="raw")
    elif kind in ("bmp", "tga", "ppm"):
        im.convert("RGB").save(b, kind.upper())
    elif kind in ("ico", "cur"):
        im = im.resize((32, 32))
        im.save(b, "PNG")
        v = b.getvalue()
        b = io.BytesIO()
        icon = kind == "ico"
        b.write(
            struct.pack(
                "<HHHBBBBHHII",
                0,
                1 if icon else 2,
                1,
                32,
                32,
                0,
                0,
                1 if icon else 7,
                32 if icon else 8,
                len(v),
                22,
            )
            + v
        )
    elif kind == "apng":
        im.save(
            b,
            "PNG",
            save_all=True,
            append_images=[im.transpose(Image.Transpose.FLIP_LEFT_RIGHT)],
            duration=80,
            loop=0,
        )
    else:
        opts = {}
        if kind == "gray":
            im = im.convert("L")
        if kind == "gray16":
            g = im.convert("L")
            im = Image.frombytes(
                "I;16",
                g.size,
                b"".join(
                    struct.pack("<H", x * 256 + k % 256)
                    for k, x in enumerate(g.tobytes())
                ),
            )
        if kind == "icc":
            opts["icc_profile"] = icc
        if kind == "meta":
            tags = PngImagePlugin.PngInfo()
            tags.add_text("Description", "Flowers", zip=True)
            tags.add_itxt("Title", "Étude florale")
            opts["pnginfo"] = tags
        if kind == "palette":
            im = im.quantize(16)
        im.save(b, "PNG", compress_level=1 + j % 8, **opts)
    return b.getvalue()


def generate(root, cache):
    icc = (cache / "srgb.icc").read_bytes()
    pools = {
        k: members(cache / (k + ".tgz"), ext)
        for k, ext in [("twemoji", ".png"), ("lucide", ".svg"), ("flowers", ".jpg")]
    }
    rows = []
    for group in range(5):
        suite = "exploration" if group < 4 else "validation"
        dest = root / "inputs" / suite
        dest.mkdir(parents=True, exist_ok=True)
        for n, kind in enumerate(CASES):
            j = group * len(CASES) + n
            src = source(kind, j)
            member, raw = next(pools[src])
            ext = (
                "png"
                if kind in ("apng", "gray", "gray16", "icc", "meta", "alpha", "palette")
                else kind
            )
            copy = kind in ("png", "svg", "jpg")
            out = dest / f"{kind}-{j:04}.{ext}"
            if copy:
                data = raw
            else:
                data = render(raw, src, kind, j, icc)
            key = sha(data)
            out.write_bytes(data)
            rows.append(
                (
                    suite,
                    out.name,
                    kind,
                    int(copy),
                    src,
                    member,
                    sha(raw),
                    key,
                    len(data),
                )
            )
        print("Generated", len(rows), flush=True)
    with (root / "selection.csv").open("w", newline="", encoding="utf-8") as f:
        writer = csv.writer(f)
        writer.writerow(COLUMNS)
        writer.writerows(rows)


def fingerprint(rows, field):
    lines = (f"{r['file']} {r[field]}\n" for r in sorted(rows, key=lambda r: r["file"]))
    return sha("".join(lines).encode("ascii"))


def verify(root, strict):
    with (root / "selection.csv").open(newline="", encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    if fingerprint(rows, "source_sha256") != SOURCE_FINGERPRINT:
        raise ValueError("Selection of source images differs")
    for key in ["source_sha256", "sha256"]:
        if len({r[key] for r in rows}) != len(rows):
            raise ValueError(f"Duplicate {key}")
    for suite, (count, expected) in EXPECTED.items():
        dest = root / "inputs" / suite
        group = [r for r in rows if r["suite"] == suite]
        if len(group) != count or {p.name for p in dest.iterdir()} != {
            r["file"] for r in group
        }:
            raise ValueError(f"Unexpected files in {suite}")
        total = 0
        for r in group:
            path = dest / r["file"]
            if checksum(path) != r["sha256"] or path.stat().st_size != int(r["bytes"]):
                raise ValueError(f"File differs from manifest: {path}")
            total += path.stat().st_size
            signature(path)
            require_identity(path)
        key = fingerprint(group, "sha256")
        print(f"{suite}: {count} verified, {total} bytes, SHA-256 {key}", flush=True)
        if key != expected:
            msg = f"{suite} differs from the reference build. Check Pillow and codec versions."
            if strict:
                raise ValueError(msg)
            print("Warning:", msg, file=sys.stderr)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Directory outside the repository")
    parser.add_argument(
        "--cache", type=Path, help="Reuse downloaded archives (default ROOT/source)"
    )
    parser.add_argument(
        "--verify-only", action="store_true", help="Verify existing inputs offline"
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Require reference hashes for all generated bytes",
    )
    args = parser.parse_args()
    root = args.root.resolve()
    for tool in ["ffmpeg", "jpegtran"]:
        if not shutil.which(tool):
            parser.error(f"{tool} missing from PATH")
    if args.verify_only:
        verify(root, args.strict)
        return
    root.mkdir(exist_ok=True, parents=True)
    cache = args.cache or root / "source"
    if (
        any((root / "inputs" / name).exists() for name in EXPECTED)
        or (root / "selection.csv").exists()
    ):
        parser.error("Choose a fresh output directory or use --verify-only")
    prepare(cache)
    with tempfile.TemporaryDirectory(dir=root) as tmp:
        stage = Path(tmp)
        generate(stage, cache)
        verify(stage, args.strict)
        (root / "inputs").mkdir(exist_ok=True)
        for suite in EXPECTED:
            (stage / "inputs" / suite).rename(root / "inputs" / suite)
        (stage / "selection.csv").rename(root / "selection.csv")


if __name__ == "__main__":
    main()
