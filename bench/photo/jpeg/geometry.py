#!/usr/bin/env python3
"""Exercise JPEG geometry, progressive scans and restart markers with cjpeg."""
import argparse
from pathlib import Path
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dest", type=Path)
    args = parser.parse_args()
    args.dest.mkdir(parents=True, exist_ok=False)
    cases = [(7, 7, 25), (33, 16, 82), (111, 75, 100), (128, 95, 92), (173, 217, 55)]
    for index, (width, height, quality) in enumerate(cases):
        pixels = bytes(
            (x * 13 + y * 7 + (x ^ y) * (3 + index) * c + 19 * c) & 255
            for y in range(height) for x in range(width) for c in range(3)
        )
        pixmap = f"P6\n{width} {height}\n255\n".encode() + pixels
        for k, sub in enumerate(["grayscale", "1x1", "2x1", "2x2"]):
            flags = ["-grayscale"] if k == 0 else ["-sample", sub + ",1x1,1x1"]
            if (index + k) % 2:
                flags += ["-progressive"]
            if index >= 2:
                flags += ["-restart", "2B"]
            result = subprocess.check_output(
                ["cjpeg", "-quality", str(quality), *flags], input=pixmap
            )
            (args.dest / f"{width}x{height}-{sub}.jpg").write_bytes(result)


if __name__ == "__main__":
    main()
