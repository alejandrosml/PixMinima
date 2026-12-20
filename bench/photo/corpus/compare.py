"""Join per-image CPU Maximum logs from bench/selection/measure.py."""

import argparse
import csv
import math
from pathlib import Path


def select(root, filename, series, groups):
    rows = {}
    with (root / filename).open(encoding="utf-8", newline="") as stream:
        for record in csv.DictReader(stream):
            group = record["lot"]
            if record["serie"] != series or group not in groups:
                continue
            if (
                group in rows
                or record["cas"] != "LOT"
                or record["profil"] != "cpu"
                or record["effort"] != "maximum"
            ):
                raise ValueError(
                    f"{filename}: duplicate or incompatible run for {group}"
                )
            rows[group] = record
    if groups - rows.keys():
        raise ValueError(
            f"{filename}: missing {series} groups {sorted(groups - rows.keys())}"
        )
    return rows


def read_run(root, series, sources, strict):
    groups = set(sources)
    files = select(root, "fichiers.csv", series, groups)
    durations = select(root, "temps.csv", series, groups)
    usage = select(root, "usage.csv", series, groups)
    if len({d["sha_exe"] for d in durations.values()}) != 1:
        raise ValueError(f"Different executables for {series}")
    for group, row in files.items():
        src = sources[group]
        if row["fichier"] != src["file"] or (
            (strict or src["recipe"] == "copy")
            and row["sha_initial"] != src["input_sha256"]
        ):
            raise ValueError(f"{group}: unexpected input")
        a, b = int(row["initial"]), int(row["final"])
        same = row["sha_initial"] == row["sha_final"]
        if not (
            (same and 0 < a == b and row["controle"] == "identical")
            or (not same and 0 < b < a and row["controle"] == "verified-smaller")
        ):
            raise ValueError(f"{group}: missing fidelity check")
        if int(durations[group]["octets"]) != b:
            raise ValueError(f"{group}: recorded size differs")
        row["seconds"] = float(durations[group]["secondes"])
        row["cpu_seconds"] = float(usage[group]["utilisateur"]) + float(
            usage[group]["systeme"]
        )
        if any(
            not math.isfinite(row[key]) or row[key] <= 0
            for key in ("seconds", "cpu_seconds")
        ):
            raise ValueError(f"{group}: invalid time")
        row["executable_sha256"] = durations[group]["sha_exe"]
    return files


def compare(args):
    with (
        Path(__file__).with_name("sources.csv").open(newline="", encoding="utf-8") as f
    ):
        sources = {s["group"]: s for s in csv.DictReader(f)}
    if args.groups:
        sources = {g: sources[g] for g in args.groups}
    old = read_run(args.reference, args.before, sources, args.strict)
    new = read_run(args.current, args.after, sources, args.strict)
    results = []
    for group, source in sources.items():
        a, b = old[group], new[group]
        if a["sha_initial"] != b["sha_initial"] or a["initial"] != b["initial"]:
            raise ValueError(f"{group}: input differs between runs")
        result = {
            "group": group,
            "file": source["file"],
            "pixels": int(source["width"]) * int(source["height"]),
            "original": int(a["initial"]),
            "v015": int(a["final"]),
            "v016": int(b["final"]),
            "saved": int(a["final"]) - int(b["final"]),
            "wall_speedup": round(a["seconds"] / b["seconds"], 4),
            "cpu_speedup": round(a["cpu_seconds"] / b["cpu_seconds"], 4),
            "initial_sha256": a["sha_initial"],
        }
        for label, row in (("v015", a), ("v016", b)):
            result[label + "_wall_s"] = row["seconds"]
            result[label + "_cpu_s"] = round(row["cpu_seconds"], 6)
            result[label + "_status"] = row["controle"]
            result[label + "_sha256"] = row["sha_final"]
            result[label + "_exe"] = row["executable_sha256"]
        results.append(result)
    with args.output.open("x", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(
            stream, fieldnames=results[0].keys(), lineterminator="\n"
        )
        writer.writeheader()
        writer.writerows(results)
    for result in results:
        print(
            result["file"],
            result["saved"],
            "bytes saved, wall speedup",
            result["wall_speedup"],
        )
    print(len(results), "photos,", sum(row["saved"] for row in results), "bytes saved")
    if any(row["saved"] < 0 for row in results):
        raise SystemExit("Some outputs grew. Inspect the CSV.")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("reference", type=Path)
    p.add_argument("current", type=Path)
    p.add_argument("output", type=Path, help="New CSV path")
    p.add_argument("--before", default="ref015")
    p.add_argument("--after", default="final016")
    p.add_argument(
        "--groups", nargs="+", help="Require these groups instead of all eleven"
    )
    p.add_argument(
        "--strict", action="store_true", help="Require exact reference input hashes"
    )
    compare(p.parse_args())
