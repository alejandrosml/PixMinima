use super::*;
use std::cell::{Cell, RefCell};
use zenzop::{BlockType, Options};

fn options() -> Options {
    let mut opts = Options::default();
    opts.enhanced = true;
    opts.iteration_count = NonZeroU64::MIN;
    opts
}

// Exercise stored blocks, cross-boundary matches and runs. The copied
// bytes 32749 positions away would disappear with a reset dictionary.
fn mixed(len: usize) -> Vec<u8> {
    let mut data = Vec::with_capacity(len);
    let mut state = 0x1234_5678u32;
    for i in 0..len {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let byte = if i >= 32749 {
            data[i - 32749]
        } else if i % 9000 < 7200 {
            state as u8
        } else {
            91
        };
        data.push(byte);
    }
    data
}

#[test]
fn same_stream_across_dictionary_and_chunk_boundaries() {
    let input = mixed(65_539);
    for (len, chunk) in [
        (0, 257),
        (257, 257),
        (258, 257),
        (2048, 512),
        (32_767, 8192),
        (32_768, 8192),
        (32_769, 8192),
        (65_539, 32769),
    ] {
        let data = &input[..len];
        let reference = encode_zlib(data, options(), chunk).unwrap();
        assert_eq!(inflate(&reference, len).unwrap(), data);
        let grants = if len > 8192 {
            &[4][..]
        } else {
            &[0, 1, 2, 4, usize::MAX][..]
        };
        for &grant in grants {
            let caller = std::thread::current().id();
            let requests = RefCell::new(Vec::new());
            let stream = encode_zlib_with_budget(
                data,
                options(),
                chunk,
                Some(&trials::Workers::new(
                    &|n, size| {
                        assert_eq!(std::thread::current().id(), caller);
                        assert_eq!(size, PngWork::Chunk(chunk));
                        assert!((1..=8).contains(&n));
                        requests.borrow_mut().push(n);
                        grant
                    },
                    None,
                )),
            )
            .unwrap();
            assert_eq!(stream, reference, "len={len} chunk={chunk} grant={grant}");
            let calls = requests.into_inner();
            assert_eq!(calls.is_empty(), len <= chunk);
            if grant > 1 && len > chunk {
                assert_eq!(calls.last(), Some(&1));
            }
        }
    }
}

#[test]
fn classic_chunks_preserve_short_tail_and_dictionary() {
    let mut opts = options();
    opts.enhanced = false;
    opts.maximum_block_splits = 32;
    let chunk = 256 * 1024;
    let data = mixed(chunk * 2 + 23);
    let reference = encode_zlib(&data, opts, chunk).unwrap();
    let calls = RefCell::new(Vec::new());
    let grant = |n, work| {
        calls.borrow_mut().push((n, work));
        n
    };
    let workers = trials::Workers::new(&grant, None);
    let stream = encode_zlib_with_budget(&data, opts, chunk, Some(&workers)).unwrap();
    assert_eq!(
        calls.into_inner(),
        [(3, PngWork::Chunk(chunk)), (1, PngWork::Chunk(chunk))]
    );
    assert_eq!(stream, reference);
    assert_eq!(inflate(&stream, data.len()).unwrap(), data);
}

#[test]
fn stored_header_after_each_possible_bit_offset() {
    let mut offsets = [false; 8];
    for high in 0..8 {
        // A fixed block with 96 distinct literals uses 10 header/EOB bits
        // and one extra bit for each literal >= 144. The next 96 literals
        // favor a stored block. It must align from the *incoming* offset.
        let mut data: Vec<u8> = (0..96).collect();
        for (i, byte) in data[..high].iter_mut().enumerate() {
            *byte = 248 + i as u8;
        }
        data.extend(144..240);
        data.extend(0..96);
        let expected = encode_zlib(&data, options(), 96).unwrap();
        let deflate = &expected[2..];
        assert_eq!(deflate[0] & 7, 2);
        let end = 10 + 96 * 8 + high;
        let bits = u16::from_le_bytes(deflate[end / 8..][..2].try_into().unwrap());
        assert_eq!((bits >> (end % 8)) & 7, 0);
        offsets[end % 8] = true;
        let pool = trials::Workers::new(&|n, _| n, None);
        let actual = encode_zlib_with_budget(&data, options(), 96, Some(&pool)).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(inflate(&actual, data.len()).unwrap(), data);
    }
    assert!(offsets.into_iter().all(|seen| seen));
}

