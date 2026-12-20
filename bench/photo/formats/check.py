"""Verify the bounded DEFLATE path on seven generated fixtures, independently of Rust."""

import argparse
import csv
import hashlib
import io
import itertools
import json
import subprocess
import time
import zipfile
import zlib
from pathlib import Path
from struct import pack, unpack_from

W, H = 128, 64
FLOWER = "0050fdbb8a635b39c86915a4810ec9ff4eba014d09c48daf45a4d2fde414353e"
FLOWER_RGB = "f531da0c83803f91c0bbe0bf4a916d0c8745fc6c0e6e2a893bd172551e177898"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def require(ok, message):
    if not ok:
        raise ValueError(message)


def pixels(photo):
    if photo is not None:
        from PIL import Image

        data = photo.read_bytes()
        require(sha(data) == FLOWER, "Expected TF Flowers tulip 13176521023")
        image = Image.open(io.BytesIO(data)).convert("RGB")
        require(sha(image.tobytes()) == FLOWER_RGB, "Different JPEG decoding")
        return image.crop((15, 88, 15 + W, 88 + H)).tobytes()

    # Fixed, nonuniform gradients with deterministic low-amplitude sensor noise.
    state = 0xC0FFEE
    raster = bytearray()
    for y in range(H):
        for x in range(W):
            state = (1664525 * state + 1013904223) & 0xFFFFFFFF
            for i, v in enumerate((x + y, 2 * y + x // 2, x ^ y)):
                raster.append(v + ((state >> (8 * i)) & 15))
    return bytes(raster)


def inflate(blob, size, raw=False):
    decoder = zlib.decompressobj(-15 if raw else 15)
    data = decoder.decompress(blob, size + 1)
    require(
        decoder.eof
        and not decoder.unused_data
        and not decoder.unconsumed_tail
        and len(data) == size,
        "Incomplete stream, trailing data or unexpected size",
    )
    return data


def tiff(rgb, *, level=0, height=H):
    require(len(rgb) == W * height * 3, "Unexpected TIFF raster size")

    # Single RGB strip first, one directory, rational resolutions, descriptive tag.
    def build(payload, predictor):
        pos = 8 + len(payload) + len(payload) % 2
        fields = [
            (256, 4, 1, W),
            (257, 4, 1, height),
            (258, 3, 3, pack("<3H", 8, 8, 8)),
            (259, 3, 1, 8),
            (262, 3, 1, 2),
            (270, 2, 10, b"PixMinima\0"),
            (273, 4, 1, 8),
            (277, 3, 1, 3),
            (278, 4, 1, height),
            (279, 4, 1, len(payload)),
            (282, 5, 1, pack("<II", 72, 1)),
            (283, 5, 1, pack("<II", 72, 1)),
            (284, 3, 1, 1),
            (296, 3, 1, 2),
            (317, 3, 1, predictor),
        ]
        directory = bytearray(pack("<H", len(fields)))
        extra = bytearray()
        for tag, kind, count, value in fields:
            if isinstance(value, bytes):
                extra_offset = pos + 6 + 12 * len(fields) + len(extra)
                extra.extend(value)
                value = extra_offset
            directory.extend(pack("<HHII", tag, kind, count, value))
        return (
            b"II*\0"
            + pack("<I", pos)
            + payload
            + bytes(len(payload) % 2)
            + directory
            + bytes(4)
            + extra
        )

    def verify(data):
        pos = unpack_from("<I", data, 4)[0]
        count = unpack_from("<H", data, pos)[0]
        fields = {
            tag: val
            for tag, _, _, val in (
                unpack_from("<HHII", data, pos + 2 + i * 12) for i in range(count)
            )
        }
        pred = fields[317]
        payload = data[8 : 8 + fields[279]]
        require(
            pred in (1, 2) and build(payload, pred) == data, "Unexpected TIFF directory"
        )
        decoded = bytearray(inflate(payload, len(rgb)))
        if pred == 2:
            for start in range(0, len(rgb), W * 3):
                for i in range(start + 3, start + W * 3):
                    decoded[i] = (decoded[i] + decoded[i - 3]) & 255
        require(decoded == rgb, "TIFF RGB samples changed")

    return build(zlib.compress(rgb, level), 1), [len(rgb)], verify


def photoshop(rgb, large, *, level=0):
    require(len(rgb) == W * H * 3, "Unexpected Photoshop raster size")
    version, depth = (2, 16) if large else (1, 8)
    planes = b"".join(rgb[k::3] for k in range(3))
    # Preserve nontrivial low bytes as well as each sample's high byte.
    raw = (
        b"".join(bytes((v, (v * 53 + i) & 255)) for i, v in enumerate(planes))
        if large
        else planes
    )
    resource = (
        b"8BIM"
        + pack(">H2xI", 1005, 16)
        + pack(">IHHIHH", 72 << 16, 1, 1, 72 << 16, 1, 1)
    )
    header = (
        pack(">4sH6xHIIHH", b"8BPS", version, 3, H, W, depth, 3)
        + pack(">II", 0, len(resource))
        + resource
        + bytes(8 if large else 4)
    )
    prefix = header + pack(">H", 2)  # Existing ZIP composite, no layer or mask section.

    def verify(data):
        require(data.startswith(prefix), "Photoshop prefix or ZIP method changed")
        require(
            inflate(data[len(prefix) :], len(raw)) == raw, "Photoshop composite changed"
        )

    return prefix + zlib.compress(raw, level), [len(raw)], verify


def exr(rgb):
    # ZIP blocks of 16 rows, each with B,G,R as HALF and Z as FLOAT.
    def attr(name, kind, data):
        return name + b"\0" + kind + b"\0" + pack("<I", len(data)) + data

    channels = (
        b"".join(
            bytes([key, 0]) + pack("<I4xII", 2 if key == ord("Z") else 1, 1, 1)
            for key in b"BGRZ"
        )
        + b"\0"
    )
    box = pack("<iiii", 0, 0, W - 1, H - 1)
    header = (
        pack("<II", 20000630, 2)
        + attr(b"channels", b"chlist", channels)
        + attr(b"compression", b"compression", b"\3")
        + attr(b"dataWindow", b"box2i", box)
        + attr(b"displayWindow", b"box2i", box)
        + attr(b"lineOrder", b"lineOrder", b"\0")
        + attr(b"pixelAspectRatio", b"float", pack("<f", 1.0))
        + attr(b"screenWindowCenter", b"v2f", bytes(8))
        + attr(b"screenWindowWidth", b"float", pack("<f", 1.0))
        + attr(b"comments", b"string", b"PixMinima ZIP16")
        + b"\0"
    )
    chunks = []
    raw_blocks = []
    for y in range(0, H, 16):
        raw = bytearray()
        for row in range(y, y + 16):
            line = rgb[row * W * 3 : (row + 1) * W * 3]
            for c in (2, 1, 0):
                raw.extend(pack(f"<{W}e", *(v / 255 for v in line[c::3])))
            # Negative zero, distinct NaN payloads, and regular depth samples.
            raw.extend(pack("<II", 0x80000000, 0x7FC00001 + row))
            raw.extend(pack(f"<{W - 2}f", *(row + v / 64 for v in line[6::3])))
        raw_blocks.append(bytes(raw))
        ordered = raw[::2] + raw[1::2]
        delta = ordered[:1] + bytes(
            (b - a + 128) & 255 for a, b in itertools.pairwise(ordered)
        )
        payload = zlib.compress(delta, 1)
        require(len(payload) < len(raw), "Expected actual ZIP, no raw fallback")
        chunks.append(pack("<ii", y, len(payload)) + payload)

    def verify(data):
        require(data.startswith(header), "EXR attributes changed")
        pos = len(header) + 8 * len(raw_blocks)
        for i, raw in enumerate(raw_blocks):
            offset = unpack_from("<Q", data, len(header) + 8 * i)[0]
            y, size = unpack_from("<ii", data, pos)
            require(
                offset == pos and y == 16 * i and 0 < size < len(raw), "EXR chunk table"
            )
            pos += 8
            samples = bytearray(inflate(data[pos : pos + size], len(raw)))
            for j in range(1, len(samples)):
                samples[j] = (samples[j] + samples[j - 1] - 128) & 255
            half = len(samples) // 2
            require(
                samples[:half] == raw[::2] and samples[half:] == raw[1::2],
                "EXR sample bit pattern changed",
            )
            pos += size
        require(pos == len(data), "EXR trailer")

    pos = len(header) + 8 * len(chunks)
    offsets = bytearray()
    for chunk in chunks:
        offsets.extend(pack("<Q", pos))
        pos += len(chunk)
    return header + offsets + b"".join(chunks), list(map(len, raw_blocks)), verify


def svgz(rgb):
    xml = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}">']
    for y in range(0, H, 4):
        for x in range(0, W, 8):
            pos = (y * W + x) * 3
            color = rgb[pos : pos + 3].hex()
            xml.append(f'<rect x="{x}" y="{y}" width="8" height="4" fill="#{color}"/>')
    document = ("\n".join(xml) + "\n</svg>").encode()
    header = b"\x1f\x8b\x08\x18\0\0\0\0\0\xffscene.svg\0PixMinima\0"
    tail = pack("<II", zlib.crc32(document), len(document))

    def verify(data):
        require(
            data.startswith(header) and data.endswith(tail),
            "SVGZ header, CRC or length",
        )
        require(
            inflate(data[len(header) : -8], len(document), raw=True) == document,
            "SVG XML changed",
        )

    return header + zlib.compress(document, 0)[2:-4] + tail, [len(document)], verify


def png(rgb):
    def chunk(tag, data):
        return pack(">I", len(data)) + tag + data + pack(">I", zlib.crc32(tag + data))

    stride = W * 3
    rows = b"".join(b"\0" + rgb[i : i + stride] for i in range(0, len(rgb), stride))
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", pack(">IIBBBBB", W, H, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(rows, 0))
        + chunk(b"IEND", b"")
    )


