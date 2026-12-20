"""Generate byte strips only from the specified, non-overlapping TF Flowers partition."""
import argparse, csv, hashlib, io, struct, tarfile
from pathlib import Path
import numpy as np
from PIL import Image

SOURCE_SHA = "4c54ace7911aaffe13a365c34f650e71dd5bf1be0a58b464e5a7183e3e595d9c"


def bands(a):
    y = a.astype(np.int16)
    l = np.zeros_like(y)
    l[:,1:] = y[:,:-1]
    u = np.zeros_like(y)
    u[1:] = y[:-1]
    c = np.zeros_like(y)
    c[1:] = l[:-1]
    pa, pb, pc = abs(u-c), abs(l-c), abs(l+u-2*c)
    p = np.where((pa <= pb) & (pa <= pc), l, np.where(pb <= pc, u, c))
    for k, residual in enumerate((y, y-l, y-u, y-((l+u)//2), y-p)):
        b = residual[1:].astype(np.uint8).reshape(len(a)-1,-1)
        yield np.pad(b, ((0,0),(1,0)), constant_values=k).tobytes()
    # TIFF horizontal predictor, raw bytes and planar channel data as in PSD.
    yield (y-l)[1:].astype(np.uint8).tobytes()
    yield a[1:].tobytes()
    yield a[1:].transpose(2,0,1).tobytes()
    # Byte reordering and difference predictor used in EXR ZIP.
    raw = a[1:].reshape(-1).astype(np.int16)
    ordered = np.concatenate((raw[::2],raw[1::2]))
    ordered[1:] = np.diff(ordered) + 128
    yield ordered.astype(np.uint8).tobytes()


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('archive',type=Path)
    p.add_argument('out',type=Path)
    p.add_argument('split',choices=['train','test'])
    args=p.parse_args()
    if hashlib.sha256(args.archive.read_bytes()).hexdigest()!=SOURCE_SHA:
        raise ValueError('Unexpected archive digest')
    args.out.mkdir(exist_ok=True,parents=True)
    # Select by digest, independently of archive order. Discard repeated Flickr IDs.
    with tarfile.open(args.archive) as tar:
        manifest = {}
        for member in tar:
            if member.name.endswith('.jpg'):
                buf = tar.extractfile(member).read()
                manifest[hashlib.sha256(buf).hexdigest()] = member.name
        credits = tar.extractfile("flower_photos/LICENSE.txt").read().decode()
    credits = {s.split(" ")[0]: s for s in credits.splitlines() if ' CC-BY ' in s}
    used = set()
    order = []
    for sha in sorted(manifest,reverse=True):
        name=manifest[sha]
        flickr_id=Path(name).name.split('_')[0]
        if flickr_id in used:
            continue
        used.add(flickr_id)
        order.append((sha,name))
    selected = order[:400] if args.split=="train" else order[400:600]
    chosen={path for sha,path in selected}
    with tarfile.open(args.archive) as tar:
        images={m.name:tar.extractfile(m).read() for m in tar if m.name in chosen}
    with (args.out/(args.split+'.bin')).open('xb') as f, \
            (args.out/(args.split+'.csv')).open('x') as table:
        writer=csv.writer(table,lineterminator='\n')
        writer.writerow(['image','sha256','pixel_sha256','credit'])
        for sha,name in selected:
            a=np.asarray(Image.open(io.BytesIO(images[name])).convert('RGB'))
            writer.writerow([name,sha,hashlib.sha256(a.tobytes()).hexdigest(),
                             credits[name.removeprefix('flower_photos/')]])
            for idx, target in enumerate((8192,16384)):
                n=target//(a.shape[1]*3)
                offset=(len(a)-n-1)*(2*idx+1)//4
                assert offset>=0 and n>=1
                for vec in bands(a[offset:offset+n+1]):
                    f.write(struct.pack('<I',len(vec)))
                    f.write(vec)
        print(args.split,len(selected),'images,',len(selected)*18,'blocks')


if __name__=='__main__':
    main()
