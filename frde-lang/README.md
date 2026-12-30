# frde-lang

**Rust's rules, a compiler that keeps up with you, and proofs built in.**

frde-lang is a systems language in the family of Rust. You get ownership, borrowing, traits, generics and pattern
matching, without a garbage collector. Then it goes two steps further: large programs compile in seconds, and a
function can be *proven* to never fail.

```rust
prove fn middle(a: u32, b: u32) -> u32 {
    (a + b) / 2
}
```

```text
error: it isn't clear that this fits, which `middle` has to be proven for
  | (a + b) / 2
  |  ^
```

That bug passes review, passes tests, and shows up years later with a big enough number. Here it doesn't compile.
This does, and it's proven for every `a` and `b` it accepts:

```rust
prove fn middle(a: u32, b: u32) -> u32
    requires a <= b
    ensures |m| a <= m && m <= b
{
    a + (b - a) / 2
}
```

## Why you'd like it

- **Fast to compile.** 41,000 lines, the compiler itself, take 1.4 seconds from nothing. rustc takes 10.9.
- **Proofs without a second tool.** Write `prove`, and the compiler shows that nothing in there can overflow, go out of
  bounds or panic. What is proven needs no check at run time.
- **You already know it.** It's Rust's syntax and rules, and it reads `.rs` files too.
- **One small program.** `frde` is 4 MB, and makes Linux programs and WebAssembly by itself, without LLVM, a linker or `wasm-opt`.
- **Used for real.** It compiles itself, and all of [frde_os](../README.md) but its cryptography: the kernel, the apps and the web version.

## Get started

You need 64-bit Linux on an x86-64 processor, and [Rust](https://rustup.rs) to make the first compiler.

```sh
git clone https://github.com/FredericDesgreniers/frde-os
cd frde-os/frde-lang
./install.sh                      # puts frde in ~/.local/bin

frde run examples/hello.frde      # Hello, world!
```

| | |
|---|---|
| `frde run app.frde` | compile and run |
| `frde test app.frde` | run its `#[test]` functions |
| `frde check app.frde` | find mistakes and check proofs |
| `frde build app.frde` | make a program |
| `frde build --web app.frde -o app.wasm` | make WebAssembly for a web page |

## A quick look

**Contracts** say what a function needs and what it promises. They work in any function: what isn't proven is checked while it runs.

```rust
fn withdraw(balance: &mut u32, amount: u32)
    requires amount <= *balance
    ensures *balance == old(*balance) - amount
{
    *balance -= amount;
}
```

**Ordinary functions run while compiling.** No `const fn` needed.

```rust
fn primes_below(n: u32) -> usize {
    (2..n).filter(|n| (2..*n).all(|d| n % d != 0)).count()
}
const PRIMES: usize = primes_below(1000);
```

**Any trait, for any type.** There is no orphan rule to work around.

```rust
trait Shout { fn shout(&self) -> String; }
impl Shout for str {
    fn shout(&self) -> String { self.to_uppercase() + "!" }
}
```

More in [`examples/`](examples): [a proven binary search](examples/search.frde), [a word counter](examples/words.frde)
and [a web page](examples/web).

## Benchmarks

Compared with rustc 1.101 and its release defaults, on the same computer.

**Compiling 41,000 lines from nothing** (the compiler, which both can compile)

| | time |
|---|---|
| **frde** | **1.4 s** |
| `cargo build --release` | 10.9 s |

**Running** (less is better)

| program | frde | `rustc -O` | |
|---|---|---|---|
| [trees](bench/tree.rs), lots of small allocations | **0.63 s** | 1.70 s | 2.7× faster |
| [quicksort](bench/sort.rs) | 0.75 s | **0.63 s** | 1.2× slower |
| [SHA-256](bench/sha256.rs) | 0.77 s | **0.61 s** | 1.3× slower |
| [counting words](bench/words.rs) | 0.40 s | **0.31 s** | 1.3× slower |
| [planets](bench/nbody.rs), floating point | 1.07 s | **0.73 s** | 1.5× slower |
| [blending pixels](bench/pixels.rs) | 1.33 s | **0.81 s** | 1.6× slower |

**The trade-off:** rustc hands your program to LLVM, which spends a long time to get the last bit of speed out of it.
frde-lang has a small optimiser of its own and stops early. You wait far less for each build, and code that mostly
calculates runs up to 1.6 times as long. The gap is widest where LLVM works on many numbers at once.

Two more things are in these numbers:

- **Overflow.** A release build of rustc lets numbers wrap around in silence. frde-lang stops the program instead, always, which costs
  some time. `prove` takes the cost away again where it matters.
- **Small programs.** For a single short file, both take 0.1 to 0.3 seconds. The difference comes with size.

So take frde-lang when the time between a change and its result matters most, or when a function must not fail. Take rustc when
every last cycle counts. `./bench.py` measures all of this on your own computer.

<sub>Intel i7-12700K, 2026-12-30, the quickest of 5 runs (3 for the compiler) while other work ran on the machine.</sub>

## Good to know

frde-lang is young, and made for frde_os first. There are no packages, no procedural macros and no debugger or editor support yet, and
it only makes programs for x86-64 Linux, UEFI and WebAssembly. A proof says that a function can't fail, not that it does what you meant.

The [reference](REFERENCE.md) has the rest: every difference from Rust, exactly what a proof covers, how it's tested
against rustc, and how the compiler works.

## License

[MIT](../LICENSE-MIT) or [Apache 2.0](../LICENSE-APACHE), whichever you prefer.
