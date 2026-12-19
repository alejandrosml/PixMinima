// SPDX-License-Identifier: MIT
// Derived from webp-rust 0.5.0, Copyright (c) 2026 MITH@mmk.
// See LICENSE and the original revision and checksum in Cargo.toml.
//
// PixMinima keeps only the still lossless encoder and raw VP8L entry point.
// Its local changes reuse matching spans and color-cache parses, bound the
// ranked candidate set and omit dominated copy ranges during traceback.
// This is a private dependency, not a compatible replacement for the full crate.
#![forbid(unsafe_code)]

pub mod encoder;
pub use encoder::LosslessEncodingConfig;