#[test]
#[ignore = "extended release QA for stored blocks, mixed block types and short final chunks"]
fn many_chunk_shapes_are_byte_identical() {
    let mut state = 0x7be6_4a39u32;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state
    };
    for i in 0..128 {
        let size = [
            1, 7, 97, 4095, 8192, 32767, 32768, 32769, 65535, 65536, 65537, 131072,
        ][i % 12];
        let len = (2 + random() as usize % 5) * size + random() as usize % size;
        let mut data: Vec<u8> = (0..len).map(|_| random() as u8).collect();
        for block in data.chunks_mut(size) {
            let cut = random() as usize % block.len();
            match random() % 5 {
                0 => block.fill(0),
                1 => block[..cut].fill(0xff),
                2 => block[cut..].fill(1),
                3 => {
                    for (j, b) in block.iter_mut().enumerate() {
                        *b = (j % 213) as u8;
                    }
                }
                _ => (),
            }
        }
        let mut opts = options();
        opts.enhanced = i % 2 == 0;
        let reference = encode_zlib(&data, opts, size).unwrap();
        let grants = Cell::new(1 + i % 8);
        let callback = |n: usize, _| {
            if n > 1 {
                grants.set(1 + grants.get() % 8);
            }
            n.min(grants.get())
        };
        let pool = trials::Workers::new(&callback, None);
        let result = encode_zlib_with_budget(&data, opts, size, Some(&pool)).unwrap();
        assert!(reference == result, "case {i} chunk {size} bytes {len}");
        assert!(inflate(&result, data.len()).unwrap() == data);
    }
}

#[test]
fn a_new_grant_may_shrink_or_grow_between_waves() {
    let data = mixed(30 * 257 + 19);
    let mut opts = options();
    opts.enhanced = false;
    let grants = Cell::new(0);
    let reserved = Cell::new(false);
    let encoded = encode_zlib_with_budget(
        &data,
        opts,
        257,
        Some(&trials::Workers::new(
            &|n, _| {
                if n == 1 {
                    reserved.set(false);
                    return 1;
                }
                assert!(!reserved.get());
                let index = grants.get();
                grants.set(index + 1);
                let grant = [4, 1, 2, 4][index.min(3)].min(n);
                reserved.set(grant > 1);
                grant
            },
            None,
        )),
    )
    .unwrap();
    assert!(grants.get() >= 4);
    assert!(!reserved.get());
    assert_eq!(encoded, encode_zlib(&data, opts, 257).unwrap());
    assert_eq!(inflate(&encoded, data.len()).unwrap(), data);
}

#[test]
fn non_dynamic_streams_need_no_helpers() {
    let data = mixed(513);
    for kind in [BlockType::Fixed, BlockType::Uncompressed] {
        let mut opts = options();
        opts.block_type = kind;
        let stream = encode_zlib_with_budget(
            &data,
            opts,
            128,
            Some(&trials::Workers::new(&|_, _| unreachable!(), None)),
        )
        .unwrap();
        assert_eq!(stream, encode_zlib(&data, opts, 128).unwrap());
        assert_eq!(inflate(&stream, data.len()).unwrap(), data);
    }
}

#[test]
fn cancelling_after_one_wave_discards_partial_output_and_releases_workers() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let cancel = AtomicBool::new(false);
    let calls = RefCell::new(Vec::new());
    let grant = |n: usize, work| {
        assert_eq!(work, PngWork::Chunk(512));
        calls.borrow_mut().push(n);
        if n == 1 {
            cancel.store(true, Ordering::Release);
        }
        n.min(2)
    };
    let workers = trials::Workers::new(&grant, Some(&cancel));
    let result = encode_zlib_with_budget(&mixed(5120), options(), 512, Some(&workers));
    assert!(result.is_err());
    let requests = calls.into_inner();
    assert_eq!(requests.len(), 2);
    assert!(requests[0] > 1);
    assert_eq!(requests[1], 1);
}

