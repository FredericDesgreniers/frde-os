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
fn main() {
    another_type_than_the_default::run();
    nested_generic_and_without_self::run();
    dropped_and_through_other_traits::run();
    said_by_name_and_through_a_box::run();
}
