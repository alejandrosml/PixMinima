# Verifying PNG arithmetic with Verus

## Row filters on CPU

[The Verus proof](filter.rs) imports [the Rust kernel used by PixMinima](../crates/compute/src/cpu/filter.rs) directly. Normal Cargo builds omit the Verus annotations. They require no extra packages.

For any current and previous rows of equal length from 4 to 131,072 bytes, `select_row` returns the **lowest filter index with the minimum sum of absolute signed residuals**. That covers every RGBA8 width accepted by `choose_rows`. The proof checks the following properties.

- Paeth chooses the closest neighbor to `left + top - corner`, breaking ties in left, top, corner order. The integer model follows [PNG 3, sections 9.2–9.4](https://www.w3.org/TR/png-3/#9Filters).
- Each of the five scores equals its mathematical sum over the processed bytes. A signed residual contributes at most 128, including the value −128. Each score is bounded by 16,777,216, well within `u32`.
- Indexing stays in bounds, the first pixel uses zero left neighbors, and subsequent bytes use the same channel four bytes earlier.

The proof boundary is one CPU row. The caller supplies the previous row and handles image dimensions, the initial zero row and allocation. Metal, compression, generated machine code and the choice of a scoring heuristic are outside this proof. The minimum score need not give the smallest PNG.

## Parallel DEFLATE in Maximum

[The second harness](chunks.rs) imports [the actual chunk arithmetic](../vendor/zenzop/src/deflate/chunks/window.rs). For any positive chunk size and any valid chunk index in nonempty input, the first byte is `index × size`. The view includes exactly the available preceding history up to the window limit. Its end meets the following chunk or the end of the input, including a final chunk of exactly the nominal size. This justifies using a 32 KiB dictionary with 1 MiB chunks.

The bit writer records the end of the first stored block header in a locally encoded chunk. Given a valid cursor, `split` returns the pending low bits and the offset of the next byte boundary. It skips between zero and seven padding bits. The caller writes the pending bits and pads at the actual position in the combined stream before copying the rest.

These are arithmetic properties. Worker scheduling, the recorded cursor, Huffman coding, the combined stream and cancellation are covered by tests. For an extended comparison with the sequential writer, run the following command.

```sh
cargo test --locked --release -p pixminima-png many_chunk_shapes_are_byte_identical -- --ignored
```

In disposable copies, shifting the dictionary start by one byte, keeping the partial byte in the suffix, or returning the unmasked byte each breaks a postcondition.

## Run the checks

Use [Verus 0.2026.12.13.c2ee748](https://github.com/verus-lang/verus/releases/tag/release/0.2026.12.13.c2ee748) with the matching Rust 1.100.1 toolchain available through rustup. Follow the [Verus installation guide](https://github.com/verus-lang/verus/blob/c2ee7483d80a0141c54b29955b53c1b4f8774bf6/INSTALL.md). Keep the release directory together so Verus can find its bundled solver and standard library.

| Archive suffix | SHA-256 |
| --- | --- |
| `arm64-macos.zip` | `cd4dadc450ecead8bc9b52a7e14f8da43d9d38d4fc57f157a23fc06a08afa6e3` |
| `x86-linux.zip` | `89abcab3d7c28414c3f6b8a438e67a5d1f45d4432e67a6f565130be60d76e865` |

From the repository root on Apple Silicon or Linux x86-64, run the following commands. Set `VERUS` to the absolute path of the extracted `verus` executable if it is outside `PATH`.

```sh
scripts/verify-verus.sh
cargo test --locked -p pixminima-compute
```

With the pinned release and `--no-cheating`, Verus reports `11 verified, 0 errors` for row filters and `8 verified, 0 errors` for chunks. Cargo also checks all 16,777,216 Paeth inputs, all 65,536 byte pairs, ties, the maximum width and a separate image-level reference. A useful negative control is to change `dx <= dz` to `dx < dz` in a disposable copy. The Paeth postcondition and the tie case `(0, 3, 2)` should fail.

## Compare CPU timings

[measure.rs](measure.rs) compares the public CPU selector against the original implementation. It checks matching filter indexes at 15 widths before timing two deterministic, synthetic RGBA8 buffers. It reports the median time per image over 15 alternating batches of five calls. Only CPU row selection is timed. Run on an idle machine with the same compiler and flags for both revisions.

These commands use a local checkout containing the baseline commit. They place all generated files in a fresh directory under `target/`.

```sh
set -eu
rev=b49a3110bf3450ce589c6af5a022edd38004f1eb
mkdir -p target
d=$(mktemp -d target/filter-comparison.XXXXXXXX)
rustc --version
git show "${rev}:crates/compute/src/lib.rs" > "$d/lib.rs"
git show "${rev}:crates/compute/src/cpu.rs" > "$d/cpu.rs"
rustc --edition 2024 -O -C codegen-units=1 --crate-type rlib --crate-name before --out-dir "$d" "$d/lib.rs"
rustc --edition 2024 -O -C codegen-units=1 --crate-type rlib --crate-name after --out-dir "$d" crates/compute/src/lib.rs
rustc --edition 2024 -O -C codegen-units=1 -C lto=thin \
    --extern before="$d/libbefore.rlib" --extern after="$d/libafter.rlib" \
    verification/measure.rs -o "$d/compare"
"$d/compare"
```
