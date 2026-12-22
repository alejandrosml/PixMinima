"""Run paired Maximum batches against the previously verified single-file report."""

import argparse
import json
from pathlib import Path
import sys
import tempfile

from compare import HERE, checkpoint, measure, now, read, require, sha


def run_batch(binary, items, parent, probe=None):
    with tempfile.TemporaryDirectory(dir=parent) as tmp:
        targets = [Path(tmp) / src.name for src, _ in items]
        args = ["--json", "--compute", "cpu", "--maximum", "--output-dir", tmp]
        args.extend(src for src, _ in items)
        code, stdout, stderr, usage = measure(binary, args, targets, probe)
        require(code == 0 and not stderr, (code, stderr[:300], stdout[:300]))
        require(set(Path(tmp).iterdir()) == set(targets), "unexpected outputs")
        records = [json.loads(line) for line in stdout.splitlines()]
        require(len(records) == len(items), "report length")
        by_name = {Path(r["input"]).name: r for r in records}
        require(len(by_name) == len(records), "duplicate names")
        total = 0
        for (src, expected), target in zip(items, targets):
            row = by_name[src.name]
            require(Path(row["input"]).samefile(src), "wrong input")
            require(Path(row["output"]).samefile(target), "wrong output")
            require(sha(src) == expected["sha256_in"], "source changed")
            require(sha(target) == expected["sha256_out"], "batch output differs")
            require(row["before"] == src.stat().st_size, "source size")
            require(row["after"] == target.stat().st_size == int(expected["size"]), "output size")
            require(row["format"] == "PNG" and not row["lossy_used"], "expected lossless PNG")
            total += row["after"]
        require(0 < usage["first_ns"] <= usage["wall_ns"], "missing publication")
        return dict(files=len(items), bytes_out=total, **usage)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("inputs", type=Path)
    parser.add_argument("singles", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("--rounds", type=int, default=2)
    parser.add_argument("--probe", type=Path, help="Local macOS counter reader compiled from usage.c")
    parser.add_argument("--sets", nargs="+", choices=("camera", "art", "mixed"),
                        default=["camera", "art", "mixed"])
    opts = parser.parse_args()
    require(sys.platform == "darwin" and opts.rounds > 0, "positive round count on macOS required")
    require(len(set(opts.sets)) == len(opts.sets), "duplicate set")
    bins = {"0.1.6": opts.reference.resolve(), "0.1.7": opts.candidate.resolve()}
    hashes = {v: sha(p) for v, p in bins.items()}
    manifest = read(HERE / "inputs.csv")
    groups = {g: [r["id"] for r in manifest if r["group"] == g] for g in ("camera", "art")}
    groups["mixed"] = ["1043", "3005", "1519", "1547"]
    measurements = read(opts.singles)
    singles = {(r["id"], r["version"]): r for r in measurements}
    require(len(singles) == len(measurements), "duplicate single measurements")
    items = {}
    for item in manifest:
        i = item["id"]
        if not any(i in groups[g] for g in opts.sets):
            continue
        src = opts.inputs / (i + ".png")
        expected = singles[i, "0.1.6"]
        require(sha(src) == expected["sha256_in"] == item["sha256"], "input mismatch")
        for version in bins:
            row = singles[i, version]
            require(row["binary"] == hashes[version] and row["status"] == "verified", "binary mismatch")
            require(row["sha256_out"] == expected["sha256_out"], "single-file output mismatch")
        items[i] = src, expected
    path = opts.report
    path.parent.mkdir(parents=True, exist_ok=True)
    records = read(path) if path.exists() else []
    probe = opts.probe.resolve(strict=True) if opts.probe else None
    require(all(("energy_nj" in r) == bool(probe) for r in records), "incompatible probe settings")
    index = 0
    for run in range(opts.rounds):
        for j, group in enumerate(opts.sets):
            versions = list(bins)
            if (run + j) % 2:
                versions.reverse()
            for version in versions:
                key = dict(group=group, run=str(run + 1), version=version, binary=hashes[version])
                index += 1
                if index <= len(records):
                    require(all(records[index - 1][k] == v for k, v in key.items()), "incompatible report")
                    continue
                print(now(), group, run + 1, version, flush=True)
                result = run_batch(bins[version], [items[i] for i in groups[group]], path.parent, probe)
                records.append({**key, **result})
                checkpoint(path, records)
                print(now(), "checked", result, flush=True)
    require(index == len(records), "unexpected report length")


if __name__ == "__main__":
    main()
