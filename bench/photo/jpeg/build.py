#!/usr/bin/env python3
"""Build a JPEG-only performance probe from the worktree or a local Git revision."""
import argparse
from pathlib import Path
import shutil
import subprocess
import os

HERE = Path(__file__).resolve().parent
PROJECT = HERE.parents[2]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dest", type=Path)
    parser.add_argument("--rev", help="local commit, HEAD or tag. Omit for the worktree")
    args = parser.parse_args()
    destination = args.dest.resolve()
    destination.mkdir(parents=True, exist_ok=False)
    (destination / "src").mkdir()
    (destination / "smallpeg/src").mkdir(parents=True)
    root = Path("crates/formats")

    def read(rel):
        if not args.rev:
            return (PROJECT / root / rel).read_bytes()
        return subprocess.check_output(["git", "show", f"{args.rev}:{root / rel}"], cwd=PROJECT)

    for name in ("jpeg.rs", "quality.rs"):
        (destination / "src" / name).write_bytes(read("src/" + name))
    upstream = root / "vendor/smallpeg"
    files = (subprocess.check_output(["git", "ls-tree", "-r", "--name-only", args.rev,
                                      str(upstream / "src")], cwd=PROJECT, text=True).splitlines()
             if args.rev else [p.relative_to(PROJECT) for p in (PROJECT / upstream / "src").rglob("*.rs")])
    for rel in ["Cargo.toml"] + [str(Path(p).relative_to(upstream)) for p in files if str(p).endswith(".rs")]:
        out = destination / "smallpeg" / rel
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(read("vendor/smallpeg/" + rel))
    lib = read("src/lib.rs").decode()
    start = lib.index("const MAX_PIXELS:")
    take = lib.index("fn take<'a>(")
    (destination / "src/shared.rs").write_text(
        lib[start:lib.index(";", start) + 1] + "\n" + lib[take:lib.index("\n}", take) + 2] + "\n")
    shutil.copyfile(HERE / "probe.rs", destination / "src/main.rs")
    (destination / "Cargo.toml").write_text("""[package]
name = "jpeg-probe"
version = "0.1.0"
edition = "2024"

[workspace]

[dependencies]
smallpeg = { path = "smallpeg" }
jpeg-decoder = { version = "=0.3.2", default-features = false, features = ["platform_independent"] }

[profile.release]
codegen-units = 1
lto = "thin"
""")
    target = Path(os.environ.get("CARGO_TARGET_DIR", destination / "target")).resolve()
    subprocess.run(["cargo", "build", "--release", "--offline", "-j2", "--target-dir", target],
                   check=True, cwd=destination)
    shutil.copy2(target / "release/jpeg-probe", destination / "probe")


if __name__ == "__main__":
    main()
