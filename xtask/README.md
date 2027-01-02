# xtask

**Change an operating system, and know in minutes that it still works.**

xtask is what's behind `./do`. It builds [frde_os](../README.md), boots it, attacks it, and puts it online. Every change to the system goes through it, and most of them are written by agents.

```sh
./do run      # boot it, in a window or in your browser
./do quick    # what can be found in a second
./do review   # what a reviewer needs to know
./do land     # check everything, move main, and put it online
```

## What that looks like

### Only do what the change could break

Each compile, test and boot is a job that says which files it needs. If a job already worked with exactly the same files, it isn't done again, also when that was in another checkout on the same computer.

This is how a real landing ended:

```text
ok     452 jobs ran in 227 s. 584 did the same before, and so did 1119 of 1700 tests.
```

### Skip without guessing

A job runs in a closed folder, with only the files that it named. If it forgot one, the file isn't there, and the job fails. So a mistake in the list shows up as an error, and not as a test that was skipped when it shouldn't be.

Every night, `./do check --all` can run everything again and skip nothing, to see that this holds.

### Test the tests

A passing test says little if it would also pass without the code. So the rules that matter most are in [`rules.toml`](../rules.toml), 463 of them, each with what the code looks like without it:

```toml
[[rule]]
rule = "An approval counts only if a known passkey signed it"
file = "crates/harness/src/permits.frde"
code = "answers_this && nobody_drew_around_the_page && page && there && (checks.signed)(&key, &all, &signature)"
without = "answers_this && nobody_drew_around_the_page && page && there"
test = "crates/sim/tests/permissions.frde nobody_approves_for_the_person"
```

xtask takes the rule out and runs the test. If the test still passes, the change can't land:

```text
Nothing guards "An approval counts only if a known passkey signed it": without it,
"crates/sim/tests/permissions.frde nobody_approves_for_the_person" still passes. Either that
test got weaker, or it never tested this. Make it fail without the rule. Don't remove the rule.
```

### Pull the plug

Simulated machines find most mistakes. Then 29 cases boot the real kernel in QEMU, and cut its power, damage its disk, give it a hostile network, and crash it on purpose.

```sh
./do e2e powercut bad-disk panic
```

### Nobody approves their own work

`./do land` wants a review of exactly this change, which `./do review` prepares for a fresh agent. An edit after the review needs a new one. Changing who may use what, or how any of this is checked, also needs a yes from the owner.

## How a change lands

1. **Look.** Layers, comments and rules are checked in about a second, before anything waits.
2. **Merge.** `main` comes into the branch, so what's tested is what will be there.
3. **Run.** All jobs form one graph. What one makes, others need, and the rest runs side by side, as far as cores and memory allow. What failed last time goes first.
4. **Move.** `main` moves to what was checked. If someone else moved it meanwhile, that's merged and checked too.
5. **Publish.** The new version goes to [frde.me/os](https://frde.me/os).

## Where to look

| | |
|---|---|
| [`graph.frde`](src/graph.frde) | Which jobs there are, and what each needs. How they run is in [`jobs`](https://github.com/FredericDesgreniers/frde-infra), which other repos use too. |
| [`rules.frde`](src/rules.frde) | Takes out the rules, one at a time. |
| [`marks.frde`](src/marks.frde) | Which functions a test enters, to know when it can be skipped. |
| [`land.frde`](src/land.frde) | Reviews, the owner's decisions, and moving `main`. |
| [`e2e.frde`](src/e2e.frde) | The real boots. |
| [`vm.frde`](src/vm.frde) | A machine in QEMU, and what it reaches outside. |

## What it doesn't do

xtask is made for this repo, and isn't a build tool for others. It needs Linux. An update of the Linux kernel makes every job run once more, and a few always run, such as clippy for what is still Rust.

[How several repos share this, with the database and a dashboard →](https://github.com/FredericDesgreniers/frde-infra) · [All commands, and how the tests work in detail →](../docs/reference.md#test-it)
