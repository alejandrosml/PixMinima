# Rust, graphics and the safety boundary

The standard Mac release performs image compression in process. Its format encoders, validators, file workflow, desktop application and Metal host code are Rust. A WGSL compute shader implements five reversible PNG predictors on the GPU. The build, packaging, comparison and verification scripts also use Python and shell.

## Compiled codec graph

The project's crates forbid `unsafe_code`. The audit starts a fresh Cargo build of the four image codec and container crates, removes Cargo's dependency lint cap and passes `-Funsafe-code` to the compiler for their complete active dependency graph. This includes the JPEG, PNG, APNG, GIF, WebP, TIFF, BMP, Photoshop, OpenEXR, icon, container and metadata paths.

```sh
./scripts/audit-codecs.py
```

The audit applies to the locked, active configuration. Rust’s precompiled standard library has its own implementation. Desktop rendering, accessibility, native file panels, filesystem helpers and WGPU's interaction with Metal use platform dependencies which contain unsafe Rust and system interfaces. The application as a whole therefore includes transitive unsafe code.

The local JPEG backend is derived from smallpeg and extends its coefficient-preserving scan planner. Brotli uses a local subset of alloc-no-stdlib. The unused C allocator callbacks and raw-pointer destructor are removed, so the remaining allocator traits can pass the same compiler audit. The Zenzop fork also fixes reuse of incomplete match caches in DEFLATE and prevents a second compression attempt while unwinding. The webp-rust fork keeps the VP8L encoder subset and reuses equivalent parsing work. Upstream attribution and license notices accompany all four local forks. [WebP fork](../vendor/webp-rust/src/lib.rs) · [JPEG fork](../crates/formats/vendor/smallpeg/README.md) · [Allocator fork](../vendor/alloc-no-stdlib/README.md) · [Zenzop changes](../vendor/zenzop/PIXMINIMA.md)

The [scalar LastPNG port](../vendor/lastpng/) and its local DEFLATE library are in the standard audit. Both forbid unsafe code. Production uses the embedded weights, portable Rust filters, initialized buffers and a Rust CRC. No upstream C or Pillow interface is included. [Candidate limits and checks](https://github.com/alejandrosml/PixMinima/blob/v0.1.5/docs/0.1.5.md#english)

The [photo cost model](../bench/photo/model/) runs from a fixed 4,824-byte array included at build time. The inference code and input features are covered by the codec audit. The model has no network access or runtime training step. DEFLATE alternatives require exact input recovery and JPEG scan recombination must preserve coefficients, pixels and supported markers. The [Verus proofs](../verification/filter.rs) cover reversible filtering arithmetic. They do not prove model accuracy or the complete codec.

## Hardware selection

A batch snapshots available system memory. The scheduler estimates workspace from file size, dimensions, animation and effort, and admits up to eight workers against half the reported available RAM with a 12 GiB ceiling on the estimate. Images whose structure is hard to size receive larger reservations. A single job can still run on a smaller host. Actual memory depends on the codec and the image. [Platform validation](portability.md)

A waiting file has priority over borrowing helpers for a PNG. A lone running file can borrow helpers if the remaining memory cannot admit even the smallest waiting file. The file thread returns these reservations before the next phase. Concurrent full trials and concurrent chunks within a trial are mutually exclusive. Maximum can rank filters in groups of up to four and assign up to eight workers in total to a dynamic DEFLATE search. The enhanced search keeps its 1 MiB boundaries and the classic search keeps its 256 KiB boundaries. Each chunk helper reserves an estimated 256 MiB. The [Verus checks](../verification/) cover dictionary bounds and arithmetic at the first stored block.

Above 128 MiB of filtered scanlines, [eligible PNG stills](formats.md#large-png-files-in-maximum) have a separate 192 MiB ceiling. Only one such file can run in a batch at a time. This path validates the original zlib stream, row count and filter bytes before comparing candidates and copying the non-IDAT chunks. The smallest complete file wins, with the input retained on a tie.

Cancellation in the desktop optimizer discards unfinished in-memory candidates. The worker checks for cancellation between phases and during large PNG searches. A file that has already started the final write sequence finishes that sequence, and files completed earlier stay in place.

The optional Metal backend scores PNG predictors for packed, noninterlaced RGBA8 rows. It uploads source samples through shared buffers and reads one 32-bit selection per row. The CPU applies the chosen filters, searches DEFLATE encodings and verifies the output. The optimized CPU scorer and the shader use the same rule to resolve equal scores.

Automatic mode learns on the current Mac during a session. Below 2 MiB of decoded RGBA, or with fewer than 64 rows or columns, the CPU handles selection. Larger jobs are grouped by decoded size and aspect ratio. The first two arrivals in a group stay on CPU. On three eligible comparisons the app times both scorers on the same pixels. Two measured GPU wins with at least a 20% time reduction enable Metal for that group. Busy GPU work falls back to CPU. The app periodically resamples long-running groups. These cutoffs bound the cost of calibration. They do not define a universal number of PNGs at which a GPU becomes faster. [Benchmarks](../bench/metal/)

## Separate archival feature

The optional `archive-jxl` feature uses a different JPEG XL encoder and decoder, with dependencies containing unsafe code. The standard signed app omits that feature. Existing JPEG XL containers can still be optimized by the standard engine. [Archive backend](../crates/archive-jxl/README.md)
