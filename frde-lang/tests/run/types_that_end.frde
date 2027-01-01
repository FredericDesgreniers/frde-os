mod itself_behind_an_address {
    trait G { type N; } struct S<T: G>(u32, T::N); struct X; impl G for X { type N = Option<Box<S<X>>>; } struct Y; impl G for Y { type N = Vec<S<Y>>; }
    fn sum(s: &S<X>) -> u32 { s.0 + s.1.as_ref().map_or(0, |n| sum(n)) } fn all(s: &S<Y>) -> u32 { s.0 + s.1.iter().map(all).sum::<u32>() }
    pub fn run() { println!("{} {} {}", sum(&S(1, Some(Box::new(S(2, None))))), all(&S(1, vec![S(2, vec![]), S(3, vec![S(4, vec![])])])), std::mem::size_of::<S<X>>()); }
}
mod longer_than_any_that_somebody_writes {
    trait Len { type V; } struct K<T: Len>(T::V); trait Then { type V; } struct Nth<const N: u32, D>(std::marker::PhantomData<D>);
    macro_rules! chain { ($last:literal) => { impl<D: Then> Len for Nth<$last, D> { type V = (u8, D::V); } }; ($n:literal $next:literal $($rest:literal)*) => { impl<D: Then> Len for Nth<$n, D> { type V = (u8, K<Nth<$next, D>>); } chain!($next $($rest)*); } }
    chain!(1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64 65 66 67 68 69 70 71 72 73 74 75 76 77 78 79 80 81 82 83 84 85 86 87 88 89 90 91 92 93 94 95 96 97 98 99 100);
    macro_rules! then { ($($a:ident $t:ty),*) => { $(struct $a; impl Then for $a { type V = $t; })* } }
    then!(A1 K<Nth<1, A2>>, A2 K<Nth<1, A3>>, A3 K<Nth<1, A4>>, A4 K<Nth<1, A5>>, A5 u8, B1 K<Nth<1, B2>>, B2 K<Nth<1, B3>>, B3 K<Nth<1, B4>>, B4 K<Nth<1, B5>>, B5 K<Nth<1, A1>>);
    pub fn run() { println!("{}", std::mem::size_of::<K<Nth<1, A1>>>()); }
}
mod function_behind_a_dyn_of_itself {
    fn f(n: u32) -> impl Fn() -> u32 { let h: Option<Box<dyn Fn() -> u32>> = if n == 0 { None } else { Some(Box::new(f(n - 1))) }; move || h.as_ref().map_or(0, |h| h() + 1) } pub fn run() { println!("{}", f(5)()); }
}
mod defaults_that_use_each_other {
    trait Same { fn same(&self, o: u32) -> impl Fn() -> bool { let f = self.other(o); move || !f() } fn other(&self, o: u32) -> impl Fn() -> bool { let f = self.same(o); move || !f() } }
    struct A(u32); impl Same for A { fn same(&self, o: u32) -> impl Fn() -> bool { let n = self.0; move || n == o } } struct B(u32); impl Same for B { fn other(&self, o: u32) -> impl Fn() -> bool { let n = self.0; move || n != o } }
    trait Two { fn a<U: Copy>(&self, u: U) -> impl Fn() -> U { let h = self.b(u); move || h() } fn b<U: Copy>(&self, u: U) -> impl Fn() -> U { let h = self.a(u); move || h() } } impl Two for A { fn a<U: Copy>(&self, u: U) -> impl Fn() -> U { move || u } }
    trait Many { fn up(&self) -> impl Iterator<Item = u32> { self.down().map(|x| x + 1) } fn down(&self) -> impl Iterator<Item = u32> { self.up().map(|x| x - 1) } } impl Many for A { fn down(&self) -> impl Iterator<Item = u32> { 1..4 } } impl Many for B { fn up(&self) -> impl Iterator<Item = u32> { [7, 8].into_iter() } }
    pub fn run() {
        println!("{} {} {} {} {}", A(1).same(1)(), A(1).other(1)(), B(1).same(2)(), B(1).other(2)(), A(1).b(3u8)());
        println!("{:?} {:?}", A(1).up().collect::<Vec<_>>(), B(1).down().collect::<Vec<_>>());
    }
}
mod default_of_another_of_the_same_trait {
    trait P: 'static { type N: P; fn n(&self) -> &'static Self::N; fn q(&self) -> impl Fn() -> u32 + 'static { let f = self.n().q(); move || f() + 1 } }
    struct X; struct Y; impl P for X { type N = Y; fn n(&self) -> &'static Y { &Y } } impl P for Y { type N = Y; fn n(&self) -> &'static Y { &Y } fn q(&self) -> impl Fn() -> u32 + 'static { || 5 } }
    fn twice<T: P>(t: &'static T) -> impl Fn() -> u32 { let f = t.q(); move || f() * 2 }
    pub fn run() { println!("{} {}", X.q()(), twice(&X)()); }
}
fn main() {
    itself_behind_an_address::run();
    longer_than_any_that_somebody_writes::run();
    function_behind_a_dyn_of_itself::run();
    defaults_that_use_each_other::run();
    default_of_another_of_the_same_trait::run();
}
