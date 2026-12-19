"""Reproduce the side-by-side DEFLATE check using the local 0.1.4 Git object."""
from pathlib import Path
import json
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[2]
BASE = "a399784171050e84b89792bc6ee1683cd8a602dc"

with tempfile.TemporaryDirectory() as folder:
    root = Path(folder)
    with tempfile.TemporaryFile() as f:
        subprocess.run(["git", "archive", BASE, "vendor/zenzop"], cwd=ROOT, stdout=f, check=True)
        f.seek(0)
        with tarfile.open(fileobj=f) as tar:
            tar.extractall(root, filter="data")
    old = root / "vendor/zenzop/Cargo.toml"
    old.write_text(old.read_text().replace('version = "0.4.2"', 'version = "0.4.2-previous"', 1))
    (root / "src").mkdir()
    (root / "src/main.rs").write_bytes(Path(__file__).with_suffix(".rs").read_bytes())
    # Use distinct package IDs so that Cargo can link both encoders in one executable.
    current = json.dumps(str(ROOT / "vendor/zenzop"), ensure_ascii=False)
    (root / "Cargo.toml").write_text(f"""
[package]
name = "checking-deflate"
version = "0.1.0"
edition = "2024"
[dependencies]
old = {{package="zenzop",path="vendor/zenzop",default-features=false}}
new = {{package="zenzop",path={current},default-features=false}}
miniz_oxide = {{version = "=0.9.1", default-features = false, features = ["with-alloc"]}}
""")
    subprocess.run(["cargo", "run", "--release", "--target-dir", root / "target"], cwd=root, check=True)
