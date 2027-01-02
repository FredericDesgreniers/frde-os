# Working on frde_os

An operating system in frde-lang, our own language (`frde-lang/`), with an agent harness at its core. Read `README.md`
first for the principles and layers, then `docs/reference.md` for the commands,
the limits and the rules that the tests enforce.

## Decisions that stand

- **Our own kernel.** No Linux underneath, and no C in the kernel.
- **Everything goes through the harness.** All state is a reduction of the event
  log, also inside apps. Nothing may live only in memory, unless it's fine to
  lose, such as half-typed text. An agent must be able to read and change all of it.
  So what only the page or the kernel knows is told to the harness, which makes an event of it.
- **Agents are unrestricted inside the machine.** What they do there can be undone. A
  request to a place outside that the person guards waits until they approve it with a passkey,
  and nothing else does, but a change to the passkeys themselves, and only the person adds one:
  see `docs/permissions.md`, which also says what of this is built. Every event records who caused it.
- **T3 Code stays open.** Threads need no approval, on purpose, though whoever can write to one can go around all of this.
- **Never limit what an agent can do** in another way. Only manage how much the model is shown at once,
  say what was left out, and let it read the rest. What doesn't fit is kept whole in a
  file. Only what the machine itself can't hold or finish is a reason for a bound, and
  the agent is told when it meets one.
- **Durable first.** An effect starts only after its event is flushed to disk.
- **Secure from the start.** What comes from outside is an enemy until it's checked.
  Encryption has to survive a quantum computer, and no dependency has a known hole.
- **Screens are built from the components in `crates/ui`**, also the system's own pages.
  The shell itself draws only the backdrop (wallpaper, the light in the room, the
  fade at the top), the status line and the agent's layer.
- **The agent is a layer above everything**, and the only thing made of glass. Amber
  in the pill means that it's working, and nothing else.

## Layers

- The top of each `lib.frde` or `main.frde` says what the layer owns, what it never
  does, where that goes instead, and what it distrusts. Read it before you add something there.
- `layers.toml` says who may use what. Changing it, or making a contract weaker,
  is the owner's decision: ask first. So is changing this file, the
  checks or the review. After a yes, land with `./do land --owner-said-yes`.
  A yes counts in whatever thread the owner gives it, so don't ask for it again. Whoever passes it on links that
  thread, and whoever lands reads the yes there first. It covers what the owner was shown, and no more.
  What an agent thinks of a change is never a yes.
- Put a rule where it's strongest: a type that makes the mistake impossible, then
  `./do check`, then a test, and a review only for what needs judgement. When a
  review finds the same kind of problem twice, move it up.
- `rules.toml` lists the rules that matter most, each with the test that guards it.
  `./do check` takes them out one at a time and fails if a test doesn't notice. When a
  review finds a rule that nothing guards, add it there. Removing one is the owner's decision.
- Every layer that distrusts something has a test under `attacks` in `layers.toml`
  that plays the enemy. A new way in from outside needs one too, in the same change.
- `deny.toml` refuses dependencies with known holes. Update or replace the
  dependency. An exception is the owner's decision, and says why it can't hurt us.
- The system's own keys and passwords never go into the log, a prompt or an error message.
- An exception to a lint needs a reason next to it. Prefer `expect` over `allow`,
  because it goes away when the problem does.

## Working next to others

- Work in your own worktree and branch, never in someone else's:
  `git worktree add ../frde-os-<topic> -b <topic> main`. Its `target` can reach 11 GB.
- `frde-lang/`, `frde-db/` and `frde-infra/` are repos of their own, which other projects use too. Edit them here like the rest, and `./do commit <message>` commits
  in all of them. Review and landing are one for all: see "Several repos" in `docs/reference.md`.
- Keep to one topic. `main` must always build and pass.
- Each checkout has its own virtual machines under `run/`. `run/main/disk.img` in
  the main folder is the owner's own machine: never erase, open or change it. Use
  `./do run --name=<topic>` for yours, and `--fresh` to start it over.
