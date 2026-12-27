<img src="assets/icon.svg" width="64" height="64" alt="">

# frde_os

An operating system with an AI agent at its core, written from scratch in Rust.
No Linux underneath: one 4 MB UEFI program boots the machine and runs everything,
including its own network stack.

## How it works

```text
you, apps, the agent → command → events → flushed to disk ─┬→ state → screen
                                   ▲                       └→ effects
                                   └────────── results ───────┘
```

- **The log is the system.** Whatever changes the system is an event in a durable
  log. All state is a reduction of it: files, chats, timers, and the variables
  inside apps. A restart loads the last snapshot, replays the events after it, and
  continues where it was.
- **Nothing is forgotten.** Older events move to a compressed history on the same
  disk. You and the agent can look at any past moment, search it, and bring a file,
  an app or everything back as it was. When the disk is full, the oldest goes first.
- **Durable first.** Nothing goes out into the world before its event is flushed to
  disk. The log is checksummed and kept in two mirrors, and a damaged one is
  repaired from the other.
- **One path for everyone.** You, an app and the agent all give the same commands. The
  agent can read and change everything you can, without approvals, and every event
  records who caused it.
- **Effects are explicit.** A model call, message or web request is logged before
  it starts and again when it ends. If a message or a POST is interrupted, the
  system says it doesn't know what happened. It never quietly sends it twice.
- **The agent answers with software.** A reply can be a screen, or a small app
  written on the spot in a subset of JavaScript. It runs on the machine and reacts
  to keys, clicks and events without calling the model again.
- **Its own stack.** Kernel, drivers, TCP/IP, HTTP, UI toolkit and app interpreter
  are written here. Encryption comes from rustls and RustCrypto.

## Agents scale with verification

A model is probabilistic. A better one is wrong less often, but it is still
wrong sometimes, and you don't know when. So the quality of what agents build
depends on how much of everything around them can be checked by a machine.

This repo takes that as far as it can, in two places: around the agents that
write the OS, and around the agent that runs inside it.

### The agents that write it

Everything except the kernel is a `no_std` library that does no I/O of its own.
Disk, network, clock and model are passed in, so a test can replace the whole
world and run the same code that boots on the machine.

| Technique | Here |
|---|---|
| **Deterministic simulation** | Whole-system runs simulate disk, network, clock, user and model from one seed. `SEED=n` replays a failure exactly. |
| **Chaos engineering** | Random runs with power cuts, disk errors, lost and damaged packets, pulled cables, and a clock that jumps back. |
| **Crash consistency testing** | A disk workload is repeated with the power cut at every single write and flush, and sometimes again during recovery. |
| **Fuzzing** | Corrupted disks, altered packets with valid checksums, broken model replies, random UI trees, keys and clicks. |
| **Property-based testing** | Tests state rules that hold for every seed: a saved event is never lost, a message is never sent twice, a view never draws outside its area. |
| **Interoperability testing** | Our TCP talks to smoltcp, and our TLS setup to one built on ring. |
| **Fault injection on real boots** | QEMU boots the actual image, then gets killed mid-write, given a damaged disk, or made to panic. |
| **Non-vacuity checks** | Whole-system runs count power cuts, disk failures, outages and more, and fail if any never happened. A run without a power cut proves nothing about power cuts. |
| **Architecture as code** | Each layer declares what it owns, and [`layers.toml`](layers.toml) what it may use. An error tells the agent where the code belongs. |
| **Evals** | Real models get 36 everyday requests, scored by what the system did and what the agent said. |

### The agent inside it

The model's output is treated as untrusted input, however good the model is:

- **Validation.** Every command and screen is checked before it does anything. What
  is rejected goes back to the model with the reason, so that it can correct itself.
- **Atomic steps.** Each step of the agent is saved whole or not at all.
- **Sandboxed, metered code.** Apps run in our own interpreter, with limits on
  steps and memory. New code is tried on a copy first, and if it fails, the old
  version stays.

## The layers

A layer uses only what is below it.

```text
kernel      hardware and the main loop
shell       the screen              effects    requests to the outside world
harness     commands, events, state
app         the language of apps
ui          components              log        the disk        net    the network
```

Each one starts with a contract, where an agent will read it before editing. This
is the one of `net`:

```rust
//! Owns: protocols, from frames to HTTPS, whether a failed request may have arrived, and turning an answer into text.
//! Never: knows about effects, agents or devices, or repeats a request that may change something.
//! Instead: effects go in `effects`, retries in `harness`, the card in `kernel`.
```

The compiler and `./os check` enforce the part that can be written as a rule. For
the rest, a fresh agent reviews the diff and has to quote the line that was
broken. A problem that shows up in two reviews becomes a check, a test or a type.

## Try it

Needs Linux, `qemu-system-x86`, `ovmf`, a C compiler for the tests, and Rust
through `rustup`.

```sh
./os run      # boot in a QEMU window, or in your browser if there is no display
./os check    # layers, lints and everything simulated
./os e2e      # real boots in QEMU
```

Without a model, a free script answers a few requests, such as `plan my day` or
`make a game`. For a real one, put an [OpenRouter](https://openrouter.ai) key in
`~/.config/frde-os/openrouter-key`. Calls cost money, and send OpenRouter what
the agent sees: chat, the start of each file, what it reads, and the open app.

## Status

An experiment. It runs in QEMU but not on real hardware yet, everything shares
one address space, and the agent has no safeguards. Don't trust it with anything
important. The [reference](docs/reference.md) has more on running it, apps,
the guarantees that the tests enforce, and the main limits.
