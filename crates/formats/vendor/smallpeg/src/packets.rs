//! Reuse complete progressive entropy packets within one image only.
//! Every saved AC packet starts with its own Huffman definition, followed by
//! one SOS and its padded, stuffed entropy bytes. Hence no dictionary from a
//! previous scan or another plan can be needed to decode it.
use super::{AcBand, HuffTable, Tuning};
use std::collections::HashMap;

const AC_LIMIT: usize = 16 << 20;
const DC_LIMIT: usize = 4 << 20;

struct Packet {
    bytes: Box<[u8]>,
    table: HuffTable,
    payload_bits: u64,
    tuning: Tuning,
}

// In a freshly defined AC segment the table selector is the first DHT field.
// The following SOS names that same AC slot. Neither byte is entropy coded.
fn select_slot(bytes: &mut [u8], table: &HuffTable, slot: u8) {
    debug_assert_eq!(&bytes[..2], &[0xff, 0xc4]);
    let sos = 21 + table.values.len();
    debug_assert_eq!(&bytes[sos..sos + 2], &[0xff, 0xda]);
    bytes[4] = 0x10 | slot;
    bytes[sos + 6] = slot;
}

#[derive(Default)]
pub(super) struct Bank {
    used: usize,
    ac: HashMap<AcBand, Packet>,
    plans: Vec<Vec<AcBand>>,
    dc: Option<(usize, Vec<u8>)>,
}

#[derive(Default)]
pub(super) struct Script {
    pub ac: Vec<AcBand>,
    dc: Vec<u8>,
    count: usize,
}

impl Script {
    pub fn record_dc(&mut self, data: &[u8]) {
        if self.dc.len() + data.len() > DC_LIMIT {
            self.count = usize::MAX;
        } else if self.count != usize::MAX {
            self.dc.extend_from_slice(data);
            self.count += 1;
        }
    }
}

impl Bank {
    pub fn load(
        &self,
        key: AcBand,
        tuning: Tuning,
        slot: usize,
        original: &HuffTable,
    ) -> Option<(Vec<u8>, u64, HuffTable, bool)> {
        let packet = self.ac.get(&key)?;
        // A different tuning policy can start from an untuned packet, but
        // must still do its own search. Never substitute another tuned result.
        let exact = packet.tuning == tuning;
        if !exact && packet.table.codes != original.codes {
            return None;
        }
        let mut bytes = packet.bytes.to_vec();
        select_slot(&mut bytes, &packet.table, slot as u8);
        Some((bytes, packet.payload_bits, packet.table.clone(), exact))
    }

    pub fn save(
        &mut self,
        key: AcBand,
        tuning: Tuning,
        table: &HuffTable,
        bytes: &[u8],
        payload_bits: u64,
    ) {
        let old = self.ac.get(&key).map_or(0, |p| p.bytes.len());
        if (old != 0 && old < bytes.len()) || self.used - old + bytes.len() > AC_LIMIT {
            return;
        }
        let mut copy = Box::<[u8]>::from(bytes);
        select_slot(&mut copy, table, 0);
        self.used = self.used - old + bytes.len();
        self.ac.insert(
            key,
            Packet {
                bytes: copy,
                table: table.clone(),
                payload_bits,
                tuning,
            },
        );
    }

    pub fn finish(&mut self, script: Script) {
        if script.count <= 96
            && self
                .dc
                .as_ref()
                .is_none_or(|(_, best)| script.dc.len() < best.len())
        {
            self.dc = Some((script.count, script.dc));
        }
        self.plans.push(script.ac);
    }

    // Only split where no first scan or refinement in that script straddles
    // the boundary. All coefficients in each interval arrive with their whole
    // bit-plane chain, in the order already established by the original plan.
    fn component(&self, ci: usize) -> Option<Vec<AcBand>> {
        let mut cost = [usize::MAX; 65];
        let mut path: [Option<(usize, Vec<AcBand>)>; 65] = std::array::from_fn(|_| None);
        cost[1] = 0;
        for start in 1..=63 {
            if cost[start] == usize::MAX {
                continue;
            }
            for plan in &self.plans {
                let bands = || plan.iter().filter(|b| b.ci == ci);
                if bands().any(|b| b.ss < start && start <= b.se) {
                    continue;
                }
                let mut end = start;
                loop {
                    let through = bands().filter(|b| b.ss <= end).map(|b| b.se).max()?;
                    if through <= end {
                        break;
                    }
                    end = through;
                }
                let group: Vec<_> = bands()
                    .filter(|b| start <= b.ss && b.se <= end)
                    .copied()
                    .collect();
                if group.is_empty() {
                    continue;
                }
                let Some(price) = group.iter().try_fold(cost[start], |sum, b| {
                    sum.checked_add(self.ac.get(b)?.bytes.len())
                }) else {
                    continue;
                };
                if price < cost[end + 1] {
                    cost[end + 1] = price;
                    path[end + 1] = Some((start, group));
                }
            }
        }
        let mut selected = Vec::new();
        let mut pos = 64;
        while pos > 1 {
            let (start, group) = path[pos].take()?;
            selected.push(group);
            pos = start;
        }
        Some(selected.into_iter().rev().flatten().collect())
    }

