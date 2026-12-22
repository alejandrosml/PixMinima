"""Generate the six 4–5 MiB filtered PNG layouts used for the regression check."""

import argparse
import hashlib
from pathlib import Path
import random
import struct
import zlib

from compare import HERE, read, require
from limits import chunk
from verify import pairs


LAYOUTS = [
    ("rgba8", 1093, 971, 8, 6, 0, False),
    ("gray16", 2053, 1027, 16, 0, 0, False),
    ("rgba16", 821, 679, 16, 6, 0, False),
    ("adam7", 1777, 815, 8, 2, 1, False),
    ("palette", 2049, 2051, 8, 3, 0, False),
    ("apng1", 1403, 1013, 8, 2, 0, True),
]


def make(name, w, h, depth, color, interlace, animation):
    rng = random.Random(name)
    channels = {0: 1, 2: 3, 3: 1, 6: 4}[color]
    size = channels * depth // 8
    payload = bytearray()
    for _, _, _, _, pw, ph in pairs(w, h, interlace):
        stride = pw * size
        band = rng.randbytes(stride)
        for j in range(ph):
            if j % 7 == 0:
                band = rng.randbytes(stride)
            raw = bytearray(band)
            if color == 6:
                start = (channels - 1) * depth // 8
                for k in range(depth // 8):
                    raw[start+k::size] = bytes((p+j) % 37 if p % 5 else 0 for p in range(pw))
            raw[:stride//6] = rng.randbytes(stride // 6)
            payload.append(0)
            payload.extend(raw)
    require(4 * 2**20 < len(payload) < 5 * 2**20, "payload length")
    ihdr = chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, depth, color, 0, 0, interlace))
    result = b"\x89PNG\r\n\x1a\n" + ihdr
    if color == 3:
        result += chunk(b"PLTE", bytes(range(256)) * 3) + chunk(b"tRNS", bytes(range(256)))
    if animation:
        result += chunk(b"acTL", struct.pack(">II", 1, 3))
        result += chunk(b"fcTL", struct.pack(">IIIIIHHBB", 0, w, h, 0, 0, 1, 10, 0, 0))
    result += chunk(b"tEXt", b"Comment\x00edge cases")
    data = zlib.compress(payload, 1)
    result += b"".join(chunk(b"IDAT", data[i:i+97777]) for i in range(0, len(data), 97777))
    return result + chunk(b"IEND", b"")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="Parent for a new layout subdirectory")
    opts = parser.parse_args()
    expected = {r["file"]: r["input_sha256"] for r in read(HERE / "regression.csv")
                if r["group"] == "layout"}
    folder = opts.directory / "layout"
    folder.mkdir(parents=True, exist_ok=False)
    for layout in LAYOUTS:
        path = folder / (layout[0] + ".png")
        data = make(*layout)
        require(hashlib.sha256(data).hexdigest() == expected[path.name],
                f"Different {path.name} bytes. Check Python and zlib versions.")
        with path.open("xb") as f:
            f.write(data)
        print(path.name, len(data))
