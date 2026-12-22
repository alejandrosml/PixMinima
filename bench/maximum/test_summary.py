"""Exercise the audit on in-memory records, including failure cases. No timing is performed."""

from collections import defaultdict
import hashlib
import unittest
from summary import HERE, OLD, NEW, batches, mirrored, read, regression, singles


def paired_rows():
    records = []
    for i, item in enumerate(read(HERE / "inputs.csv")):
        large = (int(item["width"]) * 3 + 1) * int(item["height"]) > 128 << 20
        for version in ((NEW, OLD) if i % 2 else (OLD, NEW)):
            limited = large and version == OLD
            records.append(dict(
                id=item["id"], group=item["group"], split=item["split"], version=version,
                binary=("a" if version == OLD else "b") * 64, sha256_in=item["sha256"],
                rgb_sha256="f" * 64, status="frame-limit" if limited else "verified",
                size="" if limited else "1234", sha256_out="" if limited else "c" * 64,
                wall_ns=str(2_000_000_000 if version == OLD else 1_000_000_000),
                cpu_us="1000000", rss_bytes="1048576", energy_nj="500000000",
            ))
    return records


class SummaryTests(unittest.TestCase):
    def test_limit_refusals_do_not_improve_the_speed_ratio(self):
        records = paired_rows()
        groups, added, _ = singles(records)
        self.assertEqual(len(added), 2)
        self.assertEqual(groups[-1]["files"], 18)
        self.assertEqual(groups[-1]["speedup"], 2)
        self.assertEqual(groups[-1]["new_j"], 9)
        for row in records:
            del row["energy_nj"]
        self.assertIsNone(singles(records)[0][-1]["new_j"])

    def test_changed_bytes_order_or_status_fail(self):
        for i, field, value in [(0, "sha256_out", "d" * 64), (1, "rgb_sha256", "9" * 64),
                                (1, "size", "1235"), (36, "status", "verified")]:
            with self.subTest(field=field):
                records = paired_rows()
                records[i][field] = value
                with self.assertRaises(ValueError):
                    singles(records)
        records = paired_rows()
        records[2], records[3] = records[3], records[2]
        with self.assertRaises(ValueError):
            singles(records)
        with self.assertRaises(ValueError):
            singles(records[:-2])

    def test_batches_must_match_singles_and_mirror_order(self):
        records = paired_rows()
        _, _, bins = singles(records)
        runs = [dict(group="mixed", run=str(i // 2 + 1), version=v, binary=bins[v],
                     first_ns="1", first_file="1043.png", files="4", wall_ns="2345",
                     cpu_us="12", rss_bytes="1048576", bytes_out=str(4 * 1234))
                for i, v in enumerate([OLD, NEW, NEW, OLD])]
        self.assertEqual(list(batches(runs, bins, records))[0]["rounds"], 2)
        with self.assertRaises(ValueError):
            list(batches(runs[:2] + runs[2:][::-1], bins, records))
        runs[0]["bytes_out"] = "9999"
        with self.assertRaises(ValueError):
            list(batches(runs, bins, records))

    def test_repeat_must_reverse_versions_and_retain_the_original_outputs(self):
        records = paired_rows()
        repeat = [dict(records[i ^ 1]) for i in range(32)]
        self.assertEqual(mirrored(repeat, records)["speedup"], 2)
        with self.assertRaises(ValueError):
            mirrored(records[:32], records)
        with self.assertRaises(ValueError):
            mirrored(repeat[:-1], records)
        for field in ("binary", "sha256_out", "size", "wall_ns"):
            altered = [dict(row) for row in repeat]
            altered[0][field] = "0"
            with self.assertRaises(ValueError):
                mirrored(altered, records)

    def test_both_replays_require_the_same_results_and_the_expected_binaries(self):
        _, _, bins = singles(paired_rows())
        manifest = HERE / "regression.csv"
        digest = hashlib.sha256(manifest.read_bytes()).hexdigest()
        groups = defaultdict(list)
        for row in read(manifest):
            groups[row["suite"], row["group"]].append(row)
        records = []
        for (suite, group), members in groups.items():
            reduced = sum(m["input_sha256"] != m["v016_sha256"] for m in members)
            source = sum(int(m["source_bytes"]) for m in members)
            records.append(dict(version="PixMinima " + NEW, binary=bins[NEW], manifest=digest,
                                suite=suite, group=group, files=str(len(members)), source=str(source),
                                output=str(source - reduced), equal=str(len(members)),
                                reduced=str(reduced), formats="PNG"))
        previous = [dict(row, version="PixMinima " + OLD, binary=bins[OLD]) for row in records]
        self.assertEqual(regression(records, bins, previous)["files"], 1571)
        for field in ("manifest", "version", "binary", "output", "equal"):
            altered = [dict(row) for row in previous]
            altered[0][field] = "0"
            with self.assertRaises(ValueError):
                regression(records, bins, altered)
        with self.assertRaises(ValueError):
            regression(records[:-1] + [records[0]], bins)


if __name__ == "__main__":
    unittest.main()
