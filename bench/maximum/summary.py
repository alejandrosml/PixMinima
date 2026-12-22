"""Audit CSV completeness and report paired Maximum results. Uses only Python's standard library."""

import argparse
from collections import Counter
import csv
import hashlib
from pathlib import Path
import re
import statistics


HERE = Path(__file__).resolve().parent
OLD, NEW = "0.1.6", "0.1.7"


def read(path):
    with path.open(encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f))


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def energy(rows):
    if all(int(r.get("energy_nj", 0)) > 0 for r in rows):
        return round(sum(int(r["energy_nj"]) for r in rows) / 1e9, 3)
    return None


def totals(rows):
    return dict(
        seconds=sum(int(r["wall_ns"]) for r in rows) / 1e9,
        cpu_seconds=sum(int(r["cpu_us"]) for r in rows) / 1e6,
        peak_mib=max(int(r["rss_bytes"]) for r in rows) / 2**20,
        output_bytes=sum(int(r["size"]) for r in rows),
        energy_j=energy(rows),
    )


def compare(label, pairs):
    a, b = [totals(version) for version in zip(*pairs)]
    ratios = [int(x["wall_ns"]) / int(y["wall_ns"]) for x, y in pairs]
    return dict(
        group=label, files=len(pairs), bytes_out=b["output_bytes"],
        old_s=round(a["seconds"], 3), new_s=round(b["seconds"], 3),
        speedup=round(a["seconds"] / b["seconds"], 4),
        median_ratio=round(statistics.median(ratios), 4),
        faster=sum(x > 1 for x in ratios),
        old_cpu_s=round(a["cpu_seconds"], 3), new_cpu_s=round(b["cpu_seconds"], 3),
        old_peak_mib=round(a["peak_mib"], 1), new_peak_mib=round(b["peak_mib"], 1),
        old_j=a["energy_j"], new_j=b["energy_j"],
    )


def singles(records):
    manifest = read(HERE / "inputs.csv")
    require(len(records) == 2 * len(manifest) == 40, "expected 20 complete pairs")
    bins = {v: {r["binary"] for r in records if r["version"] == v} for v in (OLD, NEW)}
    require(all(len(s) == 1 for s in bins.values()) and bins[OLD] != bins[NEW], "binary hashes")
    require(all(re.fullmatch("[a-f0-9]{64}", next(iter(s))) for s in bins.values()), "binary SHA-256")
    index = {(r["id"], r["version"]): r for r in records}
    require(len(index) == len(records), "duplicate measurement")
    groups = {"camera": [], "art": [], "xl": []}
    first = {k: [] for k in groups}
    added = []
    for i, item in enumerate(manifest):
        k, g = item["id"], item["group"]
        old, new = index[k, OLD], index[k, NEW]
        ordered = records[2*i:2*i+2]
        require(ordered == [old, new] or ordered == [new, old], "pair ordering")
        first[g].append(ordered[0]["version"])
        for r in (old, new):
            require(r["sha256_in"] == item["sha256"] and r["group"] == g, k)
            require(r["split"] == item["split"] and old["rgb_sha256"] == new["rgb_sha256"], k)
            require(all(int(r[key]) > 0 for key in ("wall_ns", "rss_bytes", "cpu_us")), k)
        require(new["status"] == "verified" and re.fullmatch("[a-f0-9]{64}", new["sha256_out"]), k)
        require(re.fullmatch("[a-f0-9]{64}", new["rgb_sha256"]), k)
        require(0 < int(new["size"]) <= int(item["bytes"]), k)
        require((new["size"] == item["bytes"]) == (new["sha256_out"] == item["sha256"]), k)
        large = (int(item["width"]) * 3 + 1) * int(item["height"]) > 128 << 20
        if large:
            require(old["status"] == "frame-limit" and not old["size"] and not old["sha256_out"], k)
            added.append(dict(id=k, split=item["split"], source=int(item["bytes"]),
                              final=int(new["size"]), seconds=round(int(new["wall_ns"]) / 1e9, 3),
                              peak_mib=round(int(new["rss_bytes"]) / 2**20, 1)))
        else:
            require(old["status"] == "verified", k)
            require(old["size"] == new["size"] and old["sha256_out"] == new["sha256_out"], k)
            groups[g].append((old, new))
    for sequence in first.values():
        require(all(a != b for a, b in zip(sequence, sequence[1:])), "expected alternating order")
    require([len(v) for v in groups.values()] == [8, 8, 2] and len(added) == 2, "strata")
    summary = [compare(k, pairs) for k, pairs in groups.items()]
    summary.append(compare("validation", groups["camera"] + groups["art"]))
    summary.append(compare("all-comparable", groups["camera"] + groups["art"] + groups["xl"]))
    return summary, added, {v: next(iter(h)) for v, h in bins.items()}


def mirrored(records, pairs):
    """Compare the second validation run to the first, including its order."""
    first = [r for r in pairs if r["split"] == "validate"]
    require(len(records) == len(first) == 32, "expected 16 repeated pairs")
    fixed = ("id", "group", "split", "version", "binary", "sha256_in",
             "rgb_sha256", "status", "size", "sha256_out")
    repeated = []
    for i, row in enumerate(records):
        # Flip the order within each pair only.
        original = first[i ^ 1]
        require(all(row[k] == original[k] for k in fixed), "order, binary or output changed")
        require(all(int(row[k]) > 0 for k in ("wall_ns", "rss_bytes", "cpu_us")), "counters")
        if i % 2:
            a, b = records[i-1:i+1]
            repeated.append((a, b) if a["version"] == OLD else (b, a))
    return compare("validation-reversed", repeated)


