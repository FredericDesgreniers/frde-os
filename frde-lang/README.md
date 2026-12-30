# frde-lang

A language in the family of Rust, with its own compiler, that builds all of frde_os. It has the same rules
about who owns and who borrows what, compiles the whole system in about a second and a half (rustc takes 13), and can prove that a
function never fails.

```frde
/// Where `x` is in a sorted list, or would be.
prove fn search(a: &[u32], x: u32) -> usize
    ensures |r| r <= a.len()
{
    let (mut lo, mut hi) = (0, a.len());
    while lo < hi invariant lo <= hi, hi <= a.len() {
        let mid = lo + (hi - lo) / 2;
        if a[mid] < x { lo = mid + 1 } else { hi = mid }
    }
    lo
}
fn main() { println!("{}", search(&[1, 3, 5, 7], 5)); }
```

`prove` makes the compiler show that nothing in here can fail: no index out of bounds, no overflow, no broken
promise. If it can't, the program doesn't compile. Nothing is left to check while it runs, so what is
proven is also faster.

## Use it

```sh
./make.sh                           # the compiler makes itself, to target/frde
target/frde run file.frde           # also: test, check, and build -o program
./k.sh                              # the whole kernel, to target/run/kernel.efi
./web.sh                            # what runs in a web page, to target/run/web.wasm
```

What didn't change comes from the last time: `k.sh`, `tests.sh` and `./os run` keep each function that was made, with its instructions, in
`~/.cache/frde-lang/kept`, so the kernel takes about a quarter of the time after a small change. If only the inside of functions changed, only those are
checked. Everything is checked again, but only what came out different is made fast again, if anything else changed: a new function, an
import, a comment between functions, or the inside of a function that runs while compiling, returns an `impl Trait` or declares something. The same goes for
every change to a program in which a macro declares an impl inside a function. The program is the same as a full one, to the last byte. `FRDE_KEEP=` makes
everything, as `./os check` and `./os land` do, and `FRDE_KEEP=<folder>` turns it on for `target/frde` itself.

`FRDE_TIMES=1` shows where the time goes. Without any words, `frde` tells what else it takes.

## The language

It's Rust's language: ownership, borrowing, traits, generics, closures, pattern matching, `macro_rules!`,
`const fn`, `unsafe`. The compiler also reads `.rs` files, with the rules of edition 2021, and so it uses some
libraries of others. Next to `name.rs`, a file `name.frde` goes first.

What is different:

- **Contracts.** `requires` is what a function asks of its callers, `ensures |r|` what it promises about its
  result, and `invariant` what is so before every round of a loop. In a promise, `old(x)` is what `x` was
  before. They are always looked at, unless they are proven.
- **`prove fn`** has to be shown to never fail, together with everything it calls.
- Any function can run while compiling, not only a `const fn`.
- A trait can be implemented for any type, anywhere. Two that overlap are refused, as the compiler sees the whole program.
- There are no lifetimes to write where only one answer is possible, also in `impl Trait for Type<'_>`.
- A few right programs are refused, because the compiler looks less far than Rust: a closure in a table of a `let`, whose two
  parameters share a lifetime (name its type in a struct), `&` to a constant that could have a `Cell` in it but doesn't, and
  `Send` for types that lead to each other through an `Arc` in a `Mutex`.
- For lifetimes, a few more that Rust takes are refused: a list of `fn` pointers for one lifetime that gets one for any, and an impl of
  `Send`, `Copy` or `Drop` that asks for a trait that its type doesn't ask for.
- Also refused, though Rust takes it: calling a closure that changes something right where it is in a list (`v[0]()`, but a `Box<dyn FnMut()>` is fine there, and so is
  `for f in &mut v { f() }`), giving away the rest of an array (`let [a, rest @ ..] = array`, but not of `&array`), and a `Box<dyn B>` as a `Box<dyn A>`.
- What a type of a trait asks for (`type I<'a> where Self: 'a`) is counted on in a `for<'a>`, so `for_each` of an iterator that lends works
  without `Self: 'static`, which Rust wants. It's shown where a real lifetime is put in. The same goes for all that a type
  needs to exist, as in `for<'a> &'a C: IntoIterator`. Refused is only an impl that spells such a type out in a `dyn FnMut(..)` or `fn(..)` for any
  lifetimes: write `Self::I<'_>` there, as the trait does. And a struct that keeps one, `struct Q<'a, T: L>(T::I<'a>)`, has to say `T: 'a`, as in
  Rust. And what follows from a trait `for<'a>` is known for the same
  lifetimes as that, which Rust forgets.
