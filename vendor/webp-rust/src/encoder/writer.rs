//! Byte-oriented writer helpers backed by `bin-rs`.

use bin_rs::io::{write_byte, write_bytes};

#[derive(Debug, Default, Clone)]
pub(crate) struct ByteWriter {
    bytes: Vec<u8>,
}

impl ByteWriter {
    /// Creates a byte writer with reserved output capacity.
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(capacity),
        }
    }

    /// Appends a single byte.
    pub(crate) fn write_byte(&mut self, value: u8) {
        write_byte(value, &mut self.bytes);
    }

    /// Appends an arbitrary byte slice.
    pub(crate) fn write_bytes(&mut self, values: &[u8]) {
        write_bytes(values, &mut self.bytes);
    }

    /// Finishes the writer and returns the accumulated bytes.
    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}
