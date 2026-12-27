<img src="assets/icon.svg" width="64" height="64" alt="">

# frde_os

An operating system with an agent harness at its core, written from scratch in
Rust. There is no Linux underneath: one 3 MB UEFI program boots the machine and
runs everything, including its own network stack.

An agent can answer with a view, or with a small app: code that runs on the
machine and reacts to keys, clicks and events without calling the model again.

Everything that happens is a command. Commands become events, events are made
durable, and only then does anything act on them. You, a timer and an agent all
use the same path, and an agent may do anything you can.

## Try it

```sh
./os run            # boot in a QEMU window (--fresh erases the virtual disk)
```

Without a display, as over SSH, it prints an address to open in your browser
instead (`--web` always does this). Anyone who has the whole address can use the
machine, and the connection is plain HTTP, so keep it to networks you trust.
`--name=x` runs a second, separate machine with its own disk.

Put an [OpenRouter](https://openrouter.ai) key in `~/.config/frde-os/openrouter-key`
and a real model drives it. Ask for anything: `make a morning dashboard`, `what's
on news.ycombinator.com?`, `make a snake game`. `--model=vendor/name@low` picks another model and how
hard it thinks. The key stays on the host, which prints the cost of every call.
Prompts, chat and the start of each file go to OpenRouter.

Without a key, or with `--model=simulated`, a free script answers instead. It knows
`plan my day`, `look at example.com`, `send a message`, `set a 5 minute timer`,
`write a note`, `delete a file` and `make a game`. The network is real: `/get news.ycombinator.com` downloads a
page. `/help` lists the commands that work without a model. Stop it at any
moment and run it again: everything that was saved is still there.

Needs `qemu-system-x86`, `ovmf`, a C compiler for the tests, and Rust through `rustup`.

## Test it

```sh
~/.cargo/bin/cargo test    # simulated disk, network, power cuts, hostile models, fuzzing
./os e2e                   # real boots in QEMU, with typed input and pulled plugs
./os eval [model...]       # score real models on 36 everyday requests, three times each (--detail shows failures)
CHAOS_RUNS=700 ~/.cargo/bin/cargo test -p fos-sim --test world_chaos   # longer soak
CHAOS_RUNS=700 ~/.cargo/bin/cargo test -p fos-sim --test net chaos     # the same for the network
```

A chaos failure prints its seed. `SEED=<n> cargo test -p fos-sim --test
world_chaos replay` repeats it exactly. Screenshots from `e2e` go to `run/shots`.

## Layers

| Crate | What it does |
|---|---|
| `crates/log` | Append-only event log: checksums, two mirrors, snapshots, repair |
| `crates/harness` | Commands, state, effects, agent turns, recovery |
| `crates/net` | Ethernet, ARP, IPv4, DHCP, DNS, TCP, HTTP and HTTPS |
| `crates/ui` | Component schema, design tokens, layout, text, glass and drawing |
| `crates/app` | The language apps are written in, and its limits |
| `crates/shell` | The screen: pages and views, and the agent's pill and conversation on top |
| `crates/kernel` | Boot, memory, interrupts, drivers, and the main loop |
| `crates/sim` | Simulated disk, internet, model and world, and the tests that use them |
| `xtask` | Builds, runs and tests the OS in QEMU |

All but `kernel`, `sim` and `xtask` are plain libraries with no OS underneath
and no unsafe code, so the simulator runs the same code as the machine.

The network stack is ours except for encryption, which comes from rustls and
RustCrypto. The simulator tests it against a different TCP (smoltcp) and a
different TLS implementation (ring).

## The screen

The page fills the screen, and the agent is a layer on top of it.

- You talk to it in the pill at the bottom. Its ring turns amber and the room
  lights up while it works. What it says shows above the pill for a moment, and
  problems stay until you press Esc.
- Click the pill, or press Super, and it grows into the whole conversation, with
  every screen at its top. Super again, Esc or a click beside it closes it.
- Type the name of a screen to go there, without asking the model.
- Cards that an agent changed glow for a moment. That comes from who saved the
  view in the log. In an app, only new code counts, not a changed variable.
- During a game the pill shrinks to its ring. Esc or Super brings it back.
- Only the agent is made of glass. It limits how bright or dark it gets, so that
  text on it stays readable over any picture, and the tests check that.

Everything is drawn by the processor. While only the agent moves, only its part
of the screen is drawn again.

## What an agent can do

Everything, without asking: files, timers, views, messages, web requests with
any method, prompting itself, and restarting. Every event records who caused it.
`Runtime::run` in `crates/harness` is the one place every command passes, so
that is where a later layer could judge them.

## Apps

A view is either a fixed tree of components or code that returns one. The code
is a subset of JavaScript, run by our own interpreter:

```js
let state = {count: 0};                  // also survives new versions of the code
let every = 1000;                        // milliseconds between ticks
function tick() { state.count++ }
function key(k) { if (k === " ") state.count = 0 }
function event(e) { if (e.type === "timer") os({do: "theme.set", name: "light"}) }
function view() {
  return [
    {type: "text", text: `${state.count} seconds`},
    {type: "button", label: "Reset", action: () => { state.count = 0 }}
  ];
}
```

An app is a reduction of the log and holds nothing itself. For each key, press,
tick or system event, the harness loads the app's variables, runs the code once,
and writes one event with the input and what it changed. Commands the app gives
are in the same batch, so a power cut leaves all of it or nothing. The screen
runs `view()`, which can't change anything.

Because of that an agent can read every variable of every app (`view.read`), use
it like you do (`app.press`, `app.key`), and change any part of it (`app.set`).

- `os(command)` does anything an agent can do, including asking the agent.
  `read(path)` and `files()` read files. A `canvas` component draws shapes and
  takes clicks.
- New code is tried on a copy first. If it fails, the agent gets the error and
  the line, and the old version stays.
- Each call has a limit on steps and memory, so a stuck app shows an error
  and the machine keeps running.
- Only the app on screen ticks. All of them hear `event(e)`, open or not.
- Ticks are written together every quarter of a second, so a power cut can take
  back that much of an app's own motion. What you or an agent do is written at once.
- What's typed into a field becomes an event when a button is pressed, not letter by letter.
- An app's variables hold at most 128 KiB together. Functions made while it runs
  can't be kept, and are refused with an explanation.
- Classes, regular expressions and `async` are missing.
  `crates/harness/src/instructions.md` describes the rest.

## Rules the tests enforce

- An event reported as saved is never lost, whenever the power fails.
- An app, the commands it gave and what it was given always agree, whenever the power fails.
- Damage to one mirror is repaired. Damage to both is refused, never hidden,
  except when it hits only the very last batch: that looks like a torn write.
- Messages and web requests that change something are never repeated by
  themselves. If one is interrupted, the user or an agent decides.
- Work that needs the network waits for it, also across restarts.
- Downloads arrive exact or not at all, however bad the connection.
- A site with an expired, mismatched or untrusted certificate is never sent anything.
- Any component tree from a model is either rejected or drawn inside its area.

## Not there yet

- **Real hardware.** Only virtio disks and network cards and PS/2 input work. A
  PC needs NVMe, USB and its own network card driver.
- **Network limits.** IPv4 only, and only outgoing connections. Files hold at
  most 64 KiB, so longer pages are cut off.
- **Isolation.** Everything runs in one address space on one core. There are no
  separate processes. Apps are held in by their interpreter, and don't tick in
  the background.
- **Full history.** Compaction keeps the state and drops old events.
