// Short texts that are compared as numbers.
fn kind(s: &str) -> u32 { match s { "a" => 1, "do" => 2, "for" => 3, "else" => 4, "while" => 5, "return" => 6, "typeof " => 7, "function" => 8, "undefined" => 9, "sixteen letters." => 16, "" => 0, _ => 99 } }
fn main() {
    let all = ["a", "do", "for", "else", "while", "return", "typeof ", "function", "undefined", "sixteen letters.", "", "b", "dp", "fos", "elsf", "whale", "retudn", "typeOf ", "functiom", "undefimed", "sixteen letterz.", "sixteem letters."];
    for a in all { print!("{} ", kind(a)); }
    println!();
    for a in all { for b in all { print!("{}", (a == b) as u8 + (a < b) as u8 * 2 + (a.as_bytes() == b.as_bytes()) as u8 * 4); } println!(); }
    let x = [1u8, 2, 3]; let y = [1u8, 2, 4]; println!("{} {}", x == y, x != y);
}
