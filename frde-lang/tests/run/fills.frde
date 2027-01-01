// Filling with one value writes many at once, so every size, length and place has to come out as one by one, and nothing beside it.
fn look<T: Copy + PartialEq>(v: T, other: T, bad: &mut u32) {
    for n in (0..200).chain([255, 256, 257, 511, 513, 1023, 1025, 2048, 4097, 9001]) {
        for from in 0..3 {
            let mut all = vec![other; n + 5];
            all[from..from + n].fill(v);
            let right = all.iter().enumerate().all(|(i, x)| *x == if i >= from && i < from + n { v } else { other });
            *bad += !right as u32;
        }
        let mut all = vec![other];
        all.resize(n + 1, v);
        *bad += !(all[0] == other && all[1..].iter().all(|x| *x == v)) as u32;
    }
}
fn main() {
    let mut bad = 0;
    look(0x12u8, 3, &mut bad);
    look(0x1234u16, 3, &mut bad);
    look([1u8, 2, 3], [0; 3], &mut bad);
    look(0x12345678u32, 3, &mut bad);
    look(0x123456789abcdefu64, 3, &mut bad);
    look((7u32, 0x01020304u32), (0, 0), &mut bad);
    look((1u8, 0x1234u16), (0, 0), &mut bad);
    look([1u32, 2, 3], [0; 3], &mut bad);
    look(0x123456789abcdef0123456789abcdefu128, 3, &mut bad);
    println!("{bad} wrong");
}
