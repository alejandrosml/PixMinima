"""Exercise Maximum's large-PNG path with synthetic, self-contained files.

The two valid encodes can take several minutes. Only private temporary files
are written. Requires Pillow and FFmpeg for independent sample checks.
"""

from argparse import ArgumentParser
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import tempfile
import zlib

from PIL import Image

from compare import chunks, now, require, sha


def chunk(kind, payload):
    crc = zlib.crc32(kind + payload)
    return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", crc)


def png(width, height, color, packed, *, marker=b"vpAg", animated=False):
    ihdr = struct.pack(">IIBBBBB", width, height, 8, color, 0, 0, 0)
    controls = b""
    if animated:
        controls = chunk(b"acTL", struct.pack(">II", 1, 0))
        controls += chunk(b"fcTL", struct.pack(">IIIIIHHBB", 0, width, height, 0, 0, 1, 10, 0, 0))
    n = len(packed) // 3
    return b"".join([
        b"\x89PNG\r\n\x1a\n", chunk(b"IHDR", ihdr),
        chunk(b"cICP", bytes([1, 13, 0, 1])), controls, chunk(marker, b"preserve"),
        chunk(b"IDAT", packed[:n]), chunk(b"IDAT", packed[n:2*n]), chunk(b"IDAT", packed[2*n:]),
        chunk(b"tEXt", b"Comment\0after the pixels"), chunk(b"IEND", b""),
    ])


def encode_rows(row, height, last=None):
    z = zlib.compressobj(1)
    stream = bytearray()
    for _ in range(height - 1):
        stream.extend(z.compress(row))
    stream.extend(z.compress(row if last is None else last))
    stream.extend(z.flush())
    return bytes(stream)


def inspect(path, row, height, color):
    parts = list(chunks(path.read_bytes()))
    meta = [(k, b) for k, b in parts if k != b"IDAT"]
    decoder = zlib.decompressobj()
    raw = decoder.decompress(b"".join(b for k, b in parts if k == b"IDAT"), len(row) * height + 1)
    require(decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail, "zlib bounds")
    require(len(raw) == len(row) * height, "wrong decoded length")
    view = memoryview(raw)
    require(all(view[i:i + len(row)] == row for i in range(0, len(raw), len(row))), "row mismatch")
    del view, raw
    samples = hashlib.sha256()
    for _ in range(height):
        samples.update(row[1:])
    with Image.open(path) as image:
        require(image.mode == ("RGB" if color == 2 else "RGBA"), "changed layout")
        require(hashlib.sha256(image.tobytes()).digest() == samples.digest(), "Pillow samples")
    ff = subprocess.run(
        ["ffmpeg", "-nostdin", "-v", "error", "-threads", "1", "-i", path, "-frames:v", "1",
         "-threads", "1", "-pix_fmt", "rgb24" if color == 2 else "rgba", "-f", "rawvideo", "-"],
        capture_output=True, timeout=300, check=True,
    )
    require(not ff.stderr and hashlib.sha256(ff.stdout).digest() == samples.digest(), "FFmpeg samples")
    return meta


def exercise(binary, root, failures_only):
    src, out = root / "input.png", root / "output.png"

    def run(name, data, expected, effort="--maximum"):
        print(now(), name, flush=True)
        src.write_bytes(data)
        digest = sha(src)
        if out.exists():
            out.unlink()
        call = subprocess.run(
            [binary, "--compute", "cpu", effort, "--json", "--output", out, src],
            capture_output=True, timeout=3600,
        )
        require(sha(src) == digest, "source changed")
        info = json.loads(call.stdout)
        if expected == "reject":
            require(call.returncode == 1 and "error" in info and not out.exists(), name)
            if name in ("thorough-limit", "one-frame-APNG", "above-192-MiB"):
                limit = 192 if name == "above-192-MiB" else 128
                require(f"{limit} MiB" in info["error"], name)
            require(set(root.iterdir()) == {src}, "unexpected temporary file")
            print("rejected", info["error"], flush=True)
            return
        require(call.returncode == 0 and not info["lossy_used"], (name, info))
        require(info["before"] == len(data) and info["after"] == out.stat().st_size, "sizes")
        if expected == "preserve":
            require(out.read_bytes() == data, name)
        else:
            require(out.stat().st_size < len(data), name)
        print("verified", len(data), out.stat().st_size, sha(out), flush=True)

    # A 5461-pixel line has exactly 16384 filtered bytes.
    width, height = 5461, 8193
    row = b"\0" + b"\x13\x27\x42" * width
    packed = encode_rows(row, height)
    complete = png(width, height, 2, packed)
    run("thorough-limit", complete, "reject", "--thorough")
    run("above-192-MiB", png(width, 12289, 2, packed), "reject")
    run("one-frame-APNG", png(width, height, 2, packed, animated=True), "reject")
    run("CRC", complete[:29] + bytes([complete[29] ^ 1]) + complete[30:], "reject")
    for name, stream in [
        ("extra-zlib", packed + zlib.compress(b"")),
        ("truncated", packed[:-1]),
        ("short", encode_rows(row, height, row[:-1])),
        ("long", encode_rows(row, height, row + b"\0")),
        ("bad-final-filter", encode_rows(row, height, b"\5" + row[1:])),
    ]:
        run(name, png(width, height, 2, stream), "reject")
    run("unknown-unsafe-to-copy", png(width, height, 2, packed, marker=b"vpAG"), "preserve")
    if failures_only:
        return
    # Hidden RGB at zero alpha, partial opacity and opaque samples.
    rgba = b"\0" + (bytes([231, 42, 71, 0, 3, 5, 7, 85, 9, 0, 11, 255]) * 2731)[:8191*4]
    for width, h, color, scanline in [(5461, 12288, 2, row), (8191, 6144, 6, rgba)]:
        data = png(width, h, color, encode_rows(scanline, h))
        run(f"{width}x{h}", data, "shrink")
        source_meta = [(k, b) for k, b in chunks(data) if k != b"IDAT"]
        require(inspect(out, scanline, h, color) == source_meta, "metadata mismatch")


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--failures-only", action="store_true", help="Skip the two long encodes")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        exercise(args.binary.resolve(), Path(tmp), args.failures_only)
    print(now(), "all checks passed")
