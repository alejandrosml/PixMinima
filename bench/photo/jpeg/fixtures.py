#!/usr/bin/env python3
"""Build a JPEG-only lab corpus in a fresh directory, without modifying the originals."""
import argparse
import hashlib
from pathlib import Path
import subprocess

ORIGINALS = ["Tour_Eiffel_Wikimedia_Commons", "Golde33443", "Hopetoun_falls", "Cat03"]


def test_copy(data):
    # The two named test photos contain an APP13 Photoshop resource block.
    # Exclude only that one marker in a separate fixture. Do not normalize
    # or decode the picture, change EXIF, ICC or XMP, or touch the source.
    pos, removed = 2, []
    result = bytearray(data[:2])
    while data[pos:pos + 2] != b"\xff\xda":
        if data[pos] != 255 or pos + 4 > len(data):
            raise ValueError("unexpected marker")
        end = pos + 2 + int.from_bytes(data[pos + 2:pos + 4], "big")
        if end <= pos + 3 or end > len(data):
            raise ValueError("invalid marker size")
        if data[pos + 1] == 0xed:
            removed.append(data[pos:end])
        else:
            result.extend(data[pos:end])
        pos = end
    if len(removed) != 1 or not removed[0][4:].startswith(b"Photoshop 3.0\0"):
        raise ValueError("unexpected APP13 in designated sample")
    result.extend(data[pos:])
    return bytes(result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("originals", type=Path)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    expected = {name: digest for digest, name in (
        row.split() for row in Path(__file__).with_name("inputs.sha256").read_text().splitlines()
    )}
    args.directory.mkdir(parents=True, exist_ok=False)
    for name in ORIGINALS:
        path = args.originals / (name + ".jpg")
        source = path.read_bytes()
        if hashlib.sha256(source).hexdigest() != expected[path.name]:
            raise ValueError(f"{path.name}: unexpected original")
        (args.directory / path.name).write_bytes(source)
        if name in ("Hopetoun_falls", "Cat03"):
            (args.directory / f"{name}-test.jpg").write_bytes(test_copy(source))
        elif name == "Tour_Eiffel_Wikimedia_Commons":
            (args.directory / "Eiffel-progressive-test.jpg").write_bytes(subprocess.check_output(
                ["jpegtran", "-copy", "all", "-optimize", "-progressive", str(path)]))
    for file in sorted(args.directory.glob("*.jpg")):
        digest = hashlib.sha256(file.read_bytes()).hexdigest()
        if digest != expected[file.name]:
            raise ValueError(f"{file.name}: unexpected fixture (check jpegtran version)")
        print(digest, file.name, sep="  ")


if __name__ == "__main__":
    main()
