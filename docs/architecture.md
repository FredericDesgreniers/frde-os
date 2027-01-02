# How frde_os is built

What is behind the [README](../README.md): how everything flows through one log, how
the work of agents is checked, and which layer owns what. The [reference](reference.md)
has the commands, the limits and the rules that the tests enforce.

## How it works

```text
you, apps, the agent → command → events → flushed to disk ─┬→ state → screen
                                   ▲                       └→ effects
                                   └────────── results ───────┘
```

- **The log is the system.** Whatever changes the system is an event in a durable
  log. All state is a reduction of it: files, chats, timers, and the variables
  inside apps. A restart loads the last state that was saved, replays the events after it, and
  continues where it was.
- **The past is kept.** The log, the state and everything they once were are in [a database of
  our own](https://github.com/FredericDesgreniers/frde-db/blob/main/ARCHITECTURE.md) that never overwrites anything. You have Undo, and the agent can look at any past moment, search it, and bring a file,
  an app or everything back as it was. When the disk is full, the oldest goes first.
- **Durable first.** An event is flushed to disk before anything goes out into the
  world. All of it is checksummed and kept in two mirrors, and a damaged one is
  repaired from the other.
- **One path for everyone.** You, an app and the agent all give the same commands,
  and the agent can read and change everything you can. Only adding a passkey, which
  approves requests, is for you alone. Every event records who caused it and what led
  to it, also when an answer from the web comes much later.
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
| **Architecture as code** | Each layer declares what it owns, and [`layers.toml`](../layers.toml) what it may use. An error tells the agent where the code belongs. |
| **Security as code** | Each layer declares what it distrusts, and names the tests that attack it with that. A dependency with a known hole fails the check. |
| **Evals** | Real models get 67 everyday requests, scored by what the system did and what the agent said. |

### The agent inside it

The system checks every action of the model before carrying it out:

- **Validation.** Every command and screen is checked before it does anything. What
  is rejected goes back to the model with the reason, so that it can correct itself.
- **Seeing the result.** A request isn't over until the agent has seen what its app made of
  the answers it waited for. What is too long to show at once is kept whole, and it can read on.
- **Atomic steps.** Each step of the agent is saved whole or not at all.
- **Sandboxed, metered code.** Apps are compiled to instructions for the processor, and each runs
  in a space of its own: memory that nothing else is in, and no way to the system but text. What takes long goes
  on in the background. New code is tried on a copy first, and if it fails, the old version stays.

## The layers

A layer uses only what is below it.

```text
kernel      hardware and the main loop, or `web` in a browser
link        screens elsewhere that show the same machine
shell       the screen              effects    requests to the outside world
harness     commands, events, state
app         what goes into an app and comes out
ui          components                  layout     what is beside what
map         where things are        picture    reading and writing picture files
frde-db     what is and was true    net        the network
linux       what programs for Linux are told, and the screen that they draw on
json        JSON, and its derive    vault      the cryptography, which stays Rust
```

Apps themselves run in `run`, which compiles them with the back half of [frde-lang's compiler](https://github.com/FredericDesgreniers/frde-lang/blob/main/ARCHITECTURE.md). It's a program
of its own that no layer can use. The kernel and `web` only carry it, and start it in each space.

One more, `t3`, runs next to the machine and not in it: it speaks with
[T3 Code](reference.md#your-threads-in-t3-code), whose sign-in has to stay outside.

And `web-ui` isn't in the machine either: it has the components of `ui` for [pages in a browser](https://github.com/FredericDesgreniers/frde-lang/blob/main/WEB.md#the-components-of-the-system), which puts them in place itself.
`web-data` has those for a page with a lot of data at once, as the one that shows the database. There the sidebar and the pane beside a table
are as wide as someone drags them, which their browser remembers.
`db-page` is what such a page shows of a database: its events, each thing in it with all its versions, what changed between two events, and, if the database says it, what takes how much of the disk. It's told
who answers its questions, and what it means that there is nothing of a kind now, so the page of this system and those of other programs are the same one.

Each one starts with a contract, where an agent will read it before editing. This
is the one of `net`:

```frde
//! Owns: protocols, from frames to HTTPS, whether a failed request may have arrived, and turning an answer into text.
//! Never: knows about effects, agents or devices, or repeats a request that may change something.
//! Instead: effects go in `effects`, retries in `harness`, the card in `kernel`.
//! Distrusts: everything that arrives: packets, names, certificates and answers.
```

The compiler and `./do check` enforce the part that can be written as a rule. For
the rest, a fresh agent reviews the diff and has to quote the line that was
broken. A problem that shows up in two reviews becomes a check, a test or a type.
