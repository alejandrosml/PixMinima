# lastpng-deflate-scalar

Compress bytes into a zlib stream with optional match-distance hints. The crate has no PNG dependency.

```rust
use lastpng_deflate::{Compressor, Level, Options};

let mut encoder = Compressor::new(Vec::new(), Level::Balance, Options::default());
encoder.write(b"first chunk")?;
encoder.write(b"second chunk")?;
let compressed = encoder.finish()?;
# Ok::<(), std::io::Error>(())
```

For a single slice, use `compress(input, level, options)`.

Pass up to four backward byte offsets in `Options::extra_distances`. All levels except Ultrafast consider the supplied hints. Zeros, duplicates and offsets beyond the 32 KiB window are ignored.

Ultrafast builds an adaptive Huffman tree from the first 32 KiB of each 2 MiB region, or the available bytes for a shorter region. Input write boundaries do not affect this sampling.
