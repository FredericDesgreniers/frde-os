fn filled() {
    let mut w = vec![[1u8, 2, 3]; 2];
    w.fill([7; 3]); println!("{w:?}"); w[0][0] = 1; println!("{w:?}"); w.resize(5, [3; 3]); println!("{w:?}"); w[3][1] = 9; println!("{w:?}");
    let mut a = [[0u8; 3]; 3]; a.fill([5; 3]); a[1][1] = 6; println!("{a:?}"); let b = [[4u32; 2]; 3]; println!("{b:?}");
}
fn grown() {
    let mut w = vec![[1u8, 2, 3]; 2];
    w.push([4, 5, 6]); w.extend([[7; 3]; 2]); w[1][1] = 9; println!("{w:?}"); w.truncate(2); w.shrink_to_fit(); w.reserve(9); w.resize(4, [3; 3]); w.try_reserve(20).unwrap(); w.push([8; 3]); println!("{w:?} {}", w.len());
    let mut e: Vec<[u8; 2]> = Vec::new(); e.try_reserve(3).unwrap(); e.push([1, 2]); e.clear(); e.shrink_to_fit(); e.push([3, 4]); e.push([5, 6]); println!("{e:?}");
    let mut n = vec![1u32]; n.try_reserve(4).unwrap(); n.extend([2, 3]); n.clear(); n.shrink_to_fit(); n.push(4); println!("{n:?}");
}
fn main() { filled(); grown(); }
