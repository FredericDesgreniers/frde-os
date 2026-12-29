#[derive(Clone, Copy, Debug)]
struct P { a: [u64; 4], b: (u32, u32) }
#[inline(never)]
fn g(a: &[u64; 4]) -> [u64; 4] { let mut r = [a[3], 0, 0, 0]; r[1] = a[2]; r[2] = a[1]; r[3] = a[0]; r }
#[inline(never)]
fn h(p: &P) -> P { P { a: [p.a[3], p.a[2], p.a[1], p.a[0]], b: (p.b.1, p.b.0) } }
fn main() {
    let mut x = [1u64, 2, 3, 4];
    x = g(&x);
    println!("{:?}", x);
    let mut p = P { a: x, b: (1, 2) };
    p = h(&p);
    println!("{:?}", p);
    let r = &p;
    p = P { a: [r.a[1], r.a[0], r.a[3], r.a[2]], b: (r.b.1, r.b.0) };
    println!("{:?}", p);
    p.b = (p.b.1, p.b.0);
    p.a = [p.a[1], p.a[0], p.a[3], p.a[2]];
    println!("{:?}", p);
    let mut v = vec![p];
    v[0] = h(&v[0]);
    v[0].a = g(&v[0].a);
    println!("{:?}", v);
}
