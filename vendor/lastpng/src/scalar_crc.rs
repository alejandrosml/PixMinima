//! PNG checksum over chunk type and payload. The length field is excluded.
const fn table() -> [u32; 256] {
    let mut lookup = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut x = i as u32;
        let mut k = 0;
        while k < 8 {
            x = (x >> 1) ^ if x & 1 == 1 { 0xedb8_8320 } else { 0 };
            k += 1;
        }
        lookup[i] = x;
        i += 1;
    }
    lookup
}

const CRC: [u32; 256] = table();

pub(crate) struct Hasher(u32);
impl Hasher {
    pub(crate) fn new() -> Self {
        Self(u32::MAX)
    }

    pub(crate) fn update(&mut self, data: &[u8]) {
        for &byte in data {
            let index = usize::from((self.0 as u8) ^ byte);
            self.0 = CRC[index] ^ (self.0 >> 8);
        }
    }

    pub(crate) fn finalize(self) -> u32 {
        !self.0
    }
}
