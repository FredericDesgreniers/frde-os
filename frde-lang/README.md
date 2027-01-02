# frde-lang

Rust, but large programs compile 6× faster, and it can prove that a function never fails.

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
3. A check that can't fail is removed. If one is left in a `prove fn`, you get the error above. Elsewhere it runs with the program.

**Why that makes it faster**

The same `a + (b - a) / 2` in machine code, without the bookkeeping of the stack:

```asm
; without the contract      ; with it, proven
sub  esi, edi               sub  esi, edi
jb   overflow
shr  esi, 1                 shr  esi, 1
add  edi, esi               add  edi, esi
mov  eax, edi               mov  eax, edi
ret                         ret
```

The jump is gone, and so is the code that it leads to. In three small loops that we tried, that saved 0 to 16% of the time.

**Across the whole program**

A contract holds on both sides: whoever calls `middle` has to have `a <= b`, or checks it there, and can count on what it promises.

Without any contract, the compiler still looks at everything that is ever put into a field, given to a function or returned by one:

```rust
struct Pixel { level: usize }
fn pixel(n: usize) -> Pixel { Pixel { level: n % 4 } }     // the only place that makes one

fn color(p: &Pixel, colors: &[u32; 4]) -> u32 { colors[p.level] }
```

So `level` is 0 to 3 everywhere, and `color` needs no check. Make it `n % 5`, and the check comes back, in a function that you didn't touch:

```asm
; color, with n % 4         ; color, with n % 5
mov  rax, [rdi]             mov  rax, [rdi]
                            cmp  rax, 4
                            jae  out_of_bounds
mov  eax, [rsi+rax*4]       mov  eax, [rsi+rax*4]
ret                         ret
```

## Speed

Compiling 47,400 lines from nothing:

| frde | `cargo build --release` |
|---|---|
| **1.6 s** | 10.1 s |

Running:

| | frde | `rustc -O` |
|---|---|---|
| [small allocations](bench/tree.frde) | **0.58 s** | 1.66 s |
| [quicksort](bench/sort.frde) | 0.68 s | **0.61 s** |
| [SHA-256](bench/sha256.frde) | 0.65 s | **0.59 s** |
| [counting words](bench/words.frde) | 0.36 s | **0.30 s** |
| [floating point](bench/nbody.frde) | 0.95 s | **0.73 s** |
| [blending pixels](bench/pixels.frde) | **0.51 s** | 0.82 s |

**The trade-off:** rustc uses LLVM, which takes long to compile and mostly makes faster code.
frde-lang has its own small optimiser. It also checks for overflow, which rustc leaves out of a release.
A single short file takes both about 0.1 s to compile.

<sub>rustc 1.101 with its defaults, i7-12700K, best of 5 runs (3 for the compiler).</sub>

## Install

On x86-64 Linux, or on a Mac with Apple's own processor, with `curl`. It downloads a released compiler, which makes this one from its source:

```sh
git clone https://github.com/FredericDesgreniers/frde-os
cd frde-os && ./do install && cd frde-lang

frde run examples/hello.frde
frde test examples/search.frde
frde build --web examples/web/circle.frde -o examples/web/circle.wasm
```

## Also better

- **Any function runs while compiling**, without `const fn`: `const PRIMES: usize = primes_below(1000);`
- **Any trait for any type.** No orphan rule.
- **WebAssembly built in.** No other tools.
- **Pages too.** `--js` makes a page of a program with tags in it, and `--server` one that begins on a server, as the shop in `examples/web/crate.frde`. It learned from
  [Solid](https://github.com/solidjs/solid). `WEB.md` has all of it.
- **Apps too.** `--app` makes a Mac app of that same page, with a window of its own and no browser in it, as `examples/app/Tasks.frde`. Its server is in the app too, or somewhere else, as in `examples/app/Groceries.frde`. Apps for a phone aren't there yet.

## Not there yet

Packages, procedural macros, a debugger, editor support, and other processors than x86-64 and Apple's own.

[Examples](examples) · [Reference](REFERENCE.md) · [MIT](../LICENSE-MIT) or [Apache 2.0](../LICENSE-APACHE)
