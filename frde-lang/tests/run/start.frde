// Hash tables start somewhere else in each program, and in each start of the same one. This one starts itself twice.
use std::{hash::{BuildHasher, RandomState}, process::Command};
fn main() {
    let of_a_new_table = || RandomState::new().hash_one(1u8);
    if std::env::args().count() > 1 { return println!("{:x} {:x}", of_a_new_table(), of_a_new_table()) }
    let me = std::env::args().next().unwrap();
    let said: Vec<String> = (0..2).map(|_| String::from_utf8(Command::new(&me).arg("again").output().unwrap().stdout).unwrap()).collect();
    let all: std::collections::BTreeSet<&str> = said.iter().flat_map(|s| s.split_whitespace()).collect();
    println!("{} different ones", all.len());
}
