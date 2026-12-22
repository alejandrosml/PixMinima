# PixMinima changes to zenzop 0.4.2

Based on the published Apache-2.0 crate, upstream revision `df24f3282c14150a06c38c2f0802104773cc444d`. The upstream license and contributor notices accompany this copy. [Upstream repository](https://github.com/imazen/zenzop)

Changes made on 20 November 2026 in the following files.

- `src/cache.rs` tracks positions without a recorded match result, including positions skipped by the long-run shortcut. It permits subsequent compression passes to skip dictionary updates when every position that can query the dictionary has sufficient cached information. The final two positions cannot form a minimum-length DEFLATE match.
- `src/deflate.rs` moves the bit writer out of the encoder during a compression call. If that call unwinds, the encoder's destructor sees an empty writer and cannot repeat the operation during unwinding.

PixMinima's PNG tests exercise the common zlib encoder with steady regions and transitions. EXR scanline groups, TIFF strips, PSD ZIP composites and PNG image streams share this encoder.

Changes made on 19 December 2026 for PixMinima 0.1.4.

- `src/deflate.rs` and `src/header_rle.rs` share runs of literal, length and distance code lengths across the alternative encodings of precode symbols 16–18. The final DEFLATE writer is unchanged. In debug builds the previous cost function remains an independent assertion for every computed minimum. Tests must cover runs crossing the boundary between the two trees.

Changes made on 20 December 2026 for PixMinima 0.1.5.

- `src/squeeze.rs` compares consecutive full symbol cost tables within one block. It can reuse a previous path, symbol counts and cost only if both rounds ran with the complete match cache. The initial hash-chain round, long runs leaving gaps in the cache and any changed literal, length or distance cost force the regular computation. The logical iteration count, diversification sequence, checkpoints, stop checks and final Huffman pass are unchanged.

Changes made on 21 December 2026 for PixMinima 0.1.7.

- `Cargo.toml`, `src/lib.rs` and `src/deflate/chunks.rs` add the optional `chunk-workers` feature. A slice encoder repeats the regular dynamic block search with the same per-write history and final flag. Up to eight scoped workers take successive chunks and return compact fragments. The caller limits the grant before each group and emits fragments in input order. The standard library provides threads while the existing arithmetic and I/O features remain unchanged.
- `src/deflate.rs` records the first alignment point after a stored block header when this feature is active. The ordered writer restores its padding at the combined bit position. Any subsequent stored blocks in the fragment are already aligned. The regular streaming encoder retains its original writes.
- `src/deflate/chunks/window.rs` shares dictionary bounds and partial-byte arithmetic with the [Verus harness](../../verification/chunks.rs). PixMinima checks equality with the streaming encoder across dictionary boundaries, input shapes, mixed block types and different worker grants.
