"""Feed the 400 held-out strips, with band scores, to the Rust replay program."""
from pathlib import Path
import struct
import sys
import numpy as np
from train import predict, read


def replay(root):
    path = Path(__file__).resolve().parents[3] / 'crates/png-engine/models/cost.f32le'
    w = np.fromfile(path, dtype='<f4')
    assert w.size == 1206
    model = [p.reshape(s) for p, s in zip(
        np.split(w, [18, 36, 612, 644, 1156, 1172, 1204]),
        [18, 18, (18, 32), 32, (32, 16), 16, (16, 2), 2], strict=True)]
    x, _, sizes, _, _, quick = read(root / 'test.txt', 3600)
    cost = predict(model, x)[:, 0] + x[:, 0]
    with (root / 'test.bin').open('rb') as f:
        for i in range(0, 3600, 9):
            for scores in (8 * quick / sizes, cost):
                sys.stdout.buffer.write(scores[i:i + 5].astype('<f8').tobytes())
            for n in sizes[i:i + 9]:
                data = f.read(int(n) + 4)
                assert len(data) == n + 4 and struct.unpack_from('<I', data)[0] == n
                sys.stdout.buffer.write(data)
        assert not f.read(1)


if __name__ == '__main__':
    replay(Path(sys.argv[1]))