def batches(records, bins, pairs):
    singles_by_id = {r["id"]: int(r["size"]) for r in pairs if r["version"] == NEW}
    members = {g: [r["id"] for r in pairs if r["group"] == g and r["version"] == NEW]
               for g in ("camera", "art")}
    members["mixed"] = ["1043", "3005", "1519", "1547"]
    require(records, "no batch records")
    index = {(r["group"], r["run"], r["version"]): r for r in records}
    require(len(index) == len(records), "duplicate batch")
    grouped = {}
    for g, ids in members.items():
        count = len(ids)
        orders = []
        runs = sorted({r["run"] for r in records if r["group"] == g}, key=int)
        if not runs:
            continue
        require(list(map(int, runs)) == list(range(1, len(runs) + 1)), "batch sequence")
        grouped[g] = []
        for n in runs:
            a, b = index[g, n, OLD], index[g, n, NEW]
            require(abs(records.index(a) - records.index(b)) == 1, "batch pair order")
            orders.append(records.index(a) < records.index(b))
            for r in (a, b):
                require(r["binary"] == bins[r["version"]] and int(r["files"]) == count, g)
                require(0 < int(r["first_ns"]) <= int(r["wall_ns"]), g)
                require(r["first_file"] in {i + ".png" for i in ids}, "first output")
                require(int(r["bytes_out"]) == sum(singles_by_id[i] for i in ids), "batch bytes")
                require(int(r["cpu_us"]) > 0 and int(r["rss_bytes"]) > 0, "batch counters")
            grouped[g].append((a, b))
        require(all(a != b for a, b in zip(orders, orders[1:])), "expected mirrored batch order")
    require(2 * sum(map(len, grouped.values())) == len(records), "unknown batches")
    for g, pairs in grouped.items():
        old, new = zip(*pairs)
        def mean(rows, key):
            return statistics.mean(int(r[key]) for r in rows) / 1e9
        yield dict(group=g, rounds=len(pairs), files=int(old[0]["files"]),
                   old_total_j=energy(old), new_total_j=energy(new),
                   old_first_s=round(mean(old, "first_ns"), 3), new_first_s=round(mean(new, "first_ns"), 3),
                   old_s=round(mean(old, "wall_ns"), 3), new_s=round(mean(new, "wall_ns"), 3),
                   speedup=round(mean(old, "wall_ns") / mean(new, "wall_ns"), 4),
                   old_peak_mib=round(max(int(x["rss_bytes"]) for x in old) / 2**20, 1),
                   new_peak_mib=round(max(int(x["rss_bytes"]) for x in new) / 2**20, 1))


def regression(records, bins, reference=None):
    path = HERE / "regression.csv"
    manifest = read(path)
    require(len(manifest) == len({r["input_sha256"] for r in manifest}) == 1571, "regression set")
    require(Counter(r["suite"] for r in manifest) == dict(
        legacy=1500, commons=13, large=38, crafted=6, formats=14), "regression suites")
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    groups = {(r["suite"], r["group"]): [] for r in manifest}
    for r in manifest:
        groups[r["suite"], r["group"]].append(r)
    require(len(records) == len(groups), "incomplete regression report")
    if reference is not None:
        require(len(reference) == len(records), "incomplete reference report")
        for old, new in zip(reference, records):
            require(old["version"] == "PixMinima " + OLD and old["binary"] == bins[OLD],
                    "reference binary")
            for key in ("manifest", "suite", "group", "files", "source", "output", "equal",
                        "reduced", "formats"):
                require(old[key] == new[key], f"reference mismatch in {key}")
    formats = set()
    for r in records:
        require(r["version"] == "PixMinima " + NEW and r["binary"] == bins[NEW], "regression binary")
        require(r["manifest"] == digest, "regression input list")
        key = (r["suite"], r["group"])
        require(key in groups, "duplicate or unknown regression group")
        rows = groups.pop(key)
        require(int(r["equal"]) == len(rows) == int(r["files"]), "regression count")
        require(int(r["source"]) == sum(int(m["source_bytes"]) for m in rows), "regression inputs")
        require(0 < int(r["output"]) <= int(r["source"]), "regression outputs")
        require(int(r["reduced"]) == sum(m["input_sha256"] != m["v016_sha256"] for m in rows),
                "regression improvements")
        formats.update(r["formats"].split("|"))
    return dict(files=len(manifest), formats=sorted(formats), groups=len(records),
                reduced=sum(int(r["reduced"]) for r in records),
                input_bytes=sum(int(r["source"]) for r in records),
                output_bytes=sum(int(r["output"]) for r in records))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pairs", type=Path, nargs="?", default=HERE / "results.csv")
    parser.add_argument("--repeat", type=Path)
    parser.add_argument("--batches", type=Path)
    parser.add_argument("--regression", type=Path)
    parser.add_argument("--reference", type=Path, help="Optional previous-release replay CSV")
    args = parser.parse_args()
    if args.reference and not args.regression:
        parser.error("--reference requires --regression")
    records = read(args.pairs)
    groups, added, binaries = singles(records)
    for row in groups + added:
        print(row)
    if args.repeat:
        print(mirrored(read(args.repeat), records))
    if args.batches:
        for row in batches(read(args.batches), binaries, records):
            print(row)
    if args.regression:
        old = read(args.reference) if args.reference else None
        print(regression(read(args.regression), binaries, old))
