# frde-infra

**Several repos, one computer, and nothing done twice.**

What checks a change, lands it and puts it to work. Each repo only says what its jobs are. Everything else is shared: the cores, the results, and how `main` moves in all repos that a change is about.

```sh
./do commit "Ask the database in one go"   # in every repo that you changed
./do land                                  # merge, check and move all of them together
```

## Three libraries

| | |
|---|---|
| [`jobs`](jobs/src/lib.frde) | Runs compiles and tests side by side, each closed in with only the files that it named, and skips what worked before |
| [`landing`](landing/src/lib.frde) | Merges `main`, knows which review counts for what, and moves `main`, in one repo or several |
| [`deploys`](deploys/src/lib.frde) | Puts a new version to work on a computer, and goes back if it doesn't answer or lost something |

They're written in [frde-lang](https://github.com/FredericDesgreniers/frde-lang), and remember in [frde-db](https://github.com/FredericDesgreniers/frde-db).

## Work counts everywhere

A job is known by the content of all that it sees, and not by its repo, its branch or its folder. So if one checkout compiled something, the others take the result from there. This is how a real landing of an operating system ended:

```text
ok     452 jobs ran in 227 s. 584 did the same before, and so did 1119 of 1700 tests.
```

If a job forgot to name a file, the file isn't there, and the job fails. So a mistake shows up as an error, and not as a test that was skipped when it shouldn't be.

Each job also says how many cores and how much memory it takes, and begins when there's room, whoever it belongs to.

## One change, several repos

A repo has the others that it uses inside its folder, as git's submodules. So one commit names the exact version of everything, and that is what was tested.

```mermaid
flowchart LR
    edit["Edit files in<br/><b>any of the repos</b>"] --> commit["<b>./do commit</b><br/>each repo gets its commit,<br/>and the outer one names them"]
    commit --> check["<b>./do land</b><br/>merges each main,<br/>runs all checks"]
    check --> move["<b>main</b> moves<br/>in each of them"]
```

- **Nobody fetches, pins or orders anything by hand.** `./do` puts each repo where the commit wants it, and leaves one alone that you worked in.
- **Two changes to the same repo don't clash** over its version. If both can be merged, they are.
- **One review covers all of it.** An edit afterwards needs a new one, in whatever repo it is.
- **Other repos that use the same one stay as they are**, until they take the newest with `./do update` and land that with their own checks.

## Watch it

`jobs` writes down each step as it begins and ends, so a page can follow it in the database. Each dot is a job. A filled one ran, and an empty one was known from before.

![A landing on a dashboard. Lines lead from the compiled parts to the kernel and the web page, and from there to 29 real boots. Below, each test program has its tests around it, and most of them were known from before](pictures/landing.webp)

Because the database forgets nothing, you can also play a landing again, or ask what took longest.

## Use it in your repo

1. Write a program that lists your jobs. The one of frde_os is in [`graph.frde`](https://github.com/FredericDesgreniers/frde-os/blob/main/xtask/src/graph.frde).
2. Name it as the `tool` in your `layers.toml`, and copy [`./do`](https://github.com/FredericDesgreniers/frde-os/blob/main/do), which compiles and starts it.

## Where it is today

It's on Linux only, and all of it on one computer, as results aren't shared between computers yet. Without the database everything still runs, and nothing is remembered.

[How all repos fit together](https://github.com/FredericDesgreniers/frde-ecosystem) · [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE)
