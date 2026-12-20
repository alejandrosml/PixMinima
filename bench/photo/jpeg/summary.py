#!/usr/bin/env python3
"""Check published AB/BA observations and tabulate paired means."""
import argparse
import csv
from collections import defaultdict
from pathlib import Path
from statistics import mean

ENGINES = ("0.1.5", "candidate")


def summarize(paths):
    rows = defaultdict(lambda: defaultdict(list))
    for path in paths:
        with path.open(newline="") as src:
            for row in csv.DictReader(src):
                if row["engine"] not in ENGINES or row["markers_equal"] != "True":
                    raise ValueError(f"{path}: unexpected engine or metadata mismatch")
                rows[row["photo"]][row["engine"]].append(row)
    if not rows:
        raise ValueError("No observations")
    for photo, readings in rows.items():
        old, new = (readings[engine] for engine in ENGINES)
        if not old or [r["round"] for r in old] != [r["round"] for r in new]:
            raise ValueError(f"{photo}: no paired samples")
        for field in ("width", "height", "initial", "sha_source", "canonical_jpeg", "rgba64be"):
            if len({r[field] for r in old + new}) != 1:
                raise ValueError(f"{photo}: changed {field}")
        for sample in (old, new):
            if len({(r["sha_output"], r["final"]) for r in sample}) != 1:
                raise ValueError(f"{photo}: unstable output")
        a, b = int(old[0]["final"]), int(new[0]["final"])
        if b > a or a > int(old[0]["initial"]):
            raise ValueError(f"{photo}: size regression")
        cpu = [mean(float(r["cpu_s"]) for r in sample) for sample in (old, new)]
        rss = [max(int(r["max_rss_bytes"]) for r in sample) / 2**20 for sample in (old, new)]
        size = int(old[0]["width"]) * int(old[0]["height"]) / 1e6
        print(f"| {photo} | {size:.2f} | {a} | {b} | {b-a} | "
              f"{cpu[0]:.3f} | {cpu[1]:.3f} | {cpu[0] / cpu[1]:.2f}× | "
              f"{rss[0]:.1f} → {rss[1]:.1f} | {len(old)} |")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path, nargs="+")
    summarize(parser.parse_args().csv)
