# Maximum PNG validation protocol

[Results](README.md) · [Release notes](../../docs/0.1.7.md) · [Safety checks](../../docs/verification.md)

## What changes between the two runs

Use the helpers from the signed Apple silicon disk images for [the previous release](https://github.com/alejandrosml/PixMinima/releases/tag/v0.1.6) and [this release](https://github.com/alejandrosml/PixMinima/releases/tag/v0.1.7). Each helper is in `PixMinima.app/Contents/Helpers/pixminima`. The two executable hashes appear in the raw measurements. For the timing comparison, the other command arguments are identical. Each helper receives the same input paths, Maximum effort and CPU compute. Lossy candidates are disabled. The test writes to temporary, separate files.

The local prediction weights are unchanged. The new implementation permits a single file to use several CPU cores within a filter search or a DEFLATE search, subject to batch and memory limits. Independent files take precedence. The encoder has to match the previous compressed bytes for all previously supported files in this test. Any failure to do so stops the experiment.

## Fixed set of 20 stills

The files come from the [Imazen-26 PNG v3 SDR renders](https://github.com/imazen/imazen-26/blob/1c889975105aed174fb3427da042accd11fb5fef/ACCESS.md). The [three manifests](https://github.com/imazen/imazen-26/tree/1c889975105aed174fb3427da042accd11fb5fef/manifests) describe the source files and point to the rendered PNGs. The SHA-256 column in [inputs.csv](inputs.csv) applies to the actual PNG bytes. Use the dimensions of each rendered image when calculating the filtered scanline size. The original photograph may have a different orientation. Image rights and attribution follow the [source collection](https://github.com/imazen/imazen-26/tree/1c889975105aed174fb3427da042accd11fb5fef).

Within each selection pool, take the first IDs sorted by the hexadecimal SHA-256 of the UTF-8 string `pixminima-017-fixed-` followed by the four-digit ID. Require a nonempty `png_v3_sdr_url`.

| Cohort | Split | Draw |
| --- | --- | --- |
| Camera | validate | Two files per class 1000, 1200, 1400 and 1600, from 5.5 to 21 million pixels inclusive. These eight images are all 12 MP. |
| Art | validate | Four files each from the Art Institute of Chicago and the Met Museum photography classes 3000 and 3300, with the same pixel bounds. |
| Large | test | One file from class 1400 per size range in millions of pixels, [18, 21), [22, 26) and [40, 55). |
| Additional size check | train | One 8160 × 6120 case, 1454, already used in development. It is included only to exercise the new size limit. |

Each file gets one pair of runs. The version that runs first alternates within each cohort of the measurement table, grouping the last four files together. The first two cohorts are the primary comparison. Repeat these 16 pairs separately, reversing which version goes first for every file. Report both runs and use the initial run for the site, even when the second one is faster. Two test files also produce outputs with both versions. The remaining two 49.9 MP images have more than 128 MiB of filtered scanlines. The previous helper must reject each with its documented error and leave no file. Neither refusal enters any speed ratio.

## Measurement and fidelity

- Run one foreground job at a time. Elapsed time spans process creation through exit, including input and output. Independent checks and any additional measurement reader run outside this interval. `wait4` supplies summed user and kernel CPU time and the peak resident set of that process. Parallel work can consume more CPU seconds than elapsed seconds.
- The [optional macOS reader](usage.c) reads the retained child process after exit, before it is reaped. It reports the [XNU task counters](https://github.com/apple-oss-distributions/xnu/blob/main/osfmk/kern/bsd_kern.c) from `rusage_info_v6`. The energy column uses `ri_energy_nj` divided by one billion. It estimates the energy attributed to the process. Display, battery drain and total system power are outside the measurement. The reader is a separate benchmark utility and is absent from the app.
- Speedup is total previous elapsed time divided by total current elapsed time for the same tasks. The paired median gives equal weight to each image. Peak memory is the largest per-process value across the stated group. Averages of batch times use all complete rounds. Only repeated runs on the same hardware under similar conditions are directly comparable.
- The Mac is shared. Each launch records a one-minute system load average and UTC time. Alternating order reduces some timing bias, but CPU scheduling, other work and available memory can change between runs. The results describe these files and this machine. The CLI comparison does not measure GUI or Metal performance. The [Metal row selector](../../crates/png-engine/src/lib.rs) requires RGBA8 samples. These timing inputs are RGB8.
- [compare.py](compare.py) checks file hashes, the lossless JSON report, input preservation, output size and tie handling. It checks PNG chunks and CRCs, compares all non-IDAT data including cICP, and requires complete zlib streams with legal filter bytes. Pillow and a separate FFmpeg decode must agree on every RGB byte. Both versions must have the same complete output hash whenever both can handle the image. Above 128 MiB the filtered rows must also match the source byte for byte.
- [batch.py](batch.py) sends whole groups of eight files and a mixed group of four files (1043, 3005, 1519, 1547). It checks every output against the validated single-file hash, verifies the source again and records the first visible file as well as total elapsed time. The observer polls at 50 ms intervals. The first result can be a different image in each run, and the observation can be delayed by scheduling.

## Reproduce the timings

The release run uses macOS on Apple silicon, Python 3.15.2, Pillow 12.2.0 and FFmpeg 9.1. The scripts use the macOS units for resident set size. Put the three pinned TSV files in one directory and supply the two **absolute** helper paths as `PIX016` and `PIX017`. Run from the repository root with a fresh work directory. Check licensing and download size before using `--fetch`. With local files, omit that flag.

```sh
D=bench/maximum
W=$(mktemp -d)
python3 "$D/sources.py" "$MANIFESTS" "$W/inputs" --fetch
xcrun clang -O2 -Wall -Wextra -Werror "$D/usage.c" -o "$W/usage"
python3 "$D/compare.py" "$PIX016" "$PIX017" "$W/inputs" "$W/singles.csv" --probe "$W/usage"
python3 "$D/compare.py" "$PIX016" "$PIX017" "$W/inputs" "$W/repeat.csv" --split validate --reverse --probe "$W/usage"
python3 "$D/batch.py" "$PIX016" "$PIX017" "$W/inputs" "$W/singles.csv" "$W/batches.csv" --rounds 2 --probe "$W/usage"
python3 "$D/summary.py" "$W/singles.csv" --repeat "$W/repeat.csv" --batches "$W/batches.csv"
```

Omit all `--probe` arguments to run without the counters. Each CSV is checkpointed after a verified pair or complete batch. Reuse an existing path only to resume the same run with the same binaries.

## Regression corpus

[regression.csv](regression.csv) pins another 1,571 distinct inputs and the reference outputs. The independent checks depend on the input format. The replay script reads a directory with `group/file` paths or a local ZIP using the same paths. It verifies source hashes before running the application and checks every output against the reference. The images are available separately from their respective providers.

| Suite | Count | Where to find the preparation and checks |
| --- | ---: | --- |
| legacy | 1,500 | [Selection corpus](../selection/CORPUS.md), [prior hashes](../photo/regression/files.csv), [format-specific verifiers](../verify.py) |
| commons | 13 | [Wikimedia Commons sources and variants](../photo/corpus/), including two additional JPEG resolutions of existing scenes |
| large | 38 | 14 reference PNGs, including one synthetic image, plus 24 Imazen-26 renders. Both RGB decoders, inflation and all non-IDAT chunks are checked. |
| crafted | 6 | [Generated layouts](layouts.py) covering gray16, RGBA8/16, Adam7, indexed transparency and a single-frame APNG. The exact compressed fixture bytes can depend on the Python and zlib builds. The release host used zlib 1.2.12. |
| formats | 14 | [Seven specialized format checks](../photo/formats/), each on a synthetic pattern and a photograph. The independent checks run in that generator. The replay separately checks complete file equality. |

Supply `CASES` as a directory or archive path. Running the first command without a helper only validates inputs. The full legacy checks additionally use libjpeg-turbo's jpegtran. The test host uses 3.2.1.

```sh
python3 bench/maximum/replay.py "$CASES"
python3 bench/maximum/replay.py "$CASES" --binary "$PIX016" --report "$W/reference.csv"
python3 bench/maximum/replay.py "$CASES" --binary "$PIX017" --report "$W/regression.csv"
python3 bench/maximum/summary.py "$W/singles.csv" --regression "$W/regression.csv" --reference "$W/reference.csv"
python3 bench/maximum/layouts.py "$W/generated"
python3 bench/maximum/replay.py "$W/generated" --suite crafted --binary "$PIX017" --report "$W/layout.csv"
python3 bench/maximum/limits.py "$PIX017"
python3 bench/maximum/test_summary.py
```

[limits.py](limits.py) separately checks two valid 8-bit RGB and RGBA files at or near the new 192 MiB scanline limit, one image protected against rewriting and nine expected rejections. These synthetic boundary checks, validator tests and repeated batch outputs are excluded from the distinct-input count.
