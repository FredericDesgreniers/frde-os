<img src="assets/icon.svg" width="64" height="64" alt="">

# frde_os

An experimental operating system with an AI agent harness at its core, written
from scratch in Rust. There is no Linux underneath: one 4 MB UEFI program boots
the machine and runs everything, including its own network stack.

## The idea in one minute

1. **Everything is a command.** You, a timer, an app and an agent all use the
   same path, and an agent may do anything you can.
2. **Commands become events, and all state is a reduction of them.** Files,
   chats, timers and the variables inside apps are rebuilt by replaying the log.
3. **Durable first.** Events are flushed to disk before anything acts on them.
   Pull the plug at any moment, and what was reported as saved is still there.
4. **Nothing is forgotten.** Old events move to history. Look at any moment, bring
   it back, or undo what an agent did.
5. **Agents answer with software.** A reply can be a view, or a small app that
   runs on the machine without calling the model again.
6. **Agents are unrestricted, for now.** There are no approvals. Every event
   records who caused it, so safeguards can be added as their own layer.
7. **Failure is simulated.** Tests run the real code against power cuts, damaged
   disks, bad networks and hostile models. A seed repeats any failure.

## Architecture

```text
you, timers, apps, agents
          │ command
          ▼
   check → decide → events → log → flush ─┬→ state → screen
          ▲                               └→ effects: model calls, web requests
          └────────── results ───────────────┘
```

| Crate | What it does |
|---|---|
| `crates/kernel` | Boot, memory, interrupts, drivers, and the main loop |
| `crates/harness` | Commands, state, effects, agent turns, recovery, rewind |
| `crates/log` | Append-only event log: checksums, two mirrors, snapshots, repair, history |
| `crates/net` | From Ethernet to TCP, HTTP and HTTPS (encryption by rustls and RustCrypto) |
| `crates/app` | Interpreter for apps, which are written in a subset of JavaScript |
| `crates/ui` | Components, design tokens, layout, text, glass and drawing |
| `crates/shell` | The screen: turns input into commands and state into pixels, with the agent on top |
| `crates/sim` | Simulated disk, internet and model, and the tests that use them |
| `xtask` | Builds, runs and tests the OS in QEMU |

The kernel is one loop with hardware on one side and the harness on the other.
`log`, `harness`, `net`, `app`, `ui` and `shell` are `no_std` libraries without
unsafe code, so the simulator runs the same code as the machine.

## Try it

Needs Linux, `qemu-system-x86`, `ovmf`, a C compiler for the tests, and Rust
through `rustup`.

```sh
./os run      # boot in a QEMU window, or in your browser if there is no display
cargo test    # everything simulated
./os e2e      # real boots in QEMU
```

It works without a model: a free script answers a few requests, such as `plan my
day` or `make a game`. For a real one, put an [OpenRouter](https://openrouter.ai)
key in `~/.config/frde-os/openrouter-key`. Each call costs money, and prompts,
chat and the start of each file go to OpenRouter.

## Status

It runs in QEMU, not on real hardware yet. Everything shares one address space
on one core, and agents have no safeguards, so don't trust it with anything
important. The [reference](docs/reference.md) has the commands, how apps work,
the guarantees that the tests enforce, and the limits.
