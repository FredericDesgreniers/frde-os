mod another_type_than_the_default {
    trait Sound { fn say(&self) -> String; }
    struct Silence(u64);
    struct Meow(u64);
    impl Sound for Silence { fn say(&self) -> String { format!("silence {}", self.0) } }
    impl Sound for Meow { fn say(&self) -> String { format!("meow {}", self.0) } }
    trait Animal { fn sound(&self) -> impl Sound { Silence(1) } }
    struct Cat;
    struct Fish;
    impl Animal for Cat { fn sound(&self) -> impl Sound { Meow(2) } }
    impl Animal for Fish {}
    fn show<T: Animal>(t: &T) { println!("{}", t.sound().say()); }
    pub fn run() { println!("{}", Cat.sound().say()); show(&Cat); show(&Fish); }
}
mod nested_generic_and_without_self {
    use std::fmt::{Debug, Display};
    use std::collections::BTreeMap;
    trait Shelf {
        type Item: Debug + Clone;
        fn all(&self) -> impl Iterator<Item = Self::Item> + '_;
        fn shown(&self) -> impl Iterator<Item = impl Display> + '_ { self.all().map(|i| format!("<{i:?}>")) }
        fn both(&self, n: u32) -> (impl Display, Option<impl Debug + Clone>) { (n, self.all().next()) }
        fn count_twice(&self) -> impl Fn() -> usize + '_ { move || self.all().count() * 2 }
        fn make<T: Display + Clone>(&self, t: T, n: impl Into<u64>) -> impl Display { format!("{t}{}", n.into()) }
        fn new_one() -> impl Shelf where Self: Sized { Numbers(vec![9, 9]) }
    }
    struct Numbers(Vec<u32>);
    struct Words(BTreeMap<String, u8>);
    struct Twice<S>(S, S);
    impl Shelf for Numbers {
        type Item = u32;
        fn all(&self) -> impl Iterator<Item = u32> + '_ { self.0.iter().copied() }
        fn both(&self, n: u32) -> (impl Display, Option<impl Debug + Clone>) { ('n', Some([n; 3])) }
    }
    impl Shelf for Words {
        type Item = String;
        fn all(&self) -> impl Iterator<Item = String> + '_ { self.0.keys().cloned() }
        fn shown(&self) -> impl Iterator<Item = impl Display> + '_ { self.0.values().map(|v| *v as f64 / 2.0) }
        fn make<T: Display + Clone>(&self, t: T, n: impl Into<u64>) -> impl Display { let n: u64 = n.into(); if n > 3 { Some(n) } else { None }.map_or(t.to_string(), |n| n.to_string() + "!") }
        fn new_one() -> impl Shelf { Twice(Numbers(vec![1]), Numbers(vec![2, 3])) }
    }
    impl<S: Shelf> Shelf for Twice<S> {
        type Item = S::Item;
        fn all(&self) -> impl Iterator<Item = S::Item> + '_ { self.0.all().chain(self.1.all()) }
        fn count_twice(&self) -> impl Fn() -> usize + '_ { let (a, b) = (self.0.count_twice(), self.1.count_twice()); move || a() * 100 + b() }
    }
    fn show<S: Shelf>(s: &S) {
        println!("{}", s.shown().map(|x| x.to_string()).collect::<Vec<_>>().join(" "));
        let (a, b) = s.both(7);
        println!("{a} {:?} {}", b.clone(), s.count_twice()());
        println!("{} {}", s.make("x", 5u32), s.make('y', 1u8));
        let n = S::new_one();
        println!("{:?} {}", n.all().collect::<Vec<_>>(), n.shown().count());
    }
    pub fn run() {
        let words = || Words([("a".to_string(), 1), ("bc".to_string(), 4)].into_iter().collect());
        show(&Numbers(vec![1, 2, 3]));
        show(&words());
        show(&Twice(words(), words()));
        show(&Twice(Twice(Numbers(vec![1]), Numbers(vec![])), Twice(Numbers(vec![5]), Numbers(vec![6, 7]))));
    }
}
mod dropped_and_through_other_traits {
    struct Loud(&'static str);
    impl Drop for Loud { fn drop(&mut self) { println!("drop {}", self.0); } }
    trait Name { fn name(&self) -> String; }
    impl Name for Loud { fn name(&self) -> String { self.0.into() } }
    impl Name for u8 { fn name(&self) -> String { format!("u8 {self}") } }
    impl<A: Name, B: Name> Name for (A, B) { fn name(&self) -> String { self.0.name() + "&" + &self.1.name() } }
    trait Give<T> { fn give(&self, t: T) -> impl Name; }
    struct G;
    impl Give<u8> for G { fn give(&self, t: u8) -> impl Name { (t, Loud("pair")) } }
    impl Give<bool> for G { fn give(&self, _: bool) -> impl Name { Loud("bool") } }
    trait Tree { type Inner: Tree; fn inner(&self) -> Option<Self::Inner>; fn leaf(&self) -> impl Name { 1u8 } fn deep(&self) -> impl Name { (self.leaf(), self.inner().map_or(0u8, |i| i.leaf().name().len() as u8)) } }
    struct Top; struct End;
    impl Tree for Top { type Inner = End; fn inner(&self) -> Option<End> { Some(End) } fn leaf(&self) -> impl Name { Loud("top") } }
    impl Tree for End { type Inner = End; fn inner(&self) -> Option<End> { None } fn leaf(&self) -> impl Name { (3u8, 4u8) } }
    trait Wrap: Tree { fn wrapped(&self) -> impl Name { (self.leaf(), self.deep()) } }
    impl Wrap for Top {} impl Wrap for End {}
    pub fn run() {
        println!("{}", G.give(3).name()); println!("{}", G.give(true).name());
        println!("{}", Top.deep().name()); println!("{}", End.deep().name());
        let held = vec![Top.wrapped(), Top.wrapped()]; println!("{}", held.len());
        println!("{}", End.wrapped().name());
    }
}
mod said_by_name_and_through_a_box {
    trait Say { fn say(&self) -> u32; } struct A(u32); struct B(u8, u32);
    impl Say for A { fn say(&self) -> u32 { self.0 } } impl Say for B { fn say(&self) -> u32 { self.1 + self.0 as u32 * 100 } }
    trait P { fn p(&self) -> impl Say; } struct X; struct Y;
    impl P for X { fn p(&self) -> A { A(1) } }
    impl P for Y { fn p(&self) -> B { B(2, 3) } }
    impl<T: P> P for Box<T> { fn p(&self) -> impl Say { (**self).p() } }
    impl<T: P> P for &T { fn p(&self) -> impl Say { let v = (**self).p(); A(v.say() + 1000) } }
    fn f<T: P>(t: T) -> u32 { t.p().say() }
    pub fn run() { println!("{} {} {} {} {}", f(X), f(Y), f(Box::new(Y)), f(&X), f(Box::new(&Box::new(Y)))); }
}
mod through_more_than_a_hundred_impls {
    trait P { fn p() -> impl Fn() -> u32; }
    struct Nth<const N: u32>;
    macro_rules! each_calls_the_next {
        ($last:literal) => { impl P for Nth<$last> { fn p() -> impl Fn() -> u32 { || $last } } };
        ($n:literal $next:literal $($rest:literal)*) => {
            impl P for Nth<$n> { fn p() -> impl Fn() -> u32 { Nth::<$next>::p() } }
            each_calls_the_next!($next $($rest)*);
        };
    }
    each_calls_the_next!(1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63 64 65 66 67 68 69 70 71 72 73 74 75 76 77 78 79 80 81 82 83 84 85 86 87 88 89 90 91 92 93 94 95 96 97 98 99 100 101 102 103 104 105 106 107 108 109 110 111 112 113 114 115 116 117 118 119 120);
    #[inline(never)]
    fn from_the_middle() -> u32 { Nth::<60>::p()() }
    #[inline(never)]
    fn from_the_start() -> u32 { Nth::<1>::p()() }
    pub fn run() { println!("{} {}", from_the_middle(), from_the_start()); }
}
mod held_as_dyn_or_called_inside {
    trait P { fn p(&self) -> impl Fn() -> u32; }
    struct X(u32);
    impl P for X { fn p(&self) -> impl Fn() -> u32 { let n = self.0; move || if n == 0 { 7 } else { X(n - 1).p()() + 1 } } }
    struct Y(u32);
    impl P for Y { fn p(&self) -> impl Fn() -> u32 { let f: Box<dyn Fn() -> u32> = if self.0 == 0 { Box::new(|| 4) } else { Box::new(Box::leak(Box::new(Y(self.0 - 1))).p()) }; move || f() * 2 } }
    pub fn run() { println!("{} {}", X(3).p()(), Y(3).p()()); }
}
mod itself_behind_a_box {
    trait P { fn p(&self, n: u32) -> impl Iterator<Item = u32>; }
    struct X;
    trait Gives { type O; fn give(&self, n: u32) -> Self::O; }
    struct Again;
    struct Kept<G: Gives>(G, u32, Option<Box<G::O>>);
    impl<G: Gives> Drop for Kept<G> { fn drop(&mut self) { println!("drop {}", self.1); } }
    impl<G: Gives> Iterator for Kept<G> { type Item = u32; fn next(&mut self) -> Option<u32> { if self.1 == 0 { return None; } self.1 -= 1; self.2 = Some(Box::new(self.0.give(self.1))); Some(self.1) } }
    impl Gives for Again { type O = Vec<Kept<Again>>; fn give(&self, n: u32) -> Vec<Kept<Again>> { if n > 1 { vec![Kept(Again, n - 1, None)] } else { vec![] } } }
    impl P for X { fn p(&self, n: u32) -> impl Iterator<Item = u32> { let mut i = Kept(Again, n, None).peekable(); i.peek(); i } }
    pub fn run() { println!("{}", X.p(3).sum::<u32>()); }
}
mod own_type_behind_a_box {
    trait P { fn p(&self) -> impl Sized; }
    struct X;
    fn again(_: u8) -> impl Sized { X.p() }
    impl P for X { fn p(&self) -> impl Sized { Box::new(std::iter::once(1u8).map(again).peekable()) } }
    pub fn run() { let x = X.p(); println!("{}", std::mem::size_of_val(&x)); }
}
fn main() {
    another_type_than_the_default::run();
    nested_generic_and_without_self::run();
    dropped_and_through_other_traits::run();
    said_by_name_and_through_a_box::run();
    through_more_than_a_hundred_impls::run();
    held_as_dyn_or_called_inside::run();
    itself_behind_a_box::run();
    own_type_behind_a_box::run();
}
