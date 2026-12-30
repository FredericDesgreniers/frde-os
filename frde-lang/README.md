# frde-lang

Rust, but large programs compile 8× faster, and it can prove that a function never fails.

```rust
prove fn middle(a: u32, b: u32) -> u32 { (a + b) / 2 }
```

```text
error: it isn't clear that this fits, which `middle` has to be proven for
  | (a + b) / 2
  |  ^
```

Say what it needs, and it compiles:

```rust
prove fn middle(a: u32, b: u32) -> u32
    requires a <= b
    ensures |m| a <= m && m <= b
{
    a + (b - a) / 2
}
```

**How it's proven**

1. The compiler puts a check wherever something could fail: `b - a`, the `+`, and the promise in `ensures`.
2. It follows what is known on the way there. `a <= b`, so `b - a` can't go below 0. Half of that is at most `b - a`, so the sum is at most `b`.
3. A check that can't fail is removed. If one is left in a `prove fn`, you get the error above.

So a proven function has no checks left to run. Without `prove`, those that are left run with the program.

## Speed

Compiling 42,600 lines from nothing:

| frde | `cargo build --release` |
|---|---|
| **1.3 s** | 10.9 s |

Running:

| | frde | `rustc -O` |
|---|---|---|
| [small allocations](bench/tree.rs) | **0.61 s** | 1.65 s |
| [quicksort](bench/sort.rs) | 0.72 s | **0.60 s** |
| [SHA-256](bench/sha256.rs) | 0.75 s | **0.59 s** |
| [counting words](bench/words.rs) | 0.38 s | **0.29 s** |
| [floating point](bench/nbody.rs) | 1.02 s | **0.71 s** |
| [blending pixels](bench/pixels.rs) | 1.27 s | **0.78 s** |

**The trade-off:** rustc uses LLVM, which takes long to compile and makes faster code, most of all for work on many numbers at once.
frde-lang has its own small optimiser. It also checks for overflow, which rustc leaves out of a release.
A single short file takes both about 0.1 s to compile.

<sub>rustc 1.101 with its defaults, i7-12700K, best of 5 runs (3 for the compiler). Try yours: `./bench.py`</sub>

## Install

On x86-64 Linux, with [Rust](https://rustup.rs) to make the first compiler:

```sh
git clone https://github.com/FredericDesgreniers/frde-os
cd frde-os/frde-lang && ./install.sh

frde run examples/hello.frde
frde test examples/search.frde
frde build --web examples/web/circle.frde -o examples/web/circle.wasm
```

## Also better

- **Any function runs while compiling**, without `const fn`: `const PRIMES: usize = primes_below(1000);`
- **Any trait for any type.** No orphan rule.
- **WebAssembly built in.** No other tools.

## Not there yet

Packages, procedural macros, a debugger, editor support, and other processors.

[Examples](examples) · [Reference](REFERENCE.md) · [MIT](../LICENSE-MIT) or [Apache 2.0](../LICENSE-APACHE)
