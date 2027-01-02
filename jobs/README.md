# jobs

**Several repos, one computer, and nothing done twice.**

jobs runs what a repo needs to build and test. Each repo only says what its jobs are. Everything else is shared: the cores, the results, the line of what waits to land, and the page where you watch it.

## How it fits together

```mermaid
flowchart TB
    subgraph repos["Each repo has its own"]
        direction LR
        os["<b>frde_os</b><br/>./os, made from xtask/<br/>compiles, tests, rules, boots"]
        other["<b>another repo</b><br/>./do, made from xtask/<br/>compiles and tests"]
    end

    queue["<b>Landing queue</b><br/>one branch at a time"]
    jobs["<b>jobs</b><br/>what to skip, and what runs next"]

    subgraph computer["All of them share"]
        direction LR
        db[("<b>frde-db</b><br/>what worked before,<br/>and each landing")]
        kept["<b>Files</b><br/>programs and screenshots,<br/>named after their content"]
        room["<b>Room</b><br/>cores and memory"]
    end

    page["<b>Dashboard</b><br/>follows the database"]

    os & other -->|"a commit to land"| queue
    queue -->|"starts ./os or ./do"| jobs
    jobs <--> db
    jobs <--> kept
    jobs <--> room
    queue <--> db
    db --> page
```

`jobs` never knows which repo it works for. That's why it scales: another repo brings its own list of jobs, and what it shares stays as it is. Without a landing, `./os e2e` or `./do check` use it directly.

| | Whose is it? | What it knows |
|---|---|---|
| `xtask/` | one for each repo | Which jobs there are, and which files each one needs |
| `jobs/` | shared | How to run any job, and when it can be skipped |
| [`frde-db`](../frde-db/README.md) | one for each computer | What happened, and when |
| Landing queue | one for each computer | Who is next, and what has to go online afterwards |
| Dashboard | one for all | Nothing of its own. It shows what the database says |

## What you get from sharing

### Work counts everywhere

A job is known by the content of all that it sees, and not by its repo, its branch or its folder. So if one checkout compiled something, the others take the result from there.

### Everyone fits on one computer

Each job says how many cores and how much memory it takes, and begins when there's room, whoever it belongs to. While a landing waits for room, nobody else starts something new.

### You can watch it

jobs writes down each step as it begins and ends. The queue puts that into the database, and the dashboard follows it there. This is a real landing of frde_os: each dot is a job, a filled one ran, and an empty one was known from before.

![A landing on the dashboard. Lines lead from the compiled parts to the kernel and the web page, and from there to 29 real boots. Below, each test program has its tests around it, and most of them were known from before](../docs/pictures/landing.webp)

Because the database forgets nothing, you can also play a landing again, or ask what took longest.

### You can see what the machine saw

A job can show pictures, also when it fails. The real boots of frde_os do that: they take screenshots inside QEMU, which end up in `run/shots` of the checkout that ran them. This one was taken after the power was cut and the machine had started again:

![The page Today, with a plan, a timer and a chart, after a power cut](../docs/pictures/after-a-power-cut.webp)

They aren't on the dashboard yet. A boot that is skipped takes no new ones.

## When something is missing

- **No database?** Everything runs, and nothing is remembered.
- **No queue?** `./os land` does the same work by itself.
- **No dashboard?** `frde-land status` says it in the terminal.

## Add a repo

1. Write an `xtask` that lists its jobs, with this library. The one of frde_os is in [`graph.frde`](../xtask/src/graph.frde).
2. Put a small script next to it that compiles and starts it, as [`./os`](../os) does.
3. Tell the queue about it, if it should land there. Each repo is named in the queue's own code so far.

## Where it is today

Two repos use it: frde_os and a private one, which has the queue and the dashboard in it. So you can use `jobs` and `frde-db` from here, but not those two. All of it is on one computer, as results aren't shared between computers yet.

[How a change to frde_os lands →](../xtask/README.md) · [How skipping works in detail →](../docs/reference.md#test-it)
