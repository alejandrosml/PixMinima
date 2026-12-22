"""Check the local Imazen-26 split manifests and optionally fetch the 20 selected SDR files."""

import argparse
import csv
import hashlib
from pathlib import Path
from urllib.parse import urlparse
from urllib.request import urlopen


HERE = Path(__file__).resolve().parent
SPLITS = {
    "train": "b557b5d4a61fecab8b67aa90eee123a9327ab0d317a56be7a8c7b2cf6d8216bf",
    "validate": "48a646d5807107e1b8074ab03ec1c3bd2758110c2483abd6c25368cc7a338fde",
    "test": "2d0eb769f4dc842e000122d2f866275e38cc853ce58cb4f6cc6a2a5c6270d700",
}


def check(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def select(sources):
    """Reconstruct the fixed validation and test draw before touching any PNGs."""
    def pool(split, prefix, low, end):
        return [
            row for row in sources.values()
            if row["split"] == split and row["content_class"].startswith(prefix + "-")
            and row["png_v3_sdr_url"] and low <= int(row["width"]) * int(row["height"]) < end
        ]

    def key(row):
        return hashlib.sha256(("pixminima-017-fixed-" + row["id"]).encode()).digest()

    for prefix in ("1000", "1200", "1400", "1600", "3000", "3300"):
        group, count = ("camera", 2) if prefix.startswith("1") else ("art", 4)
        candidates = sorted(pool("validate", prefix, 5_500_000, 21_000_001), key=key)
        for item in candidates[:count]:
            yield item["id"], "validate", group
    for low, end in [(18, 21), (22, 26), (40, 55)]:
        rows = pool("test", "1400", low * 1_000_000, end * 1_000_000)
        yield min(rows, key=key)["id"], "test", "xl"
    yield "1454", "train", "xl"


def fetch(url, target, row):
    parsed = urlparse(url)
    check(parsed.scheme == "https" and parsed.netloc == "codec-corpus.r2.imazen.org", "host")
    check(parsed.path.startswith("/imazen-26-png-v3/") and parsed.path.endswith(".sdr.png"), "path")
    size = int(row["bytes"])
    check(0 < size <= 100_000_000, "file size")
    with urlopen(url, timeout=180) as response:
        check(response.status == 200 and response.url == url, url)
        data = response.read(size + 1)
    check(len(data) == size and hashlib.sha256(data).hexdigest() == row["sha256"], row["id"])
    # Exclusive creation works on exFAT volumes that lack hard links.
    with target.open("xb") as f:
        f.write(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifests", type=Path)
    parser.add_argument("inputs", type=Path)
    parser.add_argument("--fetch", action="store_true", help="Download missing PNGs from the public corpus")
    args = parser.parse_args()
    sources = {}
    for split, expected in SPLITS.items():
        path = args.manifests / (split + ".tsv")
        check(digest(path) == expected, str(path))
        with path.open(encoding="utf-8", newline="") as f:
            for r in csv.DictReader(f, delimiter="\t"):
                check(r["split"] == split and r["id"] not in sources, r["id"])
                sources[r["id"]] = r
    with (HERE / "inputs.csv").open(encoding="utf-8", newline="") as f:
        rows = list(csv.DictReader(f))
    check(len(rows) == len({r["id"] for r in rows}) == 20, "image count")
    check([(r["id"], r["split"], r["group"]) for r in rows] == list(select(sources)), "draw")
    if args.fetch:
        args.inputs.mkdir(exist_ok=True, parents=True)
    for r in rows:
        item = sources[r["id"]]
        check(item["split"] == r["split"], r["id"])
        check(sorted(int(r[k]) for k in ("width", "height"))
              == sorted(int(item[k]) for k in ("width", "height")), "dimensions")
        target = args.inputs / (r["id"] + ".png")
        if args.fetch and not target.exists():
            print("Fetching", target.name, flush=True)
            fetch(item["png_v3_sdr_url"], target, r)
        check(target.stat().st_size == int(r["bytes"]) and digest(target) == r["sha256"], target.name)
    print("Verified 3 manifests and 20 PNG files")


if __name__ == "__main__":
    main()