def archive(rgb, krita):
    image = png(rgb)
    if krita:
        # A ZIP-layer fixture only. No native Krita tiles are generated.
        entries = [
            ("mimetype", b"application/x-krita"),
            ("maindoc.xml", b"<DOC/>"),
            ("mergedimage.png", image),
            ("preview.png", image),
        ]
        target = "mergedimage.png"
    else:
        tree = (
            f'<image w="{W}" h="{H}" version="0.0.3"><stack>'
            '<layer name="RGB" src="data/layer.png"/></stack></image>'
        ).encode()
        entries = [
            ("mimetype", b"image/openraster"),
            ("stack.xml", tree),
            ("data/layer.png", image),
            ("mergedimage.png", image),
            ("Thumbnails/thumbnail.png", image),
        ]
        target = "data/layer.png"

    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w") as archive_file:
        archive_file.comment = b"PixMinima fixture"
        for name, body in entries:
            item = zipfile.ZipInfo(name, (2026, 1, 2, 3, 4, 6))
            item.create_system = 3
            item.external_attr = 0o100644 << 16
            item.comment = b"fixed member"
            method = zipfile.ZIP_DEFLATED if name == target else zipfile.ZIP_STORED
            archive_file.writestr(item, body, compress_type=method, compresslevel=0)
    original = buf.getvalue()
    with zipfile.ZipFile(io.BytesIO(original)) as archive_file:
        headers = {
            entry.filename: original[
                entry.header_offset : entry.header_offset + 30 + len(entry.filename)
            ]
            for entry in archive_file.infolist()
        }

    def verify(data):
        with zipfile.ZipFile(io.BytesIO(data)) as archive_file:
            require(
                archive_file.comment == b"PixMinima fixture"
                and archive_file.namelist() == [name for name, _ in entries],
                "ZIP directory",
            )
            pos = 0
            for name, body in entries:
                entry = archive_file.getinfo(name)
                method = 8 if name == target else 0
                size = entry.compress_size
                require(
                    entry.header_offset == pos
                    and entry.compress_type == method
                    and entry.file_size == len(body)
                    and entry.create_system == 3
                    and entry.date_time == (2026, 1, 2, 3, 4, 6)
                    and entry.external_attr == 0o100644 << 16
                    and entry.flag_bits == 0
                    and not entry.extra
                    and entry.comment == b"fixed member"
                    and archive_file.read(entry) == body,
                    f"ZIP member {name}",
                )
                expected = headers[name]
                require(
                    data.startswith(
                        expected[:18] + pack("<I", size) + expected[22:], pos
                    ),
                    f"ZIP local fields {name}",
                )
                pos += len(expected)
                if method == 8:
                    require(
                        inflate(data[pos : pos + size], len(body), raw=True) == body,
                        "ZIP payload",
                    )
                else:
                    require(size == len(body), f"ZIP stored size {name}")
                pos += size
            require(
                pos == archive_file.start_dir and data.endswith(archive_file.comment),
                "ZIP offsets",
            )

    return original, [len(image)], verify


