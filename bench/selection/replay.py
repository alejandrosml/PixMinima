"""Isolate LastPNG by replaying the 0.1.5 trial on verified 0.1.4 PNGs in a disposable build."""
import argparse
import collections
import hashlib
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]


def build(root):
    # Instrument the actual private function in a temporary crate. Production
    # sources, dependencies, API and binaries are left untouched.
    engine = root / "crates/png-engine"
    shutil.copytree(ROOT / "crates/png-engine/src", engine / "src")
    for dep in ("lastpng", "zenzop"):
        shutil.copytree(ROOT / "vendor" / dep, root / "vendor" / dep, ignore=shutil.ignore_patterns("target"))
    shutil.copyfile(ROOT / "Cargo.lock", root / "Cargo.lock")
    shutil.copyfile(ROOT / "crates/png-engine/Cargo.toml", engine / "Cargo.toml")
    shutil.copyfile(ROOT / "Cargo.toml", root / "Cargo.toml")
    manifest = root / "Cargo.toml"
    config = manifest.read_text().split('[patch.crates-io]', 1)[0]
    manifest.write_text(config.replace('["crates/cli"]', '["crates/png-engine"]'))
    trial = engine / "src/lastpng.rs"
    needle = "let level = choose(&original, limit)?;"
    code = trial.read_text()
    if code.count(needle) != 1:
        raise ValueError("Check the updated LastPNG integration before replaying")
    trial.write_text(code.replace(needle, needle + """
    crate::PROBE.set(match level {
        Level::Extra => 5,
        Level::MaxEffort => 6,
        _ => unreachable!(),
    });"""))
    with (engine / "src/lib.rs").open("a") as src:
        src.write("""
thread_local! { static PROBE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) }; }
pub fn replay(source: &[u8], incumbent: &[u8]) -> (u8, Option<Vec<u8>>) {
    PROBE.set(0);
    let next = lastpng::improve(source, incumbent);
    (PROBE.get(), next)
}
""")
    (engine / "src/main.rs").write_text("""
#![forbid(unsafe_code)]
use std::{env, fs, path::PathBuf};
fn main() {
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    for file in &args[2..] {
        let source = fs::read(file).unwrap();
        let name = file.file_name().unwrap();
        let incumbent = fs::read(args[0].join(name)).unwrap();
        let (level, candidate) = pixminima_png::replay(&source, &incumbent);
        let winner = candidate.as_deref().unwrap_or(&incumbent);
        let published = fs::read(args[1].join(name)).unwrap();
        assert!(winner == published, "Different result for {file:?}");
        println!("{} {}", level, incumbent.len() - winner.len());
    }
}
""")
    subprocess.run(["cargo", "build", "--release", "--target-dir", root / "target"], cwd=root, check=True)
    return root / "target/release/pixminima-png"


def replay(args):
    with tempfile.TemporaryDirectory() as tmp:
        exe = build(Path(tmp))
        totals = collections.defaultdict(lambda: [0, 0, 0])
        seen = set()
        for directory in args.groups:
            pngs = sorted(p for p in directory.iterdir() if p.suffix.lower() in (".png", ".apng"))
            if not pngs:
                continue
            command = [exe, args.before / directory.name, args.after / directory.name, *pngs]
            lines = subprocess.check_output(command, text=True).splitlines()
            for path, line in zip(pngs, lines, strict=True):
                digest = hashlib.sha256(path.read_bytes()).digest()
                if digest in seen:
                    raise ValueError(f"Duplicate input {path.name}")
                seen.add(digest)
                level, saved = map(int, line.split())
                row = totals[level]
                row[0] += 1
                row[1] += int(saved > 0)
                row[2] += saved
        print("level,files,smaller,bytes_saved")
        for level, row in sorted(totals.items()):
            print(level, *row, sep=",")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("before", type=Path)
    p.add_argument("after", type=Path)
    p.add_argument("groups", type=Path, nargs="+")
    replay(p.parse_args())
