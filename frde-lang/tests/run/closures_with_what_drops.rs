// A closure that takes a part of what has a `Drop` takes all of it, because nobody may take such a thing apart.
struct Guard { name: String, n: u32 }
impl Drop for Guard { fn drop(&mut self) { println!("{} is gone", self.name); } }
struct Two { first: Guard, more: Vec<u32> }
enum Either { With(Guard), Without }

fn guard(name: &str) -> Guard { Guard { name: name.into(), n: 4 } }
fn main() {
    let a = guard("a");
    let of_a = move || a.name.len();
    println!("{}", of_a());
    drop(of_a);
    let two = Two { first: guard("b"), more: vec![1, 2] };
    let of_two = move || two.first.name.len() + 1;
    println!("{} {}", of_two(), two.more.len());
    drop(of_two);
    let c = guard("c");
    let of_c = move || c.n + 1;
    println!("{} {}", of_c(), c.name);
    let d = Box::new(guard("d"));
    let of_d = move || d.name.clone();
    println!("{}", of_d());
    drop(of_d);
    let e = guard("e");
    let lent = &e;
    let of_e = move || lent.name.len();
    println!("{} {}", of_e(), e.name);
    let f = Either::With(guard("f"));
    let of_f = move || match &f { Either::With(g) => g.name.len(), Either::Without => 0 };
    println!("{}", of_f());
    drop(of_f);
    let g = Either::Without;
    println!("{}", (move || matches!(g, Either::Without))());
    println!("end");
}
