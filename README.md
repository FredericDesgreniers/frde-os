<img src="assets/icon.svg" width="64" height="64" alt="">

# frde_os

**An operating system where you ask for software, and it's there.**

Say what you need, and an agent answers with a screen or a small app that runs on
your machine. You both use the same system in the same way, and you can look back at
what either of you did, and undo most of it.

It's written from scratch in Rust, with its own kernel. You can try it
[in your browser](https://frde.me/os).

![A weekend in Kyoto on one page: a map with the places, a plan for both days and the budget as a ring. Below it, the agent is working on "Add a tea ceremony on Sunday at 15:00"](docs/pictures/hero.webp)

The agent made every app in these pictures except Maps, each from a few requests such as
"add a tea ceremony on Sunday at 15:00", with made-up data where it needed some.

## The ideas behind it

- **Software is an answer.** You don't look for an app that almost fits. You describe
  what you want, use it at once, and change it by asking again.
- **The agent is part of the system, not an app in it.** It's a layer above
  everything, there wherever you are. It can see and change all that you can, and
  never has to ask for permission.
- **Nothing happens out of sight.** You, the apps and the agent all go through one
  path, and each change is saved with who made it. That record *is* the system: files,
  chats, timers and what is inside every app are all built from it.
- **So you can go back.** Undo what the agent did, look at an earlier moment, or bring
  everything back as it was. Pull the plug, and it continues where it was.
- **What can be wrong gets checked.** A model sometimes makes mistakes, so what it makes is
  checked before it runs, and has limits while it does. What comes from outside is
  treated as an enemy until it's checked.
- **It's calm.** Every screen is made of the same few parts, so what an agent made a
  minute ago looks at home. Only the agent is made of glass, and when it turns amber,
  it's working.

## What it can do

### Make the app you need

A tracker, a dashboard, a board for your team, a game. Apps keep their data, react to
keys and clicks, and can go on working in the background.

| A music player, with a cover that the agent drew | A habit tracker for a whole year of running |
|---|---|
| ![A music player with a drawn album cover, controls and a queue](docs/pictures/player.webp) | ![A year of running as small squares, with streaks and a button for today](docs/pictures/habits.webp) |

There is no sound yet, so the player only looks the part.

### Bring in the world

Apps and the agent can use the web. Maps, with places and routes, comes with the system.

| The real weather in Lisbon | The way by bike from Amsterdam Centraal to the Rijksmuseum |
|---|---|
| ![The weather in Lisbon now, the next 24 hours as a curve, and the week](docs/pictures/weather.webp) | ![A map of Amsterdam with a cycling route from Centraal to the Rijksmuseum](docs/pictures/maps.webp) |

### Go back in time

Drag through what happened, see your apps as they were, and bring back one of them or
everything. The conversation says what each request changed, with an Undo beside it.

| Any moment, as it was | What the agent did, and Undo |
|---|---|
| ![History, with a line to drag and the Kyoto page as it was at an earlier moment](docs/pictures/history.webp) | ![The conversation with the agent, with what each request changed and a button to undo it](docs/pictures/conversation.webp) |

### Use it from another device

The machine can show itself in a browser elsewhere on your network, if you trust
that network: the connection isn't encrypted. Screens fit a phone too, also the ones that
the agent made.

<p align="center"><img src="docs/pictures/phone.webp" width="720" alt="Home, the weather and the music player on a phone"></p>

### And also

- **Files and timers**, for you, the agent and the apps alike.
- **Calendar and Mail** from your Google account, only to read.
- **Threads**, to follow and steer the coding agents that work on your computers with
  [T3 Code](https://t3.codes). Not in the version on the website.
- **Extensions**: an app can give the agent new abilities, and the agent can write such apps itself.
- **Light and dark**, everything by keyboard, and screen readers in a browser.

![Home, with the apps, two timers, and the system's own pages](docs/pictures/home.webp)

## Under the hood

The system is a stack of small layers, from the kernel to the screen, around one durable
log. Each layer says what it owns and what it distrusts, and a machine checks as much of
that as it can. [How it's built](docs/architecture.md) has the layers and the reasons.

## Try it

The quickest way is [frde.me/os](https://frde.me/os), which runs it in your browser.
A web page takes the place of the kernel there, and the rest is the same code.

To boot the real thing, you need Linux, `qemu-system-x86`, `ovmf`, a C compiler
for the tests, Rust through `rustup`, `bun`, and `cargo install --locked cargo-deny`.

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
it, so keep important data elsewhere. It doesn't run on real hardware yet, and has no
sound or photos.

The [reference](docs/reference.md) has more on running it, writing apps, what the tests
guarantee, and the limits.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer. The fonts
have [their own](assets/fonts/LICENSES.txt). What you send in to be included is
under both, unless you say otherwise.