- `F: 'static` is about what `F` returns too, not only about what it holds. So `fn f<T>(g: impl Fn() -> T + 'static)` needs a `T: 'static` where something
  asks that of `g`, which Rust forgets. It's not about what a trait gives for something else: `P: Parser<'i> + 'static` says nothing of `'i`. And if all that is `Fn(&'i str) -> O` is a `P<'i, O = O>`, then `|i: &'i str| i` can't be given back as an `impl P<'i, O = &'i str> + 'static`, only as an `impl Fn(&'i str) -> &'i str + 'static`. And a lifetime of a `for<'a>` in what is returned has to be in what is taken: `for<'a> Fn() -> &'a str` is refused, as in Rust, also for `fn`.
- A type that gets bigger each time it's in itself (`struct S<T>(T, Option<Box<S<(T, T)>>>)`) is refused where it's used.
- A lifetime that is written inside a body is a promise, as in Rust, so `let x: &'static str = &s` is refused. What isn't written, or is `'_`, is
  worked out. In three places it isn't looked at. That is safe, as the lifetimes there are worked out too: a function that is kept in a variable
  first (`let g = id::<&'static str>; g(s)`), a lifetime that a function is given by its name without a call (`map(id::<'static>)`), and one in the
  path of a pattern (`let W::<'static>(x) = w`).
- There are no procedural macros. `derive` knows the usual traits, and frde_os's JSON is built in.
- A panic ends the program. Nothing is unwound, so there is no `catch_unwind`.

## In a web page

`--web` makes WebAssembly that needs no other program to optimise it, and `--node` the same for a program or tests that
`node.mjs` runs. Addresses still have 64 bits, so that everything is laid out as elsewhere, and are cut to 32 where they are
used. `std/page.frde` has the little that takes the place of Linux. Between a program and the page go only `i32`, `u32`, `usize`, `f32`, `f64` and addresses, and one that is too long stops the program. `n.sh` runs the test programs that way, and
`page.mjs` the whole system, before it goes online.

## Why you can trust it

- A crate that says `#![forbid(unsafe_code)]` has none, except for what macros of other crates write.
- **As safe as Rust.** `w.sh` has 1442 small programs, most of them wrong, and the answer is written down
  for each. Those were rustc's answers too, except for two holes of rustc that are closed here: lifetimes of a function pointer that can't
  exist, and something borrowed that is taken to last forever because the closure that could return such a thing does. No hole that we know of is open here.
  That isn't a proof: each review so far found some in rare code, so this says it if one is open.
- **It does the same as Rust.** `fuzz.py`, for by hand, makes random programs and compares what they say with rustc, also when each thing goes away. `less.py` makes
  one that differs as small as possible.
- **What the compiler thinks is looked at.** `F=doubt ./check.sh` keeps every check that was proven, looks at every number of which something is
  known, and stops when it isn't so after all. `F=sound ./check.sh` looks over the program after each step, and
  shows that every value is where the machine code expects it.
- **Each layer gets tests of its own.** `ARCHITECTURE.md` says which layers there are and what is still to come. `b.sh` shows that
  broken functions are refused. `r.sh` makes random functions, and looks whether they still do the same after they are made
  fast, whole small programs of them too, and as WebAssembly in Node, by comparing with the interpreter of `layers/ir`. What makes them fast counts with the
  same functions of `simple.rs` as that one, so a sum that is wrong in there shows in `d.sh` instead. `r.sh lives` makes
  random programs, and none that is accepted may look at something that is gone. `r.sh rules` takes out the rules for that,
  one at a time, and a test has to notice.
- `d.sh` runs programs and compares what they say with what is written next to them, `n.sh` runs them as WebAssembly too, and `p.sh` looks at contracts. `./os check` runs these
  and `w.sh`, and all tests of the system, which frde-lang compiles: `tests.sh` runs some of them by hand.
