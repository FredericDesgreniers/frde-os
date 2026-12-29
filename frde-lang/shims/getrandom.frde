//! Random numbers from the processor.
extern "C" { fn vault_random(to: *mut u8, n: usize) -> bool; }
#[derive(Debug, Clone, Copy)]
pub struct Error;
impl core::fmt::Display for Error { fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result { f.write_str("there are no random numbers") } }
pub fn fill(to: &mut [u8]) -> Result<(), Error> {
    // It writes only what it's given, all of it.
    if unsafe { vault_random(to.as_mut_ptr(), to.len()) } { Ok(()) } else { Err(Error) }
}
