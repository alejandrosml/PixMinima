# Validation on Apple silicon

The development Mac was an Apple M1 Max with 10 CPU cores, a 32-core GPU and 64 GiB of unified memory, running macOS 27.2.1. The distribution targets macOS 27.0 or later. All write tests used disposable files.

## Image fidelity in the default mode

| Input | Independent check | Observation |
| --- | --- | --- |
| PNG and APNG | libpng on 35 PngSuite inputs and 35 animation fixtures covering 226 frame rectangles | Compared decoded samples, including 16-bit and hidden RGB, and animation frame controls. A separate training set compared the thorough and Maximum searches. |
| JPEG | libjpeg-turbo's jpegtran and FFmpeg | Verified DCT coefficients after canonical encoding, decoded pixels and ordered application/comment metadata on the benchmark set and separate training files. |
| WebP, GIF and TIFF | Reference cwebp/webpmux, external decoders, public Pillow and libtiff samples | Checked hidden RGB, alpha, animation timing, ICC/XMP/EXIF and TIFF sample values. The 27-file audit included eleven smaller verified files and sixteen byte-identical ones. |
| PSD and PSB | psd-tools on 73 public native files plus generated 8-, 16- and 32-bit images | Compared composite samples and retained all preceding document data. |
| OpenEXR | OpenEXR reference decoder on 42 fixtures and real files | Compared original channel bits and header attributes. A 725,142-byte grid compressed to 4,564 bytes at Maximum. |
| HEIC, HEIF and AVIF | Public file collection and independent decoded sample checks | Six of 44 public files saved between 4 and 16 bytes. The other 38 retained their source bytes. An additional HEIC from the native Mac encoder retained the same independently decoded image. |
| ICNS | Apple's iconutil and a separate FFmpeg decode for every PNG in the extracted icon set | An icon containing ten PNG renditions fell from 92,832 to 51,794 bytes at standard effort. Every decoded RGBA64 rendition matched. |
| JPEG XL container | Reference cjxl/djxl encode, decode and XMP extraction | A fixture with 23,403 bytes of repetitive XML shrank from 23,634 to 394 bytes. Uncompressed XML and decoded PPM matched. An archive with JPEG reconstruction returned the same JPEG hash. |

An independent in-place test on copies of 20 additional GIF, TIFF and WebP files found matching samples and metadata across all 44 frames or pages and retained every tested macOS file attribute, with 11 files reduced in size.

Synthetic examples with repeated data exercise specific encoders. Their savings describe the named fixtures. The separate comparison uses public photographic and illustration inputs. [Comparative evidence](../bench/)

## Optional lossy compression

The lossless comparisons above leave the optional lossy setting off. A separate independent check decoded the selected outputs, compared metadata and tracked the maximum channel difference, transparency and second-pass stability. On 14 PNGs, thorough lossless compression produced 408,990 bytes. Enabling the optional palette search brought this to 152,193 bytes. Ten files used a quantized image and four took the smaller lossless result. For JPEG, GIF and WebP, the published examples distinguish the codec's own candidates from the final portfolio selection. [PNG collection and quality figures](../bench/lossy/PNG.md) · [Other bounded-error codecs](../bench/lossy/formats.md)

## Files on macOS

The tests verified atomic replacement only after a smaller equivalent result was available, preservation of an unchanged inode on a repeat pass, separate copies, optional undo and recovery after an interrupted restore. Read-only, malformed and multiply linked originals were protected. A separate copy of a read-only source retained its mode.

External checks compared creation and modification dates, owner, group, permissions, extended ACLs, Finder tags, a custom extended attribute, flags and the resource fork. APFS staging explicitly copies the source ACL. Workflow tests also check Unicode names, overlapping batch writes and refusal to restore over later edits. [Linux and Windows qualification](portability.md)

## Release and updates

[PixMinima 0.1.7 for Apple silicon](https://github.com/alejandrosml/PixMinima/releases/tag/v0.1.7) is build 9. The disk image is 11,554,495 bytes. Its SHA-256 is `6c925bf6df6bc83c00ef63f1d62c3e0f153c5f2024abdbfd70c189e939be9e7b`. Apple notarized the app and disk image separately. Both stapled tickets validated, and Gatekeeper accepted the app. The signed helper and desktop executable matched the tested binaries after removing the signatures and normalizing the page-aligned size of the Mach-O `__LINKEDIT` segment.

In a temporary installation, the [updater](updates.md) rejected an incomplete disk image, restored the older app after a simulated launch failure, upgraded a signed copy of the previous release and refused to reinstall the same version. The test did not change the installed app.

## Maximum PNG checks

- Both signed helpers processed the [same set of 1,571 distinct inputs](../bench/maximum/regression.csv) in 18 detected formats. All output hashes matched. A separate [20-image comparison](../bench/maximum/inputs.csv) produced identical files for 18 more inputs. Two 49.9 MP images were supported only by the new helper. Independent Pillow and FFmpeg decodes agreed, with identical filtered rows and all non-IDAT data preserved on the new large-image path.
- Two synthetic files at or near the new 192 MiB ceiling passed. A file with an unknown unsafe-to-copy chunk remained unchanged. The nine malformed or unsupported inputs were rejected without output. Six additional generated layouts in the regression set cover 16-bit samples, alpha, Adam7, an indexed image and a single-frame APNG. A signed run in Metal mode on the RGBA8 layout also matched the reference.
- The workspace suite passed 154 tests. Six tests require separate setup. We ran five of those separately, including both Metal tests, the signed update, cancellation and the extended DEFLATE comparison. The remaining test generates documentation screenshots. Six tests also passed with JPEG XL archival enabled.
- [Verus](../verification/) verified 11 CPU row-filter functions and 8 chunk and bit-position functions. Three deliberately incorrect variants each failed verification. The proofs cover the arithmetic documented in those harnesses. Separate tests check the compressed stream and scheduling.
- The [extended DEFLATE test](../crates/png-engine/src/tests/chunks.rs) compares the actual bytes from sequential and parallel encoding. Cases include copied history, incomplete final chunks and stored blocks at different bit offsets.
- Six cancellation checks used a 12 MP and a 49.9 MP PNG, each in replace, backup and separate-copy workflows. The original files remained intact and no partial outputs survived. The delay from cancellation to worker exit was 8–38 ms on the test Mac. This measures the active compression stage. A final write already in progress is allowed to finish.

[Per-file measurements and checks on the signed helpers](../bench/maximum/) · [PNG size limits and malformed inputs](../bench/maximum/limits.py)

## Reproduce

```sh
cargo test --workspace --locked
cargo test --locked -p pixminima-jxl --features archive
cargo clippy --workspace --locked --all-targets --no-deps -- -D warnings
./scripts/audit-codecs.py
```

The CPU and Metal row scorers have a common independent scalar reference. On a Mac with Metal access, run the following hardware test in addition to the normal workspace suite.

```sh
cargo test --locked -p pixminima-compute --features metal --test metal -- --ignored
```

For the distribution, Apple's standard checks can be run against the downloaded disk image and the application inside it.

```sh
shasum -a 256 -c PixMinima-macOS-arm64.dmg.sha256
xcrun stapler validate PixMinima-macOS-arm64.dmg
codesign --verify --deep --strict /Volumes/PixMinima/PixMinima.app
spctl --assess --type execute --verbose=2 /Volumes/PixMinima/PixMinima.app
```
