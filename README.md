<img src="assets/icon.svg" width="64" height="64" alt="">

# frde_os

**One computer, for you and your agent.**

frde_os is an operating system written from scratch, including the kernel. You
and an LLM agent use it at the same time, both interacting within the same harness.

[Try it in your browser](https://frde.me/os).

![Connect Four, just won by the agent with yellow. Above the prompt it says "Playing yellow in column 4 to complete the diagonal from the bottom-left corner", with a button to undo that](docs/pictures/hero.webp)

The agent wrote this game, then played it and won. It drops its pieces on the same board
you do, and Undo takes a move back.

## More examples

| Earthquakes of the past day | The space station, right now |
|---|---|
| ![A world map with the earthquakes of the past day, while the agent is working on "Tell me when there is one of 6 or stronger"](docs/pictures/quakes.webp) | ![A map with the space station east of Japan, the path it flew, its speed and its height](docs/pictures/iss.webp) |
| Live from the USGS. Here the agent is adding an alert for magnitude 6 and up. | Its position is updated every 5 seconds, and the line is the path it flew. |

| A bike ride through Amsterdam | Home |
|---|---|
| ![A map of Amsterdam with a cycling route from Centraal to the Rijksmuseum](docs/pictures/maps.webp) | ![Home, with Connect Four, Earthquakes, Maps and Space Station, and the system's own pages](docs/pictures/home.webp) |
| Maps is one of the few apps that we wrote. The agent looked up this route in it. | Everything the agent makes stays here. Apps keep their data, and can keep working when they're closed. |

## How it's designed

**You and the agent have the same controls.** Whatever you can press, type or open, the
agent can too, and nothing inside the machine asks for permission. The exception
is your passkeys, which approve requests: only you can add one, and later changes to them wait
for your approval. The prompt is on every screen, and turns amber while the agent works.

**Every change is an event in one log.** Your files, the timers and the variables inside
each app are all computed from that log, and each event says whether you, the agent or an
app caused it. After a power cut, the system reads the log and carries on.

**You can go back.** Undo takes back what the agent did. For anything earlier, ask it to
bring back a file, an app or the whole system as it was.

**The agent's code is tested before it's used.** A new version of an app first runs on a
copy. If it fails, the agent gets the error and you keep the version you had.

**All screens are made from the same parts.** An app the agent wrote a minute ago looks
like the rest of the system, and fits on a phone.

<p align="center"><img src="docs/pictures/phone.webp" width="720" alt="Home, Connect Four and the space station on a phone"></p>

## What's in it

- Files, timers, web requests, and apps that run in the background.
- Maps, with search and routes.
- Your Google Calendar and Gmail, read-only.
- Threads, to follow and steer your coding agents in [T3 Code](https://t3.codes).
- Extensions, which give the agent new abilities. It can write those itself.
- Programs made for Linux and Windows, also with windows, such as games. They get copies of your files, and no network or sound. The one that shows T3 Code reaches the T3 Code of the computer around it, and nothing else. The demo on the website leaves them out.
- The same machine on your other devices, through a browser.
- Updates that come by themselves in a quiet moment, while the page stays open with what you were typing.
- Light and dark themes, full keyboard control, and screen reader support in the browser.

## Under the hood

[How it's built](docs/architecture.md) explains the layers, the log, and how the tests
simulate a whole machine, power cuts included. Everything it knows is in
[a database of its own](https://github.com/FredericDesgreniers/frde-db), which keeps what was true and when. The system is written in
[a language of its own](https://github.com/FredericDesgreniers/frde-lang), which compiles the whole kernel in about two seconds. Every
change is built, attacked and put online by [xtask](xtask/README.md), with [frde-infra](https://github.com/FredericDesgreniers/frde-infra),
which lands it in all repos that it's about.

These are repos of their own, for anyone to use. [How they work together](https://github.com/FredericDesgreniers/frde-ecosystem).

## Try it

The quickest way is [frde.me/os](https://frde.me/os), which runs it in your browser.
A web page takes the place of the kernel there, and the rest is the same code.

To boot the real thing, you need Linux, `qemu-system-x86`, `ovmf`, a C compiler
for the tests, Rust through `rustup`, `bun`, `node`, `curl`, and `cargo install --locked cargo-deny`.

```sh
git clone https://github.com/FredericDesgreniers/frde-os && cd frde-os
./do run      # boot in a QEMU window, or in your browser if there is no display
./do check    # layers, lints and everything simulated
./do e2e      # real boots in QEMU
```

`./do` gets the other repos by itself the first time.

Without a model, a free script answers a few requests, such as `plan my day` or
`make a game`. For a real one, put an [OpenRouter](https://openrouter.ai) key in
`~/.config/frde-os/openrouter-key`. Calls cost money, and send OpenRouter what
the agent sees: chat, what you last did in apps, the start of the latest files, what it
reads, and the open app.

## Status

An early experiment that runs in QEMU. The agent has full access to everything in
it, so keep important data elsewhere.

The [reference](docs/reference.md) has more on running it, writing apps, and what
the tests guarantee.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer. The fonts
have [their own](https://github.com/FredericDesgreniers/frde-lang/blob/main/libraries/web-ui/fonts/LICENSES.txt). What you send in to be included is
under both, unless you say otherwise.
