use frde_db::{BlockDevice, IoError, BLOCK};
use std::{fs::File, os::unix::fs::FileExt};

pub struct Image(pub File);

impl BlockDevice for Image {
    fn blocks(&self) -> u64 {
        self.0.metadata().map_or(0, |m| m.len() / BLOCK as u64)
    }
    fn read(&mut self, block: u64, buf: &mut [u8]) -> Result<(), IoError> {
        self.0.read_exact_at(buf, block * BLOCK as u64).map_err(|_| IoError)
    }
    fn write(&mut self, block: u64, buf: &[u8]) -> Result<(), IoError> {
        self.0.write_all_at(buf, block * BLOCK as u64).map_err(|_| IoError)
    }
    fn flush(&mut self) -> Result<(), IoError> {
        self.0.sync_data().map_err(|_| IoError)
    }
}
