//! Makes the content of history's records smaller.
use alloc::{boxed::Box, vec::Vec};
use miniz_oxide::{
    deflate::{
        compress_to_vec,
        core::{compress_to_output, CompressionStrategy, CompressorOxide, TDEFLFlush},
    },
    inflate::decompress_to_vec_with_limit,
    DataFormat,
};

/// How hard to look for repetition, from 1 to 10.
const LEVEL: u8 = 5;

/// Packs content a piece at a time, since a whole record takes a while.
pub struct Packer {
    deflate: Box<CompressorOxide>,
    out: Vec<u8>,
    raw: usize,
}

impl Default for Packer {
    fn default() -> Packer {
        let deflate = CompressorOxide::with_params(DataFormat::Raw, LEVEL, CompressionStrategy::Default, 15);
        Packer { deflate: Box::new(deflate), out: Vec::new(), raw: 0 }
    }
}

impl Packer {
    fn feed(&mut self, bytes: &[u8], flush: TDEFLFlush) {
        let out = &mut self.out;
        compress_to_output(&mut self.deflate, bytes, flush, |b| {
            out.extend_from_slice(b);
            true
        });
        self.raw += bytes.len();
    }
    pub fn add(&mut self, bytes: &[u8]) {
        self.feed(bytes, TDEFLFlush::None);
    }
    /// The size of what was added, before packing.
    pub fn len(&self) -> usize {
        self.raw
    }
    pub fn is_empty(&self) -> bool {
        self.raw == 0
    }
    /// What was added, packed. After this it starts again with nothing.
    pub fn finish(&mut self) -> Packed {
        self.feed(&[], TDEFLFlush::Finish);
        self.deflate.reset();
        Packed { raw: core::mem::take(&mut self.raw) as u32, bytes: core::mem::take(&mut self.out) }
    }
}

/// Content, packed.
#[derive(Clone, Debug, Default)]
pub struct Packed {
    pub(crate) bytes: Vec<u8>,
    /// The size before it was packed.
    pub(crate) raw: u32,
}

impl Packed {
    pub fn of(bytes: &[u8]) -> Packed {
        let mut p = Packer::default();
        p.add(bytes);
        p.finish()
    }
    /// The same in fewer bytes, if there's a way. It takes longer.
    pub fn tighter(self) -> Packed {
        let Some(raw) = self.open() else { return self };
        let bytes = compress_to_vec(&raw, 10);
        if bytes.len() < self.bytes.len() { Packed { bytes, ..self } } else { self }
    }
    pub fn open(&self) -> Option<Vec<u8>> {
        if self.bytes.is_empty() {
            return Some(Vec::new());
        }
        decompress_to_vec_with_limit(&self.bytes, self.raw as usize).ok()
    }
}
