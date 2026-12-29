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
./b.sh                              # build the compiler
target/release/frde run file.frde     # also: test, check, and build -o program
./k.sh                              # the whole kernel, to target/run/kernel.efi
./web.sh                            # what runs in a web page, to target/run/web.wasm
```

`FRDE_TIMES=1` shows where the time goes. Without any words, `frde` tells what else it takes.

## The language

It's Rust's language: ownership, borrowing, traits, generics, closures, pattern matching, `macro_rules!`,
`const fn`, `unsafe`. The compiler also reads `.rs` files, with the rules of edition 2021. Next to
`name.rs`, a file `name.frde` goes first, so one source can be built by both compilers, except where frde-lang has
something better.

What is different:

- **Contracts.** `requires` is what a function asks of its callers, `ensures |r|` what it promises about its
  result, and `invariant` what is so before every round of a loop. In a promise, `old(x)` is what `x` was
  before. They are always looked at, unless they are proven.
- **`prove fn`** has to be shown to never fail, together with everything it calls.
- Any function can run while compiling, not only a `const fn`.
- A trait can be implemented for any type, anywhere. Two that overlap are refused, as the compiler sees the whole program.
- There are no lifetimes to write where only one answer is possible, also in `impl Trait for Type<'_>`.
- There are no procedural macros. `derive` knows the usual traits, and frde_os's JSON is built in.
- A panic ends the program. Nothing is unwound, so there is no `catch_unwind`.

## In a web page

`--web` makes WebAssembly that needs no other program to optimise it, and `--node` the same for a program or tests that
`node.mjs` runs. Addresses still have 64 bits, so that everything is laid out as elsewhere, and are cut to 32 where they are
used. `std/page.frde` has the little that takes the place of Linux. `n.sh` runs the test programs that way,
`nt.sh` the tests of a layer, and `page.mjs` the whole system.

## Why you can trust it

- A crate that says `#![forbid(unsafe_code)]` has none, except for what macros of other crates write.
- **As safe as Rust.** `w.sh` has 353 small programs, most of them wrong, each compiled by rustc too. Both have to agree.
- **It does the same as Rust.** `fuzz.py` makes random programs and compares what they say, also when each thing goes away. `less.py` makes
  one that differs as small as possible.
- **What the compiler thinks is looked at.** `F=doubt ./check.sh` keeps every check that was proven, and
  stops when one fails after all. `F=sound ./check.sh` looks over the program after each step, and
  shows that every value is where the machine code expects it.
- `d.sh` runs programs with both compilers, `p.sh` looks at contracts, `tests.sh` runs the layers' own tests,
  `sim.sh` runs those of whole simulated machines that lose power anywhere, also against hostile sites, and `e2e.sh` boots the system.

The web version and the tools (`xtask`) are still built by rustc, and so is the system that is on frde.me/os: frde-lang only
makes x86-64 programs so far. So a change to the system has to compile with both. `k.sh` tells for frde-lang.

The compiler itself isn't proven. A proof is as good as the compiler that found it, which is the reason for `doubt`.

## What a proof says, and what it doesn't

A `prove fn` never panics, overflows, goes out of bounds or breaks a contract, whatever it's given that it
asked for. It can still run out of memory or stack, or go on forever. Whether the contract says what you
meant is up to you. In `unsafe` code, it says nothing about whether a pointer leads somewhere.

The system's own functions don't need contracts for this. `proven.txt` names those that matter most, such as the
kernel's heap and what reads the head of a disk, and the kernel only builds if they're still proven. `sure.sh`
shows the rest: 979 of the system's 3594 functions can never fail so far, and why the others aren't on that list.

The prover knows sums, comparisons, constant factors, powers of two, lengths and what tests on the way there say. It
doesn't know about all elements of a list at once ("it's sorted"), and refuses what calls through a pointer or
something from outside. Contracts can't be written on the functions of a trait yet.

## How fast its programs are

Next to rustc with the settings of the kernel, on the same Linux computer (2026-12-29): whole pieces of the system's
work take about 5% longer, and what the app language does about 2% longer. frde-lang looks for every overflow, and rustc doesn't
there; with that it's 2% slower itself. What only works on many numbers at once is further behind, up to 1.4 times.
Numbers taken while other work runs on the machine differ by a few percent each time.

```sh
./os.sh             # build all of it with both, once, and compare
LIVE=4 ./cmp.sh     # pieces of work of the system, again: rustc and frde-lang take turns
LIVE=4 ./steps.sh   # steps of the app language
./s.sh              # small programs
./pf.sh "layout"    # where the time goes in one, and then ./da.sh step for the code of a function
```

## How it compiles

Everything is read and compiled at once, on all processors, and nothing is kept between runs.

```text
lex, parse     words to a tree, and contracts to code
defs, check    names, types, traits
build          steps with places (MIR)
own, borrow    who owns and borrows what
lower          values (SSA), one version for each set of types. run.rs runs them while compiling
opt, loops     inlining, values out of memory, loops. prove.rs takes out checks that can't fail
whose, recall  who else can know of an address, and what doesn't have to be read again
regs, asm      registers and x86-64 machine code
link           an ELF or EFI file
```

The standard library in `std/` is written in frde-lang. `shims/` stands in for two libraries of which the system
only uses the types.

## What isn't frde-lang

`vault/` is a small library in Rust with the cryptography (rustls and RustCrypto). It was made and tested
to take the same time whatever the secret is, by people who know how, and that depends on the compiler.
It's linked into the kernel as finished machine code, in the versions that the project's `Cargo.lock` names, which
`./os check` looks over for known holes. All of the unsafe border to it is in `shims/rustls.frde`.

The other end of the simulated network is other people's code too, partly C, because a test against ourselves says little.
For tests that frde-lang compiled, it's a program of its own.
