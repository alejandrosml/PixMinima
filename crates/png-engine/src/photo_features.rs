//! Statistics of one bounded byte band, independent of file or codec metadata.
pub const N: usize = 18;

pub struct Scratch {
    table: Vec<u16>,
    pairs: Vec<u16>,
    used: Vec<u16>,
}

impl Scratch {
    pub fn new() -> Self {
        Self {
            table: vec![0; 1 << 14],
            pairs: vec![0; 1 << 16],
            used: Vec::new(),
        }
    }

    pub fn features(&mut self, data: &[u8]) -> [f64; N] {
        assert!((3..=32768).contains(&data.len()));
        let mut hist = [0u32; 256];
        let mut costs = [0u32; 9];
        self.table.fill(0);
        let mut pair = 0u16;
        for (i, &byte) in data.iter().enumerate() {
            hist[byte as usize] += 1;
            costs[0] += (byte as i8).unsigned_abs() as u32;
            costs[1] += u32::from((byte as i8).unsigned_abs() <= 2);
            costs[2] += u32::from(i != 0 && pair as u8 == byte);
            let triple = (u32::from(pair) << 8) | u32::from(byte);
            pair = triple as u16;
            if i != 0 {
                let v = &mut self.pairs[pair as usize];
                if *v == 0 {
                    self.used.push(pair);
                }
                *v += 1;
            }
            if i < 2 {
                continue;
            }
            let bucket = (triple.wrapping_mul(2654435761) >> 18) as usize;
            let prev = self.table[bucket] as usize;
            self.table[bucket] = i as u16;
            if prev == 0 || data[prev - 2..=prev] != data[i - 2..=i] {
                continue;
            }
            costs[3] += 1;
            costs[4] += u32::from(i - prev <= 32);
            costs[5] += u32::from(i - prev <= 512);
            if i >= 3 && prev >= 3 && data[i - 3] == data[prev - 3] {
                costs[6] += 1;
                if prev >= 5 && data[i - 5..i - 3] == data[prev - 5..prev - 3] {
                    costs[7] += 1;
                    costs[8] +=
                        u32::from(prev >= 9 && data[i - 9..i - 5] == data[prev - 9..prev - 5]);
                }
            }
        }
        let n = data.len() as f64;
        let entropy = |k: u32| {
            if k < 2 {
                0.0
            } else {
                k as f64 * (k as f64).log2()
            }
        };
        let h = n.log2() - hist.iter().map(|&v| entropy(v)).sum::<f64>() / n;
        let distinct = self.used.len();
        let sum = self
            .used
            .drain(..)
            .map(|p| entropy(u32::from(std::mem::take(&mut self.pairs[p as usize]))))
            .sum::<f64>();
        let h2 = (n - 1.).log2() - sum / (n - 1.);
        let c = costs.map(|i| f64::from(i) / n);
        [
            h,
            h2,
            h2 - h,
            n.log2(),
            hist[0] as f64 / n,
            *hist.iter().max().unwrap() as f64 / n,
            hist.iter().filter(|&&v| v != 0).count() as f64 / 256.,
            distinct as f64 / n,
            c[0],
            c[1],
            c[2],
            c[3],
            c[4],
            c[5],
            c[6],
            c[7],
            c[8],
            hist.iter().map(|&v| (f64::from(v) / n).powi(2)).sum(),
        ]
    }
}
