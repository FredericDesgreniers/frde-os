//! Keeps the other half of a processor core idle while something is measured on this half.
fn main() {
    loop {
        unsafe {
            let t = std::arch::x86_64::_rdtsc() + 90_000;
            std::arch::asm!("tpause ecx", in("ecx") 0, in("eax") t as u32, in("edx") (t >> 32) as u32);
        }
    }
}
