#[cfg(any(test, feature = "internals"))]
pub fn adler32(bytes: &[u8]) -> u32 {
    let mut state = Adler32::new();
    state.write_slice(bytes);
    state.checksum()
}

pub(super) struct Adler32(pub(super) u32);

impl Adler32 {
    pub fn new() -> Self {
        Self(1)
    }

    pub fn checksum(&self) -> u32 {
        self.0
    }

    pub fn write_slice(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.write_scalar(bytes);
        }
    }

    fn write_scalar(&mut self, bytes: &[u8]) {
        let mut a = self.0 & 65535;
        let mut b = self.0 >> 16;
        // 5552 bytes keep both sums in u32 even for all-255 input.
        for batch in bytes.chunks(5552) {
            const N: usize = 8;
            let (chunks, tail) = batch.as_chunks::<N>();
            if !chunks.is_empty() {
                let mut columns = [0u32; N];
                let mut prior = columns;
                b += (chunks.len() * N) as u32 * a;
                for chunk in chunks {
                    let x = chunk.map(u32::from);
                    for i in 0..N {
                        prior[i] += columns[i];
                        columns[i] += x[i];
                    }
                }
                // Each later chunk adds N to the weight of every earlier byte.
                b += N as u32 * prior.iter().sum::<u32>();
                for i in 0..N {
                    a += columns[i];
                    b += (N - i) as u32 * columns[i];
                }
            }
            for &x in tail {
                a += x as u32;
                b += a;
            }
            a %= 65521;
            b %= 65521;
        }
        self.0 = a | (b << 16);
    }
}

#[test]
fn incremental_checksum_matches_scalar_at_vector_and_batch_edges() {
    let mut actual = Adler32::new();
    let mut scalar = Adler32::new();
    let (mut a, mut b) = (1u32, 0u32);
    for len in (0..=128).chain([
        255, 256, 257, 4095, 4096, 4097, 5503, 5504, 5505, 5535, 5536, 5537, 5551, 5552, 5553,
        131072,
    ]) {
        for bytes in [vec![255; len], (0..len).map(|i| i as u8).collect()] {
            let mut unaligned = vec![0];
            unaligned.extend_from_slice(&bytes);
            let bytes = &unaligned[1..];
            actual.write_slice(&bytes);
            scalar.write_scalar(&bytes);
            for &x in bytes {
                a = (a + x as u32) % 65521;
                b = (b + a) % 65521;
            }
            assert_eq!(actual.checksum(), a | b << 16);
            assert_eq!(scalar.checksum(), actual.checksum());
        }
    }
}
