"""Measure the two large JPEG fixtures with an ABBA schedule, or audit a completed run."""
import argparse
import csv
from pathlib import Path
import shutil
import statistics
import subprocess
import sys

from PIL import Image
from build import SOURCES, digest, fetch

ORDER = ("v015-a", "v016-a", "v016-b", "v015-b")
PHOTOS = {"eiffel": "png-paris", "alpes": "jpeg-alpes"}


def prepare(root, cache):
    cache.mkdir(parents=True, exist_ok=True)
    with SOURCES.open(newline="", encoding="utf-8") as f:
        manifest = {row["group"]: row for row in csv.DictReader(f)}
    for name, group in PHOTOS.items():
        dest = root / "inputs" / name / (name + ".jpg")
        dest.parent.mkdir(parents=True, exist_ok=False)
        source = fetch(cache, manifest[group])
        if name == "eiffel":
            shutil.copyfile(source, dest)
        else:
            with Image.open(source) as image:
                resized = image.convert("RGB").resize((8000, 3594), Image.Resampling.LANCZOS)
                resized.save(dest, quality=91, subsampling=2, optimize=False)


def read(root, name):
    with (root / "runs" / (name + ".csv")).open(newline="", encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    keyed = {(r["serie"], r["lot"]): r for r in rows}
    if list(keyed) != [(s, k) for s in ORDER for k in PHOTOS] or len(rows) != len(keyed):
        raise ValueError(f"Unexpected run order or group count in {name}")
    if any((r["effort"], r["profil"], r["cas"]) != ("maximum", "cpu", "LOT") for r in rows):
        raise ValueError("Mixed settings")
    return keyed


def report(root):
    files, timing, cpu = (read(root, name) for name in ("fichiers", "temps", "usage"))
    results = []
    hashes, binaries = {}, {}
    for (run, name), row in files.items():
        key = (run, name)
        t, usage = timing[key], cpu[key]
        source = root / "inputs" / name / (name + ".jpg")
        target = root / "runs" / run / name / source.name
        version = run[:4]
        if (row["fichier"] != source.name or digest(source) != row["sha_initial"]
                or digest(target) != row["sha_final"] or source.stat().st_size != int(row["initial"])
                or target.stat().st_size != int(row["final"]) or t["octets"] != row["final"]
                or row["controle"] != "verified-smaller" or int(row["initial"]) <= int(row["final"])):
            raise ValueError(f"Failed verification on {key}")
        if (hashes.setdefault((version, name), row["sha_final"]) != row["sha_final"]
                or binaries.setdefault(version, t["sha_exe"]) != t["sha_exe"]):
            raise ValueError(f"Non-reproducible result on {key}")
        results.append(dict(run=run, group=name, original=row["initial"], size=row["final"],
                            wall_s=t["secondes"], cpu_s=round(float(usage["utilisateur"]) +
                            float(usage["systeme"]), 6), input_sha256=row["sha_initial"],
                            output_sha256=row["sha_final"], exe_sha256=t["sha_exe"]))
    for name in PHOTOS:
        a, b = ([r for r in results if r["group"] == name and r["run"].startswith(v)]
                for v in ("v015", "v016"))
        print(name, int(a[0]["size"]) - int(b[0]["size"]), "extra bytes saved")
        for field in ("wall_s", "cpu_s"):
            before, after = (statistics.mean(float(r[field]) for r in part) for part in (a, b))
            print(field, round(before, 3), round(after, 3), "speedup", round(before / after, 3))
    with (root / "large-jpeg.csv").open("x", encoding="utf-8", newline="") as f:
        table = csv.DictWriter(f, fieldnames=results[0], lineterminator="\n")
        table.writeheader()
        table.writerows(results)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("--cache", type=Path)
    p.add_argument("--binaries", type=Path, nargs=2, metavar=("PIX015", "PIX016"))
    args = p.parse_args()
    if args.binaries:
        prepare(args.root, args.cache or args.root / "source")
        measure = Path(__file__).resolve().parents[2] / "selection" / "measure.py"
        for run in ORDER:
            exe = args.binaries[0 if run.startswith("v015") else 1]
            subprocess.run([sys.executable, "-B", measure, exe, args.root / "runs", run,
                            *(args.root / "inputs" / name for name in PHOTOS)], check=True)
    report(args.root)