    pub fn compose(&self, components: usize, mut out: Vec<u8>) -> Option<Vec<u8>> {
        let (dc_count, dc_bytes) = self.dc.as_ref()?;
        let mut selected = Vec::new();
        for ci in 0..components {
            selected.extend(self.component(ci)?);
        }
        if selected.len() + dc_count > 96 {
            return None;
        }
        out.extend_from_slice(dc_bytes);
        for key in selected {
            out.extend_from_slice(&self.ac.get(&key)?.bytes);
        }
        out.extend_from_slice(&[0xff, 0xd9]);
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::huffman::{build_huff_table, emit_dht};

    fn band(ss: usize, se: usize, al: u8, refinement: bool) -> AcBand {
        AcBand {
            ci: 0,
            ss,
            se,
            al,
            refinement,
        }
    }

    fn table() -> HuffTable {
        let mut hist = [0; 256];
        hist[0] = 100;
        hist[1] = 40;
        build_huff_table(&hist)
    }

    fn packet(h: &HuffTable, size: usize) -> Vec<u8> {
        let mut bytes = vec![];
        emit_dht(&mut bytes, 1, 0, h);
        bytes.extend([0xff, 0xda, 0, 8, 1, 1, 0, 1, 63, 0]);
        bytes.resize(bytes.len() + size, 42);
        bytes
    }

    #[test]
    fn only_dht_and_sos_selectors_change_when_loading() {
        let mut bank = Bank::default();
        let k = band(1, 63, 0, false);
        let h = table();
        let original = packet(&h, 110);
        bank.save(k, Tuning::Sample, &h, &original, 123);
        let (mut remapped, payload, _, exact) = bank.load(k, Tuning::Sample, 3, &h).unwrap();
        assert!(exact);
        assert_eq!(payload, 123);
        assert_eq!(remapped[4], 0x13);
        assert_eq!(remapped[21 + h.values.len() + 6], 3);
        select_slot(&mut remapped, &h, 0);
        assert_eq!(remapped, original);
        let (_, _, _, exact) = bank.load(k, Tuning::Prefix, 0, &h).unwrap();
        assert!(!exact);
        let mut different = h.clone();
        different.codes.swap(0, 1);
        assert!(bank.load(k, Tuning::Prefix, 0, &different).is_none());
        assert!(
            bank.load(band(1, 63, 0, true), Tuning::Sample, 0, &h)
                .is_none()
        );
        bank.used = AC_LIMIT;
        bank.save(band(1, 31, 0, false), Tuning::Off, &h, &original, 10);
        assert_eq!(bank.ac.len(), 1);
    }

    #[test]
    fn interval_selection_cannot_orphan_refinement_scans() {
        let h = table();
        let mut bank = Bank::default();
        let low = band(1, 30, 1, false);
        let refine = band(1, 30, 0, true);
        let high = band(31, 63, 0, false);
        let alt_low = band(1, 30, 0, false);
        let alt_high = band(31, 63, 1, false);
        let alt_ref = band(31, 63, 0, true);
        // A refinement spanning two first scans makes both inseparable.
        let crossing = band(1, 63, 0, true);
        bank.plans = vec![
            vec![low, high, refine],
            vec![alt_low, alt_high, alt_ref],
            vec![low, alt_high, crossing],
        ];
        for (k, size) in [
            (low, 1),
            (refine, 2),
            (high, 1000),
            (alt_low, 1000),
            (alt_high, 1),
            (alt_ref, 2),
            (crossing, 1500),
        ] {
            bank.save(k, Tuning::Off, &h, &packet(&h, size), 0);
        }
        assert!(bank.component(0).unwrap() == [low, refine, alt_high, alt_ref]);
        bank.dc = Some((93, vec![]));
        assert!(bank.compose(1, vec![]).is_none());
        // Missing cache entries may remove complete edges, never an individual
        // plane from a selected chain.
        bank.ac.remove(&alt_ref);
        assert!(bank.component(0).unwrap() == [low, refine, high]);
    }
}