- **It makes itself.** `make.sh` has the last compiler that `./os check` approved make the new one, and that one makes itself, in
  under three seconds. It's approved if all of these scripts are fine with it, and `i.sh` sees that it makes the same one
  again, to the last byte, and that a program that changes step by step is the same with what was kept. rustc only makes one if there is none yet on this computer,
  or if the approved one doesn't understand the new source. `make.sh` says so then.

The compiler itself isn't proven. A proof is as good as the compiler that found it, which is the reason for `doubt`.

## What a proof says, and what it doesn't

A `prove fn` never panics, overflows, goes out of bounds or breaks a contract, whatever it's given that it
asked for. It can still run out of memory or stack, or go on forever. Whether the contract says what you
meant is up to you. In `unsafe` code, it says nothing about whether a pointer leads somewhere. As in Rust, nobody may go on from
`ptr::null()` or `ptr::dangling()` to something that is there.

The system's own functions don't need contracts for this. `proven.txt` names those that matter most, such as the
kernel's heap and what reads the head of a disk, and the kernel only builds if they're still proven. `sure.sh`
shows the rest: every place in the system that can still fail, 3299 so far, in the libraries too, which of its functions
never can, and why the others aren't on that list.

The prover knows sums, comparisons, constant factors, powers of two, lengths and what tests on the way there say. At the end it
looks at the whole program: what is ever put into a field, given to a function or returned by one is all that can come out
of there again, so a field that only ever holds 0 to 3 needs no check where it's used. It takes two things for granted:

- A number of 64 bits that starts at 2^62 or less and only grows by up to 8 at a time never passes 2^62 by half. That would take a processor years of doing
  nothing else.
- `unsafe` code only writes to the fields of a type by their name or as a whole, unless the program lets go of that
  type somewhere: it says how it's laid out (`repr(C)`), it's turned from or into another type, a number or bytes, so is
  a function or a `dyn` that takes or returns it, `&raw` gives the address of a part of it, or it's given to a function
  that isn't compiled with it. Then those fields can be anything, and so can what is behind the
  addresses in that type. What is in an `UnsafeCell`, such as in a `Cell` or a `Mutex`, always can.

It doesn't know about all elements of a list at once ("it's sorted"), and refuses what calls through a pointer or
something from outside. Contracts can't be written on the functions of a trait yet.

## How fast its programs are

Next to rustc with the settings of the kernel, on the same Linux computer (2026-12-29): whole pieces of the system's
work take about 5% longer, and what the app language does about 2% longer. frde-lang looks for every overflow, and rustc doesn't
there; with that it's 2% slower itself. What only works on many numbers at once is further behind, up to 1.4 times.
Numbers taken while other work runs on the machine differ by a few percent each time. `./prof.sh` shows where a program spends its time.

## How it compiles

Everything is read and compiled at once, on all processors. What can be kept from the last time are the steps after `lower` (`front.rs`, with
`pieces.rs` to see which bodies changed and `noted.rs` for what they leave for others), and after them the fast steps and instructions (`keep.rs`).

```text
lex, parse     words to a tree, and contracts to code
defs, check    names, types, traits
build          steps with places (MIR)
own            who owns what, and what is given away
layers/lives   how long each thing lasts: first all rules, then whether they hold. tables.rs tells it what is declared, and why
               a type has a trait
lower          values (SSA), one version for each set of types. run.rs runs them while compiling
opt, loops     inlining, values out of memory, loops. prove.rs takes out checks that can't fail
whole, spans   between what each number in the whole program is. said.rs has the names of the fields
lanes          four times around a loop at once, where it goes through rows of 32-bit numbers. Not on a web page
whose, recall  who else can know of an address, and what doesn't have to be read again
regs, asm      registers and x86-64 machine code
link           an ELF or EFI file
```

The standard library in `std/` is written in frde-lang.

## What isn't frde-lang

The compiler's source stays something that rustc understands too, because it makes the first one on a computer. What isn't compiled by it is the cryptography
(`crates/vault`: rustls and RustCrypto). That was made and tested to take the same time whatever the secret is, by people
who know how, and that depends on the compiler.
It's linked into the kernel as finished machine code, in the versions that the project's `Cargo.lock` names, which
`./os check` looks over for known holes. All of the unsafe border to it is in `crates/vault/src/lib.frde`.

The other end of the simulated network (`crates/far`) is other people's code too, partly C, because a test against ourselves says little.
For the tests it's a program of its own.
