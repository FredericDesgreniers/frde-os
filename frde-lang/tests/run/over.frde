// Every way to write over a number in a field without its name. Whoever knows what is in a field has to notice each of
// them, or it would say here that the number is small. Each way has types of its own, so that none opens them for another.
trait Any {}
impl<T> Any for T {}
union Two<A, B> { a: std::mem::ManuallyDrop<A>, b: std::mem::ManuallyDrop<B> }
macro_rules! run { ($n:ident $h:ident $x:ident $how:expr) => {
    #[inline(never)] #[allow(unused_unsafe)]
    unsafe fn over($h: &mut H, $x: usize) { unsafe { $how } }
    #[inline(never)]
    pub fn run(x: usize) -> bool {
        let mut h = new();
        let before = small(&h);
        unsafe { over(&mut h, x) }
        before && !small(&h)
    }
} }
macro_rules! ways { ($($n:ident $h:ident $x:ident $how:expr;)*) => {
    $(mod $n {
        pub mod plain {
            pub struct H { a: usize, b: usize }
            fn new() -> H { H { a: 1, b: 1 } }
            #[inline(never)] fn small(h: &H) -> bool { h.a < 4 && h.b < 4 }
            run!($n $h $x $how);
        }
        pub mod inside {
            pub struct P(usize);
            pub struct H { l: ([P; 1], P) }
            fn new() -> H { H { l: ([P(1)], P(1)) } }
            #[inline(never)] fn small(h: &H) -> bool { h.l.0[0].0 < 4 && h.l.1.0 < 4 }
            run!($n $h $x $how);
        }
        pub mod bytes {
            #[derive(Clone, Copy)] pub struct B { a: u8 }
            #[repr(align(8))] pub struct H([B; size_of::<usize>() * 2]);
            fn new() -> H { H([B { a: 1 }; size_of::<usize>() * 2]) }
            #[inline(never)] fn small(h: &H) -> bool { h.0[1].a < 4 && h.0[6].a < 4 }
            run!($n $h $x $how);
        }
    })*
    fn main() {
        let x = usize::MAX / 255 * (200 + std::env::args().count() % 9);
        $(println!("{} {} {} {}", stringify!($n), $n::plain::run(x), $n::inside::run(x), $n::bytes::run(x));)*
    }
} }
ways! {
    array h x *(h as *mut H as *mut [usize; 2]) = [x; 2];
    bytes h x { let p = h as *mut H as *mut u8; for i in 0..size_of::<H>() { *p.add(i) = x.to_ne_bytes()[i % size_of::<usize>()] } };
    nothing h x { let p = h as *mut H as *mut (); *(p as *mut [usize; 2]) = [x; 2] };
    number h x { let p = h as *mut H as usize; *(p as *mut [usize; 2]) = [x; 2] };
    cast h x { let p = (h as *mut H).cast::<usize>(); p.write(x); p.add(1).write(x) };
    non_null h x *std::ptr::NonNull::from(h).cast::<[usize; 2]>().as_ptr() = [x; 2];
    transmuted_address h x { let p: &mut [usize; 2] = std::mem::transmute(h); *p = [x; 2] };
    transmuted_to_number h x { let p: usize = std::mem::transmute(h); *(p as *mut [usize; 2]) = [x; 2] };
    transmuted_value h x *h = std::mem::transmute::<[usize; 2], H>([x; 2]);
    read h x { let l = [x; 2]; *h = std::ptr::read(&l as *const [usize; 2] as *const H) };
    copied h x { let l = [x; 2]; std::ptr::copy_nonoverlapping(l.as_ptr() as *const u8, h as *mut H as *mut u8, size_of::<H>()) };
    list_of_bytes h x { let l = std::slice::from_raw_parts_mut(h as *mut H as *mut u8, size_of::<H>()); for (i, c) in l.iter_mut().enumerate() { *c = x.to_ne_bytes()[i % size_of::<usize>()] } };
    filled h x std::ptr::write_bytes(h as *mut H, x as u8, 1);
    overlaid h x { let mut u = crate::Two::<*mut [usize; 2], *mut H> { b: std::mem::ManuallyDrop::new(h as *mut H) }; **u.a = [x; 2] };
    overlaid_value h x { let mut u = crate::Two { a: std::mem::ManuallyDrop::new([x; 2]) }; *h = std::mem::ManuallyDrop::into_inner(u.b) };
    dynamic h x { let d: &mut dyn crate::Any = h; *(d as *mut dyn crate::Any as *mut [usize; 2]) = [x; 2] };
    transmuted_dyn h x { let d: &mut dyn crate::Any = h; let p: (*mut [usize; 2], usize) = std::mem::transmute(d); *p.0 = [x; 2] };
    function h x { fn f(p: &mut [usize; 2], x: usize) { *p = [x; 2] } let f: fn(&mut H, usize) = std::mem::transmute(f as fn(&mut [usize; 2], usize)); f(h, x) };
    result h x { fn f(x: usize) -> Box<[usize; 2]> { Box::new([x; 2]) } let f: fn(usize) -> Box<H> = std::mem::transmute(f as fn(usize) -> Box<[usize; 2]>); *h = *f(x) };
    boxed h x { let b = Box::into_raw(Box::new([x; 2])); *h = *Box::from_raw(b as *mut H) };
    listed h x { let mut l: Vec<H> = std::mem::transmute(vec![[x; 2]]); *h = l.pop().unwrap() };
    cell h x { let p = h as *mut H as *const std::cell::Cell<usize>; (*p).set(x); (*p.add(1)).set(x) };
    generic h x { fn g<T>(t: &mut T, x: usize) { let p = t as *mut T as *mut usize; for i in 0..size_of::<T>() / size_of::<usize>() { unsafe { *p.add(i) = x } } } g(h, x) };
    uninit h x { let mut m = std::mem::MaybeUninit::<H>::uninit(); *(m.as_mut_ptr() as *mut [usize; 2]) = [x; 2]; *h = m.assume_init() };
    address_of_address h x { let mut p = h as *mut H; let q = &mut p as *mut *mut H as *mut *mut [usize; 2]; **q = [x; 2] };
}
