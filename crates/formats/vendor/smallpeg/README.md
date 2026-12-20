# PixMinima's coefficient transcoder

This is the lossless transcode subset of **smallpeg 0.15.0**, distributed under MIT or Apache-2.0. The original licence texts and third-party notices accompany this source. The fork has no dependencies and forbids unsafe Rust. [Upstream source](https://github.com/sawapi/smallpeg) · [Original crate](https://crates.io/crates/smallpeg/0.15.0)

Retained modules implement baseline and progressive Huffman parsing and writing, sparse symbol traversal, frame dimensions, EXIF orientation and metadata positioning. The lossy encoder, pixel decoder, resizing, trellis quantizer, orientation transforms and example program are omitted.

PixMinima adds a progressive scan planner in `src/scan_search.rs`. It searches spectral band partitions by dynamic programming, prices alternative successive approximation depths, and trains the cost estimate on short contiguous runs distributed across each image. The selected bands are measured again on all coefficients, with fresh Huffman tables. A per-scan search permutes equal-length Huffman code assignments to reduce escaped FF bytes. Each candidate competes on its actual encoded length. The writer compares the actual output against the upstream progressive script and baseline candidate. `same_coefficients` compares the visible block grids, quantizers, sampling geometry and component identifiers after transcoding. PixMinima separately checks the output pixels and metadata.

The Maximum preset also searches a denser grid of 37 spectral boundaries and uses up to 4,096 sampled blocks per component for its cost estimates. Thorough keeps its existing 23 boundaries and 1,024-block sample. Maximum tests the four persistent AC Huffman slots and measures the actual encoded bytes before reusing a compatible table across scans. The additional result competes against the verified Thorough result after Huffman table headers have been compacted.

`requantize_jpeg_with` is a separate, opt-in operation. For supported grayscale and three-component JPEGs it rounds dequantized AC coefficients to the nearest representable value on fixed target grids. The target comes from the T.81 Annex K example quantizers and the immutable source DC quantizer. Coarser source entries, the first six zigzag frequencies, frame sampling and marker payloads are retained. A second application has no further quantizer changes. The caller independently decodes the complete original and proposed images, and checks peak error, per-channel MSE and 8×8 local MSE before accepting a smaller file.

### Changes for PixMinima 0.1.4

The sampled cost estimator now indexes significant AC coefficients by bit plane. A length-only Huffman calculation preserves tie ordering and falls back to the original length-limited writer. Maximum retains its existing 4,096-block candidate. An additional candidate samples up to 8,192 blocks per component and prices AC and DC code permutations on a bounded prefix. Its final compacted length must beat the already verified file. The caller verifies the metadata, quantizers, geometry, coefficients and decoded pixels. Component numbering or grayscale sampling that the writer cannot retain causes the input to be kept. These changes do not switch on requantization.

### Changes for PixMinima 0.1.6

`visit_jpeg_candidates_with` runs the sequential encoder, both ordinary progressive
variants and the three sampled progressive plans on the same decoded grids. The
ordinary histogram pass indexes significant AC coefficients in three bit masks per
block. The sampled plans share their DC choice and exact AC histograms. An
alternative persistent Huffman table needs every symbol and must beat the current
scan even before byte stuffing. The lower bound counts SOS, all amplitude and
correction bits, Huffman code lengths and final padding.

`src/packets.rs` saves self-contained AC scans within one image. Each starts with
a fresh DHT. Reuse across table slots changes the DHT and SOS selectors together.
Each tuning policy still gets its own search. At most 16 MiB of AC packet bytes
and two 4 MiB DC scripts are kept, in addition to the maps, temporary copies and
regular encoder buffers. The optional mixed candidate combines a whole DC script
and independently optimized AC intervals. No cut may separate a first scan from
any refinement covering that frequency. Missing packets remove those intervals
from consideration and the normal searches remain available. The final script
must fit in 96 scans.

PixMinima compares compacted outputs, then verifies metadata, frame layout,
quantization, coefficients and decoded pixels on the winner. If it fails, the
independent paths still verify their own proposals. This change adds no model,
dependency, worker or lossy operation. The [JPEG benchmark](../../../../bench/photo/jpeg/README.md)
contains reproduction instructions and differential tests.
