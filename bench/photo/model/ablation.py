"""Reproduce the isolated filter comparison in a temporary crate outside the checkout."""
import argparse
import csv
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[3]
PNG = ROOT / 'crates/png-engine'
DRIVER = '''
pub fn compare(path: &str) {
    let source = std::fs::read(path).unwrap();
    let image = Image::parse(&source).unwrap();
    assert_eq!(image.streams.len(), 1);
    let s = &image.streams[0];
    let blob = image.compressed(s);
    let raw = inflate(&blob, s.header.passes().unwrap().1).unwrap();
    let samples = Samples::decode(s.header, &raw, image.palette).unwrap();
    assert!(photo::eligible(&samples, blob.len()));
    let mut opt = zenzop::Options::default();
    opt.enhanced = true;
    opt.iteration_count = 14.try_into().unwrap();
    opt.iterations_without_improvement = 10.try_into().unwrap();
    opt.maximum_block_splits = 40;
    let run = |when| {
        let data = photo::test_layout(&samples, &raw, when).unwrap_or_else(|| raw.clone());
        let encoded = encode_zlib(&data, opt, 1024 * 1024).unwrap();
        assert_eq!(inflate(&encoded, raw.len()).unwrap(), data);
        assert_eq!(Samples::decode(s.header, &data, image.palette).unwrap().bytes, samples.bytes);
        encoded.len()
    };
    println!("{},{},{}", run(0), run(1), run(2));
}
'''


def prepare(path):
    # A private copy lets all three modes call the same internal implementation.
    shutil.copytree(PNG / 'src', path / 'src')
    shutil.copytree(PNG / 'models', path / 'models')
    manifest = (PNG / 'Cargo.toml').read_text()
    for name in ('lastpng/deflate', 'lastpng', 'zenzop'):
        manifest = manifest.replace(f'"../../vendor/{name}"', json.dumps(str(ROOT / 'vendor' / name)))
    manifest = manifest.replace('version.workspace = true', 'version = "0.1.6"')
    (path / 'Cargo.toml').write_text(manifest + '\n[workspace]\n')
    src = path / 'src'
    photo = (src / 'photo.rs').read_text()
    head = 'pub(super) fn layout(samples: &Samples, seed: &[u8]) -> Option<Vec<u8>> {'
    for marker in (head, 'if first == 0 {', 'if first != 0 {'):
        if photo.count(marker) != 1:
            raise RuntimeError('The 0.1.6 layout implementation has changed')
    photo = photo.replace(head, head + '''
        test_layout(samples, seed, 2)
    }
    pub(super) fn test_layout(samples: &Samples, seed: &[u8], when: usize) -> Option<Vec<u8>> {''')
    photo = photo.replace('if first == 0 {', 'if when == 1 || (when == 2 && first == 0) {')
    photo = photo.replace('if first != 0 {', 'if when == 0 || (when == 2 && first != 0) {')
    (src / 'photo.rs').write_text(photo)
    with (src / 'lib.rs').open('a') as f:
        f.write(DRIVER)
    (src / 'main.rs').write_text('fn main(){pixminima_png::compare(&std::env::args().nth(1).unwrap());}')
    shutil.copyfile(ROOT / 'Cargo.lock', path / 'Cargo.lock')
    subprocess.run(['cargo', 'build', '--manifest-path', path / 'Cargo.toml', '--release',
                    '--target-dir', path / 'target', '-j2'], check=True, cwd=path)
    return path / 'target/release/pixminima-png'


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('images', type=Path, nargs='+')
    args = p.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        binary = prepare(Path(tmp))
        writer = csv.writer(sys.stdout, lineterminator='\n')
        writer.writerow(['file', 'probe', 'all_bands', 'first_band'])
        for image in args.images:
            data = subprocess.check_output([binary, image.resolve()], text=True)
            sizes = list(map(int, data.strip().split(',')))
            if len(sizes) != 3:
                raise RuntimeError('Expected exactly three sizes')
            writer.writerow([image.name, *sizes])
            sys.stdout.flush()
