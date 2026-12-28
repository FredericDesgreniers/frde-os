<img src="assets/icon.svg" width="64" height="64" alt="">

# frde_os

An operating system built around a harness: a single path for every change to your
files, timers, screens and apps. Whoever gives a command, it's checked, saved to
one durable log, and carried out the same way.

The harness can also be used by an LLM. You then ask for something, and it answers
with a screen or a small app that runs on your machine. It sees and changes the
same things as you, in the same way.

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
- **The past is kept.** Older events move to a compressed history on the same
  disk. You and the agent can look at any past moment, search it, and bring a file,
  an app or everything back as it was. When the disk is full, the oldest goes first.
- **Durable first.** An event is flushed to disk before anything goes out into the
  world. The log is checksummed and kept in two mirrors, and a damaged one is
  repaired from the other.
- **One path for everyone.** You, an app and the agent all give the same commands,
  and the agent can read and change everything you can. Every event records who
  caused it and what led to it, also when an answer from the web comes much later.
- **Effects are explicit.** A model call, message or web request is logged before
  it starts and again when it ends. If a message or a POST is interrupted, the
  system says so, and you or the agent decide whether to send it again.
- **The agent answers with software.** A reply can be a screen, or a small app
  written on the spot. The app runs by itself, reacts to keys, clicks and events,
  and keeps its variables in the log like everything else.
- **It extends itself.** An app can also work in the background, talk to outside
  services such as your calendar, and offer actions that the agent uses from then
  on. The agent writes and changes these too. It never sees your keys.

## Agents scale with verification

A model is probabilistic. A better one is wrong less often, but still sometimes,
and at moments you can't predict. So the quality of what agents build depends on
how much of everything around them can be checked by a machine.

This repo takes that as far as it can, in two places: around the agents that
write the OS, and around the agent that runs inside it.

### The agents that write it

The kernel hands disk, network, clock and model to the other layers. A test hands
them a simulated world, and runs the same code that boots on the machine.

| Technique | Here |
|---|---|
| **Deterministic simulation** | Whole-system runs simulate disk, network, clock, user and model from one seed. `SEED=n` replays a failure exactly. |
| **Chaos engineering** | Random runs with power cuts, disk errors, lost and damaged packets, pulled cables, and a clock that jumps back. |
| **Crash consistency testing** | A disk workload is repeated with the power cut at every single write and flush, and sometimes again during recovery. |
| **Fuzzing** | Corrupted disks, altered packets with valid checksums, broken model replies, random UI trees, keys and clicks. |
| **Property-based testing** | Tests state rules that hold for every seed: a saved event is never lost, a message is never sent twice, a view never draws outside its area. |
| **Interoperability testing** | Our TCP talks to smoltcp, and our TLS setup to ones built on ring and AWS-LC. |
| **Fault injection on real boots** | QEMU boots the actual image, then gets killed mid-write, given a damaged disk, or made to panic. |
| **Rules taken out** | The most important rules are taken out of the code one at a time, and a test has to notice each time. |
| **Non-vacuity checks** | Whole-system runs count power cuts, disk failures, outages and more, and pass only if each one really happened. |
| **Architecture as code** | Each layer declares what it owns, and [`layers.toml`](layers.toml) what it may use. An error tells the agent where the code belongs. |
| **Security as code** | Each layer declares what it distrusts, and names the tests that attack it with that. A dependency with a known hole fails the check. |
| **Evals** | Real models get 51 everyday requests, scored by what the system did and what the agent said. |

### The agent inside it

The system checks every action of the model before carrying it out:

- **Validation.** Every command and screen is checked before it does anything. What
  is rejected goes back to the model with the reason, so that it can correct itself.
- **Seeing the result.** A request isn't over until the agent has seen what its app made of
  the answers it waited for. What is too long to show at once is kept whole, and it can read on.
- **Atomic steps.** Each step of the agent is saved whole or not at all.
- **Sandboxed, metered code.** Apps run in our own interpreter, with limits on
  steps and memory. New code is tried on a copy first, and if it fails, the old
  version stays.

## The layers

A layer uses only what is below it.

```text
kernel      hardware and the main loop, or `web` in a browser
link        screens elsewhere that show the same machine
shell       the screen              effects    requests to the outside world
harness     commands, events, state
app         the language of apps
ui          components
map         where things are        log        the disk        net    the network
json        reading and writing JSON, with a derive in `json-derive`
```

One more, `t3`, runs next to the machine and not in it: it speaks with
[T3 Code](docs/reference.md#your-threads-in-t3-code), whose sign-in has to stay outside.

Each one starts with a contract, where an agent will read it before editing. This
is the one of `net`:

```rust
//! Owns: protocols, from frames to HTTPS, whether a failed request may have arrived, and turning an answer into text.
//! Never: knows about effects, agents or devices, or repeats a request that may change something.
//! Instead: effects go in `effects`, retries in `harness`, the card in `kernel`.
//! Distrusts: everything that arrives: packets, names, certificates and answers.
```

The compiler and `./os check` enforce the part that can be written as a rule. For
the rest, a fresh agent reviews the diff and has to quote the line that was
broken. A problem that shows up in two reviews becomes a check, a test or a type.

## Try it

The quickest way is [frde.me/os](https://frde.me/os), which runs it in your browser.
A web page takes the place of the kernel there, and the rest is the same code.

To boot the real thing, you need Linux, `qemu-system-x86`, `ovmf`, a C compiler
for the tests, Rust through `rustup`, and `cargo install --locked cargo-deny`.

```sh
./os run      # boot in a QEMU window, or in your browser if there is no display
./os check    # layers, lints and everything simulated
./os e2e      # real boots in QEMU
```

Without a model, a free script answers a few requests, such as `plan my day` or
`make a game`. For a real one, put an [OpenRouter](https://openrouter.ai) key in
`~/.config/frde-os/openrouter-key`. Calls cost money, and send OpenRouter what
the agent sees: chat, what you last did in apps, the start of each file, what it
reads, and the open app.

## Status

An early experiment that runs in QEMU. The agent has full access to everything in
it, so keep important data elsewhere. The [reference](docs/reference.md) has more
on running it, apps, the guarantees that the tests enforce, and the main limits.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer. The fonts
have [their own](assets/fonts/LICENSES.txt). What you send in to be included is
under both, unless you say otherwise.
