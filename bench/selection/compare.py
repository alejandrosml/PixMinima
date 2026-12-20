"""Join verified Maximum runs by input identity. Only compare matching files."""
import argparse
import csv
from pathlib import Path


def select(root, file, series, key):
    with (root / file).open(newline="", encoding="utf-8") as f:
        rows = [r for r in csv.DictReader(f) if r["serie"] == series]
    by_key = {tuple(r[k] for k in key): r for r in rows}
    if not by_key or len(by_key) != len(rows):
        raise ValueError(f"Missing series or duplicate keys in {file}")
    if any(r["effort"] != "maximum" or r["cas"] != "LOT" for r in rows):
        raise ValueError("Compare only Maximum batches")
    return by_key


def write(path, rows):
    with path.open("x", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=rows[0], lineterminator="\n")
        w.writeheader()
        w.writerows(rows)


def summary(batch, baseline, current):
    return {
        "count": len(batch),
        "original": sum(f["original"] for f in batch),
        baseline: sum(f[baseline] for f in batch),
        current: sum(f[current] for f in batch),
        "saved": sum(f["saved"] for f in batch),
        "smaller": sum(f["saved"] > 0 for f in batch),
        "equal": sum(f["saved"] == 0 for f in batch),
        "larger": sum(f["saved"] < 0 for f in batch),
        "same_bytes": sum(f["same_bytes"] for f in batch),
    }


def compare(data, out, baseline="v014"):
    current = "v016" if baseline == "v015" else "v015"
    files, groups, formats = [], [], {}
    old, new = [select(d, "fichiers.csv", s, ("lot", "fichier")) for d, s in data]
    if old.keys() != new.keys():
        raise ValueError("The two series cover different files")
    seen = set()
    for key in sorted(old):
        a, b = old[key], new[key]
        sha = a["sha_initial"]
        if sha in seen or sha != b["sha_initial"] or a["initial"] != b["initial"]:
            raise ValueError(f"Duplicate or changed input: {key}")
        seen.add(sha)
        for r in (a, b):
            original, size = int(r["initial"]), int(r["final"])
            identical = r["sha_final"] == sha and original == size
            reduced = r["sha_final"] != sha and 0 < size < original
            if not ((identical and r["controle"] == "identical")
                    or (reduced and r["controle"] == "verified-smaller")):
                raise ValueError(f"Unverified output: {key}")
        before, after = int(a["final"]), int(b["final"])
        row = {
            "group": key[0], "name": key[1], "original": int(a["initial"]),
            baseline: before, current: after, "saved": before - after,
            "same_bytes": int(a["sha_final"] == b["sha_final"]),
            "sha256": sha, "sha256_" + baseline: a["sha_final"], "sha256_" + current: b["sha_final"],
        }
        files.append(row)
        ext = Path(key[1]).suffix.lower().lstrip(".")
        family = {"jpg": "jpeg", "apng": "png", "svgz": "svg", "tif": "tiff"}.get(ext, ext)
        formats.setdefault(family, []).append(row)
    for group in dict.fromkeys(f["group"] for f in files):
        batch = [f for f in files if f["group"] == group]
        row = {"group": group, **summary(batch, baseline, current)}
        for version, (directory, series) in zip((baseline, current), data):
            time = select(directory, "temps.csv", series, ("lot",))[group,]
            cpu = select(directory, "usage.csv", series, ("lot",))[group,]
            if int(time["octets"]) != row[version]:
                raise ValueError(f"Byte total differs in {group}")
            row[version + "_wall_s"] = time["secondes"]
            row[version + "_cpu_s"] = round(float(cpu["utilisateur"]) + float(cpu["systeme"]), 6)
        groups.append(row)
        print(group, row["count"], row["saved"], "bytes saved,", row["larger"], "larger")
    out.mkdir(parents=True, exist_ok=False)
    write(out / "files.csv", files)
    write(out / "summary.csv", groups)
    write(out / "formats.csv", [
        {"format": family, **summary(batch, baseline, current)} for family, batch in sorted(formats.items())
    ])
    print("All", summary(files, baseline, current))
    if any(f["saved"] < 0 for f in files):
        raise SystemExit("Some outputs grew. Inspect files.csv before release.")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("reference", type=Path)
    p.add_argument("current", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--baseline", choices=("v013", "v014", "v015"), default="v014")
    p.add_argument("--before", help="Override reference series name")
    p.add_argument("--after", help="Override current series name")
    args = p.parse_args()
    before = args.before or {"v013": "stable013", "v014": "ref014", "v015": "final015"}[args.baseline]
    after = args.after or ("final016" if args.baseline == "v015" else "final015")
    compare([(args.reference, before), (args.current, after)], args.out, args.baseline)