- Changes to what is on disk (event types, the log's layout, snapshots) must still
  open old disks. Two branches that both change these will clash, so do it in one.

## Before you call it done

```sh
./do test sim screen   # the tests for what you changed, while you work
./do quick     # what takes a second, also at every commit
./do review    # prints a brief. Give it to a fresh agent that didn't write the change.
./do land      # merges main, runs check and e2e, moves main to your branch, and puts it on frde.me/os
./do check     # layers, clippy for what stays Rust (warnings fail), dependencies with known holes and everything simulated
./do rules     # only its last part, when you work on a rule in rules.toml or its test
./do e2e       # real boots in QEMU, 900 MB each
```

- **Don't run `check` and `e2e` before you land.** Landing runs both, and would do it again. Run the tests for what
  you changed, get a review, and land. `./do check` is for when you want to know about all of it earlier.
- **Landings and checks may wait in a queue**, if this computer has one (`frde-land status`). It works in a folder of its own, so go on
  working in yours. It also pushes `main` of each repo and puts it online, once nothing else waits. `frde-land cancel <n>` takes one out, `frde-land log <n>` names the file with all that was said.
- **If the queue is on another computer**, as on a Mac, `./do land` and `./do check` hand over to it, and nothing lands if it can't be reached. `./do update` gets the newest `main` from there first.

- **Land as you go.** As soon as a piece of work is whole, land it, so that the other agents build on it. Never push `main` if there is a queue: only it does.
  Without one, run `git push origin main` then, first in each repo inside that moved. GitHub may be only a copy of `origin`, and then nobody pushes there. Don't collect
  finished work in a branch, and take `main` into yours often, with `./do update`: git alone can't merge the repos inside.
- **What lands goes online**, to everyone. If a change also needs one in the
  website, push that there first, in a form that works with both versions. If
  landing says that the website stayed behind, solve it and run `./do publish`.
- **`./do quick` takes a second**: layers, comments, and whether `rules.toml` names code that is there. It runs at every commit if
  `git config core.hooksPath xtask/hooks` was run once for all worktrees, and before a review and a landing.
  If you change code that `rules.toml` names, change its entry too, and keep the rule.
- Get into the queue with `./do land`, from the worktree where the review was written (`run/review`).
- A new library needs a test program that is built with `--all`, or its functions count as never checked: see `looks_for_mistakes_in_what_nothing_uses` in `xtask/src/lang.frde`.
- All of it is one graph of jobs (`xtask/src/graph.frde`), which takes what worked before from every checkout on this computer, so running it
  again is cheap. A job sees only the files that it names. If one fails because a file isn't there, name it there. For one test, use `./do test sim screen undo`.
- `./do land` is the only way into `main`. Never move `main` by hand, and never
  write a review of your own work. Any edit after a review needs a new one.

- Rust comes from `~/.cargo/bin`, in the version that `rust-toolchain.toml` pins.
- New behaviour needs a test in its own layer. If it can be interrupted, add it
  to a chaos test too, and check that the failure you fear really happens in it.
- A chaos failure prints a seed, and `SEED=<n>` repeats it. Fix the cause, never the seed.
- The e2e case `internet` uses real sites, so it can fail because of them. Try it again.
- Tests use the simulated model. `./do eval` calls real ones and costs money: run
  it only when you changed `instructions.md` or what the model is shown.
- The model key is in `~/.config/frde-os/openrouter-key`. Never print, copy or commit it.

## Style

- The simplest thing that works. Little code, few dependencies, no unused options.
- A comment is the last resort, and the goal is none. First make the mistake impossible with a type or a boundary,
  then name the concept, then test the promise in a test named after it. Only what none of these can say
  is a comment, and starts with `// WHY: ` or `// SAFETY: `. `./do check` refuses every other new one, but for the contract at the top of a layer.
  Never add a type, a test or a longer name that is worse than no comment at all, or that makes the code slower.
- Text on the screen is for people, not developers.
- `harness`, `net`, `effects`, `ui`, `app` and `shell` are `no_std` and have no unsafe code.
- Update `docs/reference.md` when behaviour or limits change, and `README.md` when
  the principles or layers do. Keep the README short.
