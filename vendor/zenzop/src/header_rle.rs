//! Compute exact precode costs from run histograms, preserving the original
//! flag combinations. The final bit writer still resolves ties as before.
use crate::katajainen::{HuffmanScratch, length_limited_code_lengths_into};

// A tree contains at most 286 literal/length and 30 distance codes.
type Counts = [u16; 19];

#[derive(Default)]
struct Profile {
    plain: Counts,
    repeated: Counts,
    sevens: u16,
    eights: [u16; 16],
}

// Identical repeated codes are emitted in full groups of capacity; the
// last group is absorbed only when long enough for that repeat symbol.
#[inline]
fn take_groups(n: &mut u16, minimum: u16, capacity: u16) -> u16 {
    let extra = *n % capacity;
    let groups = *n / capacity + u16::from(extra >= minimum);
    *n = if extra < minimum { extra } else { 0 };
    groups
}

impl Profile {
    // All lengths, including zero residues, can use code 16. The two
    // special policies are deltas from that common encoding.
    #[inline]
    fn push(&mut self, symbol: usize, n: u16) {
        self.plain[symbol] += n;
        if n < 4 {
            self.repeated[symbol] += n;
        } else {
            let mut extra = n - 1;
            self.repeated[16] += take_groups(&mut extra, 3, 6);
            self.repeated[symbol] += extra + 1;
            self.sevens += u16::from(n == 7);
            self.eights[symbol] += u16::from(n == 8);
        }
    }

    fn zeroes(&mut self, mut n: u16, policy: usize) {
        if policy & 2 != 0 {
            self.plain[18] += take_groups(&mut n, 11, 138);
        }
        if policy & 1 != 0 {
            self.plain[17] += take_groups(&mut n, 3, 10);
        }
        self.push(0, n);
    }
}

fn bits(counts: Counts, scratch: &mut HuffmanScratch) -> usize {
    const ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let histogram = counts.map(usize::from);
    let mut lengths = [0; 19];
    length_limited_code_lengths_into(&histogram, 7, scratch, &mut lengths);
    let used = ORDER
        .iter()
        .rposition(|&i| histogram[i] > 0)
        .map_or(4, |i| (i + 1).max(4));
    let payload: usize = histogram
        .iter()
        .zip(lengths)
        .map(|(n, len)| n * len as usize)
        .sum();
    14 + 3 * used + payload + histogram[16] * 2 + histogram[17] * 3 + histogram[18] * 7
}

pub(super) fn minimum(
    ll: &[u32],
    dist: &[u32],
    enhanced: bool,
    scratch: &mut HuffmanScratch,
) -> usize {
    let ln = ll[..286]
        .iter()
        .rposition(|&v| v != 0)
        .map_or(257, |i| (i + 1).max(257));
    let dn = dist[..30]
        .iter()
        .rposition(|&v| v != 0)
        .map_or(1, |i| i + 1);
    // Runs may cross from the literal/length tree into the distance tree.
    let mut joined = [0u8; 316];
    for (out, len) in joined.iter_mut().zip(ll[..ln].iter().chain(&dist[..dn])) {
        *out = *len as u8;
    }
    let mut common = Profile::default();
    let mut zeroes: [Profile; 4] = Default::default();
    for run in joined[..ln + dn].chunk_by(|a, b| a == b) {
        let n = run.len() as u16;
        if run[0] == 0 && n >= 3 {
            for (policy, z) in zeroes.iter_mut().enumerate() {
                z.zeroes(n, policy);
            }
        } else {
            common.push(usize::from(run[0]), n);
        }
    }
    let mut seen = [[0u16; 19]; 20];
    let mut used = 0;
    let mut best = usize::MAX;
    let mut evaluate = |counts: Counts| {
        if seen[..used].contains(&counts) {
            return;
        }
        seen[used] = counts;
        used += 1;
        best = best.min(bits(counts, scratch));
    };
    for z in zeroes {
        let mut plain = common.plain;
        let mut repeated = common.repeated;
        plain[0] += z.plain[0];
        repeated[0] += z.repeated[0];
        repeated[16] += z.repeated[16];
        plain[17..].copy_from_slice(&z.plain[17..]);
        repeated[17..].copy_from_slice(&z.plain[17..]);
        evaluate(plain);
        evaluate(repeated);
        if enhanced {
            let sevens = common.sevens + z.sevens;
            if sevens > 0 {
                let mut seven = repeated;
                seven[16] += sevens;
                evaluate(seven);
            }
            let mut eight = repeated;
            for (i, &delta) in common.eights.iter().enumerate() {
                eight[i] -= delta;
                eight[16] += delta;
            }
            eight[0] -= z.eights[0];
            eight[16] += z.eights[0];
            if eight[16] != repeated[16] {
                evaluate(eight);
                if sevens > 0 {
                    eight[16] += sevens;
                    evaluate(eight);
                }
            }
        }
    }
    best
}
