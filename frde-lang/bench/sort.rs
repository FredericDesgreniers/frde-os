//! A quicksort of ten million numbers, written out by hand: loops, branches and indexes.
fn sort(a: &mut [u32]) {
    if a.len() <= 16 {
        for i in 1..a.len() {
            let mut j = i;
            while j > 0 && a[j - 1] > a[j] { a.swap(j - 1, j); j -= 1; }
        }
        return;
    }
    let pivot = a[a.len() / 2];
    let (mut i, mut j) = (0, a.len() - 1);
    loop {
        while a[i] < pivot { i += 1; }
        while a[j] > pivot { j -= 1; }
        if i >= j { break }
        a.swap(i, j);
        i += 1;
        j -= 1;
    }
    let (left, right) = a.split_at_mut(i);
    sort(left);
    sort(right);
}
fn main() {
    let mut seed = 1u32;
    let mut a: Vec<u32> = (0..10_000_000).map(|_| { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed }).collect();
    sort(&mut a);
    println!("{} {} {}", a[0], a[a.len() / 2], a.windows(2).all(|w| w[0] <= w[1]));
}