#[test]
fn cancellation_never_returns_an_earlier_winner() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let cancel = AtomicBool::new(false);
    let data = png(&header(80, 72, 8, 2, 0), &[], &[0; 241 * 72]);
    let grant = |_, _| {
        cancel.store(true, Ordering::Release);
        1
    };
    assert!(optimize_maximum_with_budget(&data, None, &grant, Some(&cancel)).is_err());
    assert!(cancel.load(Ordering::Acquire));
    assert!(
        optimize_maximum_with_budget(&data, None, &|_, _| unreachable!(), Some(&cancel)).is_err()
    );
}

#[test]
fn a_failing_writer_stops_before_requesting_another_wave() {
    let mut sink = [0; 1];
    let calls = Cell::new(0);
    let result = zenzop::deflate_chunks(
        options(),
        &mixed(4096),
        NonZeroUsize::new(512).unwrap(),
        &mut sink[..],
        &zenzop::Unstoppable,
        |n| {
            calls.set(calls.get() + 1);
            n.min(2)
        },
    );
    assert!(matches!(
        result.unwrap_err().kind(),
        zenzop::ErrorKind::WriteZero
    ));
    assert_eq!(calls.get(), 1);
}

#[test]
fn cancellable_filter_ranking_matches_the_one_shot_stream() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let cancel = AtomicBool::new(false);
    let workers = trials::Workers::new(&trials::serial, Some(&cancel));
    let stop = Some(workers.stop());
    let data = mixed(131_079);
    for level in [6, 9] {
        for len in [0, 1, 257, 32767, 32768, 32769, 65535, data.len()] {
            let input = &data[..len];
            let expected = compress_to_vec_zlib(input, level);
            assert_eq!(maximum::rank_stream(input, level, stop), Some(expected));
        }
    }
    cancel.store(true, Ordering::Release);
    assert!(maximum::rank_stream(&data, 9, stop).is_none());
}

#[test]
fn parallel_ranking_preserves_duplicates_ties_and_verification() {
    let h = Header {
        width: 79,
        height: 45,
        color: 2,
        depth: 8,
        interlaced: false,
    };
    let raw = mixed(h.width * h.height * 3);
    let mut filtered = Vec::new();
    for row in raw.chunks(h.width * 3) {
        filtered.push(0);
        filtered.extend(row);
    }
    let samples = Samples::decode(h, &filtered, None).unwrap();
    let strategies = [
        Strategy::Original,
        Strategy::Fixed(0),
        Strategy::Fixed(1),
        Strategy::Fixed(2),
        Strategy::Fixed(1),
        Strategy::Runs,
        Strategy::Entropy,
        Strategy::Fixed(4),
        Strategy::PairEntropy,
        Strategy::ContextEntropy,
        Strategy::Original,
    ];
    let candidate = |s| {
        if s == Strategy::Original {
            Cow::Borrowed(filtered.as_slice())
        } else {
            Cow::Owned(samples.filtered(s))
        }
    };
    let run = |pool: Option<&trials::Workers<'_>>| {
        let mut best = vec![0u8; filtered.len() * 2];
        let trials = rank(
            &strategies,
            candidate,
            Search::Thorough,
            &filtered,
            &samples,
            &mut best,
            pool,
        );
        let verified = inflate(&best, filtered.len()).unwrap();
        assert_eq!(Samples::decode(h, &verified, None).unwrap().bytes, raw);
        let rows: Vec<_> = trials
            .into_iter()
            .map(|t| (t.strategy, t.size, t.signature, t.rows))
            .collect();
        (rows, best)
    };
    let expected = run(None);
    assert_eq!(expected.0[0].0, Strategy::Original);
    assert!(expected.0.len() <= strategies.len() - 3);
    for grant in [0, 1, 2, 3, 4, usize::MAX] {
        let calls = RefCell::new(Vec::new());
        let result = run(Some(&trials::Workers::new(
            &|n, work| {
                assert_eq!(work, PngWork::Filter(filtered.len()));
                calls.borrow_mut().push(n);
                grant
            },
            None,
        )));
        assert_eq!(result, expected);
        if grant > 1 {
            assert_eq!(calls.into_inner().last(), Some(&1));
        }
    }
}
