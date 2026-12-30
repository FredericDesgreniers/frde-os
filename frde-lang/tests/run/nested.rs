// A comparison that was made from two others is one of the next two. The first of them stands in an earlier block, so the new one is alone in its own.
#[inline(never)]
fn within(x: u32, y: u32) -> u32 {
    let small = x < 100;
    let mut n = small as u32;
    if y > 5 {
        n += y;
    }
    if x < 200 {
        if small {
            if x < 50 {
                return n + 1000;
            }
        }
    }
    n
}
#[inline(never)]
fn told(x: u32, y: u32, out: &mut Vec<u32>) {
    let small = x < 100;
    if y > 5 {
        out.push(small as u32);
    }
    if x < 200 {
        if small {
            if x < 50 {
                out.push(x);
                return;
            }
        }
    }
    out.push(7000);
}
fn main() {
    let at = [0, 49, 50, 99, 100, 199, 200, u32::MAX];
    println!("{:?}", at.map(|x| (within(x, 1), within(x, 9))));
    let mut out = vec![];
    at.iter().for_each(|x| { told(*x, 1, &mut out); told(*x, 9, &mut out) });
    println!("{out:?}");
}
