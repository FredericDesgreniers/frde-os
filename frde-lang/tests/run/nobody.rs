// A type that nobody can make, next to others and in others.
#[derive(Clone, PartialEq, Debug)]
enum Nobody {}
#[derive(Clone, PartialEq, Debug)]
struct WithOne { nr: u32, no: Nobody, name: String }
#[derive(Clone, PartialEq, Debug)]
enum Way { Fine(u32), Not(Nobody, String) }

#[derive(Clone, PartialEq, Debug)]
enum Many { Fine(u32), Not([Nobody; 2]), None([Nobody; 0]) }

fn right(r: Result<u32, Nobody>) -> u32 { match r { Ok(n) => n, Err(e) => match e {} } }
fn number(w: Option<WithOne>) -> u32 { match w { Some(w) => w.nr + w.name.len() as u32, None => 3 } }
fn main() {
    println!("{} {}", right(Ok(3)), number(None));
    let v: Vec<Nobody> = vec![];
    let all: Vec<WithOne> = vec![];
    let none: Option<Nobody> = None;
    println!("{} {} {none:?} {}", v.len(), all.len(), none.is_some());
    println!("{:?} {:?}", Many::Fine(1), Many::None([]));
    let way = Way::Fine(4);
    println!("{way:?} {}", way == way.clone());
}