def run(args):
    cli = args.cli.resolve(strict=True)
    version = subprocess.check_output([cli, "--version"], text=True).strip()
    cli_hash = sha(cli.read_bytes())
    print(version, cli_hash)
    rgb = pixels(args.photo)
    cases = {
        "TIFF": tiff(rgb),
        "PSD": photoshop(rgb, False),
        "PSB": photoshop(rgb, True),
        "EXR": exr(rgb),
        "SVGZ": svgz(rgb),
        "ORA": archive(rgb, False),
        "KRA": archive(rgb, True),
    }
    reference = {}
    if args.baseline:
        with args.baseline.open(newline="") as stream:
            rows = list(csv.DictReader(stream))
        reference = {row["format"]: row for row in rows}
        require(
            len(rows) == len(cases) and reference.keys() == cases.keys(),
            "Baseline cases",
        )
    args.directory.mkdir(parents=True, exist_ok=False)
    rows = []
    for fmt, (source, blocks, verify) in cases.items():
        name = "fixture." + fmt.lower()
        src, dst = args.directory / name, args.directory / ("out-" + name)
        require(all(6144 < n < 1048576 for n in blocks), "Unexpected block length")
        verify(source)
        previous = reference.get(fmt)
        if previous:
            require(
                previous["input_sha256"] == sha(source), f"{fmt} baseline input differs"
            )
        src.write_bytes(source)
        start = time.perf_counter()
        raw = subprocess.check_output(
            [cli, "--compute", "cpu", "--maximum", "--json", "--output", dst, src],
            text=True,
            timeout=120,
        )
        elapsed = time.perf_counter() - start
        report = json.loads(raw)
        output = dst.read_bytes()
        require(src.read_bytes() == source, "Original modified")
        require(
            report["format"] == fmt
            and report["lossy_used"] is False
            and report["before"] == len(source)
            and report["after"] == len(output)
            and report["saved"] == len(source) - len(output)
            and 0 < len(output) < len(source),
            f"{fmt} skipped or invalid report",
        )
        verify(output)
        delta = int(previous["after"]) - len(output) if previous else None
        rows.append(
            {
                "format": fmt,
                "version": version,
                "cli_sha256": cli_hash,
                "rgb_sha256": sha(rgb),
                "blocks": len(blocks),
                "block_bytes": blocks[0],
                "before": len(source),
                "after": len(output),
                "saved_vs_baseline": delta,
                "wall_s": round(elapsed, 6),
                "input_sha256": sha(source),
                "output_sha256": sha(output),
            }
        )
        print(
            fmt,
            len(source),
            "->",
            len(output),
            "validated",
            f"({delta:+} vs baseline)" if previous else "",
        )
    with (args.directory / "results.csv").open("x", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    if reference and any(r["saved_vs_baseline"] < 0 for r in rows):
        raise SystemExit("At least one result is larger than the baseline")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    parser.add_argument("directory", type=Path, help="New work directory")
    parser.add_argument("--photo", type=Path, help="TF Flowers tulip 13176521023 JPEG")
    parser.add_argument(
        "--baseline", type=Path, help="Compare prior results.csv for the same inputs"
    )
    run(parser.parse_args())
