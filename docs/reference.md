# frde_os reference

The details behind the [README](../README.md) and [how it's built](architecture.md).

## Try it

```sh
./do run            # boot in a QEMU window (--fresh erases the virtual disk)
```

`./do` was called `./os` before, and that name still works. New text, scripts and services say `./do`.

Without a display, as over SSH, it prints an address to open in your browser
instead (`--web` always does this). Anyone who has the whole address can use the
machine and gets a copy of everything in it, and the connection is plain HTTP, so keep it
to networks you trust.
`--name=x` runs a second, separate machine with its own disk.

That page is the one of the [web version](#in-a-web-page), without the demo. The machine stays
where it is, and your browser draws the screen itself, so typing, scrolling and everything that moves
don't wait for the network. What changes something does: it's done once the machine has saved it.

- `link` has what they tell each other, the same as between tabs of the web version. The browser starts
  from the machine's state and applies the events that follow. Each browser is a screen of its own.
- The notes go through a WebSocket to `xtask/src/relay.frde`, and from there over a port of a virtual console
  into the machine (`kernel/src/wire.frde`). The machine's network doesn't lead there.
  When the relay is slow, the machine waits, so nothing is lost on the way.
- The page and its program go out packed with zstd, or gzip for browsers that don't know it and in the first seconds, while
  the other is still being made. Without the `zstd` program it's always gzip. Browsers only take zstd over HTTPS or from this computer.
  The notes are packed too, if the browser can (`permessage-deflate`), and each only says what is new compared to those before.
  A short one goes without a table of codes, which halves it: a tick of a small game takes about 16 bytes.
- **A slow browser skips ahead.** Each browser says what arrived, at most 5 times a second. The machine lets only so much be on its way:
  more while it arrives in time, half as much once it's late (`link/src/way.frde`). What happens meanwhile waits in the machine, where ticks of
  one app become one event, so the browser sees fewer of them and isn't further behind each second. A connection that is only far away gets every tick.
- **Who comes back only gets what it missed.** The machine keeps the last 1 MB of events for that, counted as JSON (`link/src/lately.frde`). It sends the whole state
  if more happened, if the state is shorter, if the machine started again, or if the page was loaded again. What was erased goes from there at once.
  With what was missed comes a fingerprint of the whole state, and a browser whose copy isn't the same then asks for all of it.
- If the connection breaks, the page tries again, and says "Connecting…" after 3 seconds. After 15 without a
  word, it says that the computer may be off. When you come back to the page, it checks the connection, and
  makes a new one after 2 seconds without an answer. Otherwise it does that after 10. What you did meanwhile is
  kept and then sent, but for keys that an app would get while the page says that it isn't connected: nobody saw what they were for. Something that was on its way may have been done or not, and it tells you to check.
- A browser that is silent for 50 seconds, because its computer sleeps or lost its network, is gone. It answers by itself when it's asked, every 20 seconds.
  While a long note comes, which can take minutes, it says every 10 seconds that it still listens.
- When a machine comes back as another version, the page goes on as that version too, with what is half done (see [Updates](#updates)).
- At most 15 browsers can join, next to the machine's own screen. A note from one can be 4 MB. Each gets
  the state in turn. If 64 MB waits for a wire that nobody reads, everyone starts from the state again.
- Browsers only let a page use the clipboard with HTTPS, so without it, what you copy stays in the machine.
- The first start builds the page, which takes a minute or so. `./do build` does that too.

The same address with `screen` at its end shows pictures of the machine's own screen instead, also when
the machine doesn't start. It needs much more of the network. A tap on a text there brings up a phone's
keyboard, a finger scrolls, and two fingers zoom in. The keys are those of a US keyboard, so é arrives as e,
and a letter of another alphabet not at all. That page has no automatic test, only what the machine tells
it (e2e case `texts`). The connection of the first one has (`crates/sim/tests/link.frde`, and e2e case `elsewhere`).

`--port=n` is for a machine that is always on. Its address stays the same, and only
this computer can open it. Let something else pass it on to your own devices, such as
`tailscale serve --bg --http=<n> http://127.0.0.1:<n>`. The secret last part of the
address is in `run/<name>/viewer-key`: remove that file to get another one.

Put an [OpenRouter](https://openrouter.ai) key in `~/.config/frde-os/openrouter-key`
and a real model drives it. Ask in your own words: `make a morning dashboard`, `what's
on news.ycombinator.com?`, `make a snake game`. `--model=vendor/name@low` picks another model and how
hard it thinks. The key stays on the host, which prints the cost of every call.
OpenRouter gets what the agent sees: prompts, chat, the last 30 things you did
yourself (what you pressed and typed in apps, and what it changed), the start of the files that changed last, the names of some others, what it reads
of files and pages, the open app or view with its variables, timers,
and messages and web requests that aren't settled. We only use services there with
zero data retention. Some of those still keep what looks like abuse. With your Google account
connected, that includes the events and mails that it looks up, or that are on screen.

Without a key, or with `--model=simulated`, a free script answers instead. It knows
`plan my day`, `look at example.com`, `send a message`, `set a 5 minute timer`,
`write a note`, `delete a file` and `make a game`. The network is real: `/get news.ycombinator.com` downloads a
page. `/help` lists the commands that work without a model, `/undo`
among them. Stop it at any
moment and run it again: everything that was saved is still there.

`--programs=image` adds a disk with [programs for Linux and Windows](#programs-for-linux-and-windows).

Needs `qemu-system-x86`, `ovmf`, a C compiler for the tests, Rust through `rustup`,
`bun`, `node`, `curl`, and `cargo install --locked cargo-deny`.

## In a web page

`crates/web` takes the kernel's place in a browser, and everything above it is the
same code, compiled to WebAssembly. `./do site ~/Code/frde.me` builds it
into the website, whose server has the model's key and the limits on spending.

`./do land` puts every version of `main` on https://frde.me/os. It builds it into
a new copy of the website in `run/site`, runs the website's own tests with `bun`,
pushes, and waits until the page shows it. If that fails, `main` has still moved
and the website keeps the version before. `./do publish` tries again. It only
publishes `main`, and needs the right to push to the website.

- The machine runs in a worker. Its disk is a file of 64 MB that the browser keeps
  for the page. Only one tab can have it, so the machine runs in that one.
  In front of it is a map of which parts were ever written (`web/src/sparse.frde`), because each read is slow in a browser.
- The page starts the worker, which opens the disk, while the program still
  downloads. The website compresses that, and `.bin` in its name is what makes
  Cloudflare keep it close to visitors. `little_is_read_to_start` limits what the disk costs.
- **The first screen needs one small file**, `os.….bin`, a fifth of what there is in all. It has what ran in the visits that
  `crates/web/tests/first.mjs` plays: the lock, the first screen and what is asked there, up to the answer. Of each function it only has
  the parts that ran, and it has the data that they can reach. The compiler puts everything else
  into `rest.….bin` (see `frde-lang/REFERENCE.md`), and what runs the apps is a program of its own, `apps.….bin`. The page downloads these two once the
  first is there. If one is needed before that, mostly because an app has to run, the machine stands still until it's there, and the page says
  "Almost ready…", but not over what opens a locked machine. What is typed meanwhile arrives afterwards, and presses don't. If it can't be loaded, the machine stops
  and goes on from its disk as soon as that works. An app never counts as broken because of this (`crates/web/tests/late.mjs`).
- What the first screen starts to use makes the first file larger. Whatever is large and rarely needed at once is only read when it is, such as the world
  behind a map (`map/src/atlas.frde`), and the whole fonts: `./do fonts` makes small ones with the letters of most first screens, and
  the whole one is read for any other letter.
- Each program has a name made from what is in it. So a browser only downloads what changed, and never mixes two versions. A page whose programs
  are gone loads the new version, at most every 30 seconds.
- `node crates/web/tests/loads.mjs fast3g:<folder> slow3g:<folder>` measures how long a real Chrome takes to show the sky and the machine, and until apps can run, over a
  connection of that speed. The folder is `public/os` as `./do site` builds it. A second folder after another `:` is a version that the browser visited before.
- Until the first picture, the page shows the machine's own sky, in the theme it had the last time, with the mark in front.
  Then the rest of the picture comes up while the sky stays. A bar says how much is here, if that takes a while. Words are only for what is wrong.
  `./do site` gets the sky and the mark from `ui/src/svg.frde`, which makes them from the numbers of the real ones.
- **The disk is always encrypted.** `page/worker.js` seals each block on its way to the file, with a cipher from RustCrypto
  (`crates/vault/src/disk.rs`, a program of 8 KB for the page), and the machine doesn't notice. The key stands at the start of the file. Until
  there is a lock, anyone who has the file can use it.
- **`/lock` puts the key behind a passkey**, and so do the button in About and the first question that someone new gets.
  That comes before the tour, on a new disk and where the browser says nothing against it. "Not now", a lock or any request leads on, and it isn't asked again. There the page itself says how it goes, without the sheet, and a passkey that was made stays for another try. The passkey makes a secret, the
  same each time (browsers call it PRF), and the new key is only kept sealed with that. So this page asks for the passkey before it shows
  anything, and without it someone can only start over. There is no other way in.
  - Before anything is locked, the passkey has to give the same secret twice, because a few browsers made another one each time. Only the first question
    to someone new trusts the first secret, on a machine with nothing on it yet: once someone puts anything there, that question is over. That takes one touch, or two where a browser only gives the secret once the passkey is used.
    In a browser with that mistake, the next visit can't open the machine, and all that's left is to start over.
  - Then the whole disk is copied to a file with a new key and compared. The start of
    that file is written last, which makes it count, and then the old one is deleted. Stopped at any moment, the machine is whole in one of
    the two, and the next start deletes the other. Only if the power goes in the seconds after it's done, that
    depends on how soon the browser wrote down which files there are.
  - The browser keeps nothing else about the machine, locked or not: no answers in its cache, and in its history only the name of the page. Only what the machine opens
    in a tab of its own is there as any other page.
  - A browser or an SSD may keep pieces of a file that was deleted. The key of the old one is one of them, so what was on the disk before the lock could be read
    with these. What came after has another key. So a machine that is locked before anything is on it was never readable.
  - It asks once, until the last tab with the machine closes, or it restarts. The tabs give each other the key, only in memory.
  - It protects from who gets the files: another account on the computer, a backup, a stolen disk. It doesn't protect from someone who uses
    the browser while a tab is open, from extensions that may read the page, or from whoever can change the website, because that sends the program that asks for the passkey.
  - Someone with the files still sees how much was written, and when. If they can also write there, they can delete them, empty a part, put an older copy back, or
    put another machine in its place, one that doesn't ask for a passkey.
  - It's for this browser only. The passkey may be on other devices of the person, but the machine isn't.
  - A lock can't be taken off or get a second passkey yet. Windows of web pages made into Mac apps, and some password managers, can't make the secret. The page then says so, and locks nothing.
  - `crates/web/tests/lock.mjs` does all of this in Chrome, with a passkey that Chrome plays, and looks for the words in the browser's files.
    It also makes each step of locking stop, fail and write something wrong, and moves the machine to another tab in the middle of it.
- Other tabs show the same machine (`tabs.frde`). They start from its state, apply the
  events that follow, and draw that themselves. What you do there goes to the machine as
  a command, and shows once its event comes back. Each tab is a screen of its own: it has its own open view, and
  what you ask for opens where you asked. Files, chats, timers and apps are shared, so the same
  app in two tabs is one app.
- When the tab with the machine is closed, the browser gives the disk to another one. To
  the machine that is a power cut: a model call is made again, and an interrupted
  message is left to you. What was half typed in the other tabs stays. The machine also moves by itself, when it isn't
  busy, from a tab that nobody sees to one that you see, because browsers slow down
  or stop hidden tabs. A tab that hears that it will be stopped lets go of the disk, and starts again when it goes on. What was
  half typed there is lost, and a new tab may have its screen by then. If one was stopped without hearing it, the others say so.
- The screen of a tab that is gone is closed after 10 seconds, so a page that is loaded again
  shows what it did. There can be 16 at once.
- Two apps that tick at the same time take more room in old history than one after
  the other, because only ticks in a row become one event there.
- Tabs with different versions of the page can't share a machine, so a new tab says which one it has, and an older one loads itself again.
- All of this is within one browser. Other devices have a machine of their own, unless it's one that `./do run` shows.
- [frde.me/db](https://frde.me/db) shows the database of the machine in this browser, and `/db` after the address that `./do run` gives shows that of its machine: each event
  and who caused it, files, apps and the rest of the state, all versions of each, how it was after any event, and what changed between two. It follows a tab that has the machine open. Without one it
  reads a copy of the disk, and only the passkey opens a locked one there too. The page knows nothing of files or apps: the database itself says which kinds of things it has, in `k/`, with the beginning of their names, a label and an icon. It can only look: what it says to the machine is a question, and a question has no way to change something.
  An older version of something shows everything as it was then, with a way back. In a wide window the sidebar and the pane beside a table can be dragged wider or narrower, and the browser remembers how wide.
- One answer has at most 20,000 rows and 8 MB of a text, and says when there is more. A tab waits for at most 32 answers. What the state is, apart from files, is only saved every 500 to 5,000 events, and the page says at which one.
  Of a large file that changed, the text is kept with the next state that is saved, so some versions only say that it changed.
- The display sets the pace: the machine goes around once for each picture it
  shows, and ten times a second when nobody sees the page. The shell only draws
  what changed. `only_what_changed_is_drawn_again` limits how much that is, and
  `crates/sim/tests/drawing.frde` compares it with drawing everything: each change in its table by itself, and every
  two of them in turn. By itself, on a page or from a start that its row doesn't exclude, a change also has to look different
  from the same page left alone, and a row that is tried nowhere by itself fails. In pairs, only a press has to change something.
  A new way to change the screen needs a line there. What nobody thought of is searched for at night, see [Test it](#test-it).
- frde_os has the whole window. What belongs to the demo is said inside it, in
  `shell/src/demo.frde`: the first page says which model gets someone's words, and that
  they go through OpenRouter. The page About has the rest below who made the system, the credits and
  "Start over". Only that page can open links. `page/model.json` names the
  model, and `./do site` stops if the website asks another one.
- Closing the page ends the worker, whatever it's doing. What was written but not
  flushed usually survives that, unlike in a real power cut. The simulator covers those.
- The website passes the model's answer on as it comes, and the pill shows what it
  says before the rest is there. That is only on the screen: the log gets an
  answer once it's whole, and one that breaks off is asked for again. On its own
  kernel the machine still waits for the whole answer.
- When you start typing, at most once a minute, the page asks the website to
  connect to the model already.
- The website only lets people use the model, because bots would use up its budget. It answers 401 to who it doesn't know,
  and the page then runs Cloudflare's Turnstile, which rarely asks anything. The website trades its proof for a
  cookie that holds for a day and one address, and the machine asks again, once (`sites.frde`). It usually happens when you start typing.
  `TURNSTILE_SITE_KEY` and `TURNSTILE_SECRET_KEY` at the website turn it on. Everything but the model works without it,
  and the website tells who fails it. Turnstile's program runs in our page and can't be compared with a known one, so it could reach what the
  page can. That trusts nobody new: Cloudflare already carries the whole website.
- Only the model goes through the website, because it costs money. Everything else
  goes from the browser straight to the service. `page/sites.json` lists those: they
  have an API for this and allow it. `sites.frde` keeps to the pace that they ask
  for, and About credits them. Maps get their streets from OpenFreeMap. Apart from Turnstile, the page asks no other site, though
  one of them could redirect it. No message is delivered.
  `crates/harness/src/in_a_page.md` tells the model about all this.
- When something you ask for needs your Google Calendar or Gmail, the agent asks to
  connect them, only to read. What needed them waits for your answer, also when you
  reload the page, and then goes on. "Not now" is for everything that waits. An app that looks for news by itself never asks:
  press Refresh in it. The browser asks Google itself, and keeps the proof in the memory
  of the open tabs: it's gone after an hour or when the last one closes, and the website never
  gets it. What the agent looks up does go to the model, through the website.
- For that, Google must know the website: make a client of the type "Web application"
  with the redirect address `https://<site>/os/signed-in.html`, and put its ID in
  `src/os/google-client-id` of the website. While Google hasn't checked it, only the
  people on its list of test users can connect. Without an ID, nobody is asked.
- A phone shows its keyboard when you tap a text: the prompt, an input in an app, or a
  suggestion, which fills the prompt, so that you can send it at once. The
  machine tells the page where those are, because the page must ask for the keyboard during the tap.
  Enter puts it away, and so does a tap anywhere else, such as on the button that sends.
- What is at the bottom glides along with that keyboard and ends close above it, and an input that
  it would hide scrolls into sight. A browser only says how high the keyboard is once it's there, so the page remembers
  that from the last time and starts at the tap. The first time, it starts when the browser says so.
- `./do check` finds names in the page and `worker.js` that don't exist, with TypeScript through `bunx`. Otherwise only the
  drawing in `worker.js`, the sheet for approvals and the page of the database (`crates/web/tests/db.mjs`) have an automatic test in a browser. The rest is tested in `crates/web`, `crates/sim/tests/browser.frde` and `crates/sim/tests/tabs.frde`.
- The lists for the graphics processor are tested with a simulated one (`crates/sim/src/graphics.frde`). The programs that run on a
  real one (`crates/ui/src/gpu/`) draw some pages in headless Chrome in `./do check`, which compares them with the pixels
  (`crates/web/tests/draws.mjs`). It takes about 10 seconds, only when one of them changed, and needs `google-chrome`, or another one that `CHROME` names.
  Chrome does there what a graphics processor would, so what only goes wrong on a certain one isn't found.
- The e2e case `approvals` opens the page in that Chrome too. It adds passkeys and approves with one, on a device that Chrome plays.

## Test it

```sh
./do check                 # layers, clippy, names in the web page, its drawing in Chrome, and simulated disk, network, power cuts, hostile models, fuzzing
./do check --all           # the same, with all rounds of the long random tests, and nothing is skipped because it passed before
./do quick                 # only what takes a second, and the first thing that a check does
./do night on              # does that every night with what is in main
./do e2e                   # real boots in QEMU, with typed input and pulled plugs
./do eval [model...]       # score real models on 119 requests, three times each (--about-itself only asks how the system is and was, --any-screen only for pages that have to fit a large window, a low one and a phone, --full-machine only on one with much on it), and how much of what they read was cached (--detail shows failures)
./do test sim screen undo                              # one test, by a part of its name
./do test --node sim asking                            # the same as WebAssembly, in Node
CHAOS_RUNS=700 ./do test sim world_chaos               # longer soak
CHAOS_RUNS=700 ./do test sim net chaos                 # the same for the network
./do program sim crates/sim/examples/scale.frde 2.5 0.075   # years of use, in million events and GB of disk
```

`./do test` and `./do language random` run one at a time on a computer, and say so when they wait: the first for each file with tests, and the
second, which makes random programs for the compiler, for all of it. A few tests by name don't wait, unless `CHAOS_RUNS` is set.

A chaos failure prints its seed. `SEED=<n> ./do test sim world_chaos replay`
repeats it exactly. Screenshots from `e2e` go to `run/shots`, also of a boot that fails.

`./do check`, `./do rules`, `./do e2e` and a landing are one graph of jobs (`xtask/src/graph.frde`): each compile, test, rule, boot and look at all
of it is one. A job says which files it sees, what it makes, and how many cores and how much memory it takes. What one makes, others need, and nothing
else decides the order. What failed last time goes first, and then whatever has the longest work behind it.

A job is closed in a folder with exactly the files that it named, without network, and with nobody's home (`frde-infra/jobs/src/closed.frde`). So a file that somebody forgot
to name makes it fail, and never makes it be skipped wrongly. What worked is known by the content of all that the job saw, and is taken from there
by every checkout on this computer: a program that another one compiled, or a boot that went well with the same kernel, `./do`, QEMU and firmware.
A job that starts tools of this computer, such as Node, Chrome, QEMU or `sh`, says so, or they aren't there (`/usr`, `/etc`, `/opt`). Its result counts only for the same installed packages
(`/var/lib/dpkg/status`) and the same files in `/usr/local`, and every result only for the same Linux. So these jobs run once more after `apt` changed something, and all do after an update of the kernel.
Only what works is known, never what failed. Results, and how long each job took, are in the database of this computer. What jobs make is in `~/.cache/frde-jobs/kept`, in files that are called after their
content, until nobody used them for five days. Without the database everything runs, and the rest stays as it is.

Some jobs look at the whole checkout instead and always run: what `cargo` does, such as clippy and the list of known holes, the tests inside `xtask` and `frde-lang/tools`, and
what looks at all programs together. So does the e2e case `internet`, and one that is named. If one that is named fails, the next landing doesn't believe an earlier result of it either. With `CHAOS_RUNS`, `SEARCH` or `SEED`, tests are told of them, which makes other jobs of them.

The long random tests take most of the time, so `./do check` does a tenth of their rounds, and says so. The
content of the test program chooses which tenth: a check that is repeated does the same again, and one after another change
probably does others. `./do land` and `./do check --all` do all of them, and so do the rules and `./do test`. What passed with
a tenth is skipped by the next check, but never by a landing. A seed that once found something belongs in every run. A test
asks `rounds` in `crates/sim/src/rounds.frde` which seeds to do. What it wants to have happened by then is `least` of that in a tenth, or is only
asked for if `all_rounds`, where so few can't promise it. If a tenth fails, `TENTH=<n> ./do test sim screen` repeats it, with the number that the check says.
Of `drawing.frde`, which leaves nothing to luck, a check only does the first tests, which find most, and a landing all.

Whether the screen is drawn right after more than two changes, or on a page with something random in it, isn't part of a landing.
`./do search on`, once in the main folder, makes a systemd timer of the user that searches for that every night
from three o'clock, for two hours at most: one process with the lowest priority, in a checkout of its own under `~/.cache/frde-search`, of what
is in `main` by then. No check or landing waits for it. What it finds is in `~/.cache/frde-search/found`, as the fewest changes that
still go wrong, and `systemctl --user status frde-os-search` says that it failed, every night until that file is taken away. Such a row belongs in `ONCE` in `drawing.frde`, with the fix. If a
number follows the name of its page, something random was on it, and what it takes of that goes into the page itself.
`systemctl --user disable --now frde-os-search.timer` ends it. A landing neither turns it on nor waits for it.
It has rows of three until each had its turn. A part that crashes or takes more than half an hour ends there, and what was left of it isn't tried: the
next part comes after it. To begin with the first one again, take `~/.cache/frde-search/next` away.

Each test is a job. Of a test program that changed, `./do check` runs only the tests that enter a function that changed.
The compiler gives each function a number for its finished code and all data that it leads to, and each test
keeps a list of the functions that it entered, also on other threads and in what starts the tests. A test is skipped if it passed
when all of these, and the files next to the tests that aren't code, were the same. Code that only moved is the same. What can't be known that way runs, unless the whole program is the same: a test that never
passed or was stopped, one that has to panic, one that asks for its rounds and only passed with another tenth of
them, and all tests of a program that encrypts or that measures something. A rule in `rules.toml` is taken out again when its entry changed, or a function that its
test enters in the code where rules can be switched off, with the rule or without it. Checkouts that decide in another way whether something passed, as in a branch
that changes that, don't count on each other: `Results` in `xtask/src/passed.frde` says which files decide about that. These lists are in `frde-os-passed` in the
folder that `git rev-parse --git-common-dir` names.

Most files in `crates/sim/tests` are compiled as one program, because they share almost everything: one for those that do
the same every time, and one for those that encrypt. `TOGETHER_WITH_THE_SLOWEST_FIRST` in `xtask/src/lang.frde` lists them. A file that isn't there has a program of
its own, as it needs if it has its own heap or counts steps. In `layers.toml` and `rules.toml`, a test is named after its
file, wherever it's in. A change to one of these files makes a check and a landing compile all that are in the same program. `./do test` still compiles each file by itself.

The same tests also run as WebAssembly in Node, as most people meet the system in a web page: all but those of `xtask` and `frde-lang/tools`, which look at the
checkout and start tools. There, addresses are cut to 32 bits, and reading at the address 0 gives something instead of stopping the
program. `xtask/src/in_node.frde` makes one program of all test files of a layer, or one of a file that has a heap of its
own, and each is one job. So a new test runs in both places without anybody saying so. What WebAssembly doesn't have stands there for each file, in `LACK_IN_WEBASSEMBLY`: files, sockets, threads, other programs, what Rust
made for a computer, or a count of instructions. Only a test that ended because it didn't get what its file may lack is left out, as its error says so. Three that say it in words of their own are named there one by one.
Any other failure counts, also of a test that can go on without it, and so does an entry that no test needs any more. Each check says how many were left out, and for what. `./do test --node sim asking` runs one file that way.

The marks are only for Linux, so such a program runs all its tests if any of its code changed, and none if it's the same. That's why a check and a landing
leave out what last took longer than a second on Linux, and do a tenth of the rounds of the others. `./do check --all`, and so the night, runs all of them with all their rounds.

`./do land` skips the same tests and rules, but doesn't count what only passed with a tenth of its rounds. `./do check --all` runs
every one, and `./do night on`, once in the main folder, makes a systemd timer of the user that does so at five every night with what
is in `main` by then, in a checkout of its own under `~/.cache/frde-night`. If it fails or is stopped, every landing says where its text is until a later run is
fine, except while one runs, and what failed isn't skipped any more. `systemctl --user disable --now frde-os-night.timer` ends it.
If a test fails there that would have been skipped, it says that the marks are wrong and since which commit. Then something decides
how the test ends that isn't in its functions. It doesn't say so of a long test that only passed with a tenth, because then the
other rounds can be why. `frde-lang/src/marks.frde` and `xtask/src/marks.frde` have the details.

With `--all`, everything is compiled again too, and a job that fails out of exactly the same is a mistake, and named. So is a compile
that makes something else than before. Which functions a test enters can differ a little each time, as its threads aren't always as quick.

All checks on a computer share its cores and its memory, and one begins a job whenever there is room for it (`frde-infra/jobs/src/room.frde`). Two fifths of the memory are
left to others. While a landing waits for room, nobody else begins a new job. What two of them want to do at the same time is done once. One that
needs a lot of room gets it after three seconds of smaller ones going first. In one checkout, only one check runs at a time. What a check starts goes behind everything else on the computer.
What compilers and tests in a closed folder say about themselves while they run (`frde-lang/REFERENCE.md`) is passed on to whoever listens, with the number that the process has
outside and the place of the checkout (`frde-infra/jobs/src/passes_on.frde`). Nothing comes back, so it can't decide how a job ends.
A test that measures time gets four cores, on the fast ones if the processor has slow ones too.

What is stuck is stopped after a quarter of an hour (in `world_chaos`, for each life), because on a busy computer everything can take many times longer.
The tests of what code costs don't measure time. They count the processor's instructions, and the bytes that single
ones copy (`frde-lang/libraries/cost.frde`), which are the same however busy it is. So they need a processor with counters, and
`/proc/sys/kernel/perf_event_paranoid` at most 2. Without those they fail, and say so.

### Several repos

`frde-lang`, `frde-db` and `frde-infra` are repos of their own, and inside this folder as git's submodules. A commit here names the exact commit of each.
`./do` first puts each where the commit here wants it, unless somebody worked there since. All checkouts share one clone of it, so a new checkout downloads nothing: the one next to the main folder, or
else one in its `.git`. To remove a checkout, `git worktree remove` needs `--force`, as it has repos inside.

- To change one, edit its files here. `./do commit <message>` commits what changed in each repo, on a branch that is called after this one (`frde-os/<topic>`), and then here.
- `./do review` and `./do land` are about all of them together. What a repo's own `main` doesn't have yet is work of this branch. A landing merges `main` here and in each repo with such work, and
  moves `main` in those first and here last. If two branches changed the same repo, its version here never has to be merged by hand.
- A repo without work of this branch stays at the version that `main` here names, also if its own `main` is newer because somebody landed it from another repo. `./do update` takes the newest on this computer of all, which lands like
  any other change, also with the owner's yes if it changes what only they decide. If that had its yes where it landed, pass it on.
- A commit from before they were repos has their files in itself. After going back to one and forward again, `git -C <repo> checkout .` brings back what a repo inside may miss, and throws away what you didn't commit there. To take work in these folders over from
  a branch of that time: `git diff main...<branch> -- <repo> | git -C <repo> apply -p2 --3way`.

## Layers

`layers.toml` says which layer may use what, and the top of each `lib.frde` or
`main.frde` says what the layer owns. The tools compile a layer from this list.
Those of the compiler are in `frde-lang/layers.toml`, which `repos` at the top of the first one names. They can't use what is in the first, or a library of others.
Here only `run` can use the back half of the compiler (`makes_instructions`), to compile apps, and nothing can use its front (`private`). `./do check` enforces the lists.
It also refuses a folder with a `src/lib` or `src/main`, or with tests, that belongs to no layer, and a package of Cargo that is none. For what each layer owns, `./do review` prints a brief for an agent that didn't write the change.

`./do check` also refuses comments in `.frde`, `.rs`, `.js` and `.mjs` files, except for the contract at the top of a layer, the text
at the top of an extension, examples that are tested, and what starts with `// WHY: `, or with `// SAFETY: ` directly above unsafe code. The programs in
`frde-lang/tests` are left alone, because comments are part of what they test. `xtask/not_yet_cleaned.txt` lists what still has older ones:
those may stay or move, others are refused, an entry has to go once its part is done, and none can be added.

It refuses a function of ours that no program and no test uses, and says where it is. What a trait wants can be unused, and what
`far` or `vault`, which Rust builds, names counts as used, with all that has its name in such a function. The compiler writes
next to each program which functions it uses (`--used`), and `xtask/src/unused.frde` puts these together.
A build only looks at the bodies of the program itself and of what that uses in its libraries. So the kernel, the web page, the compiler and one of the
test programs are built with `--all`, and the check fails if a function, also of `std` or a library from elsewhere, was in none that looked at it.

The database for the programs of a computer (`frde-db`) is one of the jobs too, so a landing fails if it doesn't compile, and `./do database` installs what that made instead of making it again. That is found by its content, so it may come from another checkout with exactly the same files.

`./do quick` looks at the layers, the comments, and whether all code that `rules.toml` names is there exactly once. It builds nothing but the tool itself. `./do review`, `./do land` and `./do check` begin with it. `git config core.hooksPath xtask/hooks`, once in any checkout, also runs it at each commit in
all of them. It looks at the files as they are, not only at what is being committed, and `git commit --no-verify` leaves it out.

`./do land` merges `main` into the branch, asks for a review that passed, runs
all jobs of `./do check` and `./do e2e` in one go, moves `main`, and publishes it. The next one can start as
soon as `main` has moved.

A computer can have a queue for this: a program `~/.local/bin/frde-land` whose `status` ends well. Then `./do land` still merges `main` and looks for the
review at once, and hands the commit over with `frde-land add`, and `./do check` does so with `frde-land check`. `--all` and runs with `CHAOS_RUNS`, `SEARCH` or `SEED` never wait in it.
The queue runs the same commands in a folder of its own, and says so with two variables. In `FRDE_REVIEWS` is the folder with the reviews of whoever asked.
`FRDE_STEPS` names a file to which `xtask` adds a line of JSON when a job begins and ends: `{"step", "state", "at", "said"}`, where the state is `runs`, `ok`, `failed`, or `known` if it was done before.
A line `{"adds": [[step, [what it waits for], whether it was known], ...]}` comes once it is known which jobs there are, more than once as each built program has tests of its own.
A step that was added as not known, but has no line of its own at the end, never ran: one that it waits for failed, or the queue stopped it all before.
`FRDE_OS_LOOKED_AT_IT` tells the queue that `./do` handed something over, which it only does after `./do quick` was fine. `--and-go` is passed on to it: then nobody waits for the end.
A queue can stop a landing at the first step that fails, because others wait. `./do` itself goes on with all that runs at once, and says all that is wrong.
With `FRDE_STEPS`, `./do land` leaves publishing to the queue, which can do it once for several landings. Landings of both kinds wait for each other, as only one can move `main`.
If `~/.config/frde-land/server` is there, the queue is on another computer, and `~/.local/bin/frde-land` is the script from `frde-infra/queue/elsewhere`. Then `main` never moves here by a landing of this computer,
also if the other one is away, and `./do publish` refuses. `./do land` and `./do update` first bring `main` here to what it is there (`frde-land newest`).

If `main` moves during the checks, as by a push, a landing merges it, stays first and checks once more, which skips all that would do the same as before.
An `.md` needs no other round and lands along, and doesn't stop what is being published. One that is built into code with `include_str!` counts as code.
That goes for this file too, as a test compares it with what the system does.

Any edit needs a new review. A change on `main` to the same files doesn't, if git merges the
two by itself and that is exactly what lands: the checks run on the result. What a reviewer found
counts until another one passes that work or what was built on it. Three things are taken on trust:
that someone else wrote the review, that `--owner-said-yes` is true, and that an entry in
`rules.toml` takes out the rule that it names, which `./do review` asks the reviewer to check. The flag is
needed to change a `layers.toml`, `deny.toml`, `clippy.toml`, cargo's own `.cargo/config.toml`, a contract, `AGENTS.md`, or the code of `jobs`, `graph`, `sources`, `tries`, `marks`, `check`,
`comments`, `lang` and `frde-lang/tools` and `crates/kernel/proven.txt`, any `do`, `passed`, `rules`, `review` and `land`, and to remove a rule from `rules.toml`. The reviewer looks for tests, e2e cases and entries in `rules.toml` that got weaker,
and for changes to the code that runs those. Nothing stops anyone from moving
`main` with plain git.

## frde-lang

`frde-lang/` has a language of our own in the family of Rust, and its compiler. The system is written in it: all of
`crates/` except for `vault` (the cryptography) and `far` (the other end of the simulated internet), which are Rust, and `xtask`, the tool behind `./do`.
The compiler makes itself, from a released one that `./do` downloads.

- A layer only sees the others that `layers.toml` lists for it, and is compiled from nothing else. A name there that it doesn't use is refused.
- `repos` in `layers.toml` names other repos that have layers too, each with a `layers.toml` of its own. One is looked for inside this
  folder first, and then next to it. What is in such a repo can only use what that repo names itself.
- `crates/kernel/proven.txt` names the functions of the kernel that have to be proven to never fail, such as its heap and what reads the head of a disk. `./do sure` shows every other place
  in the system that still can, 3299 so far, and why.
- The libraries that it compiles have the versions of the project's `Cargo.lock`, and so does the cryptography, which rustc
  makes into one piece that goes into the kernel. What a test encrypts goes through that same piece.
- `frde-lang/do` has what has to come before our own language, and the `./do` of each repo only starts it. It makes `frde-lang/tools`, which makes and tries the compiler and the layers,
  and that makes the layer which `tool` in `layers.toml` names, `xtask` here, which does everything else. Both always come from the released compiler and the `std` of that release,
  because they say whether the compiler here works. So they and the layers that `xtask` uses can only use what the release understands.
- A new checkout takes `xtask` and the cryptography from `~/.cache/frde-lang/shared`, if another one on this computer made them from exactly the same files, and else makes them and
  leaves them there. What nobody took for two weeks is removed. The queue, `./do night`, and `./do build`, `site`, `publish` and `database` always make their own `xtask` and cryptography. A landing without a queue
  uses what its checkout has. `FRDE_MAKES_ITS_OWN=yes ./do quick` makes them again in a checkout that took them.
- `./do check` compiles the layers' tests and the rules in `rules.toml` with frde-lang, runs the compiler's own tests, looks whether
  the compiler makes itself again to the last byte, runs what goes into the web page once in Node and in Chrome, and tries the pages that frde-lang makes. That takes `node` and `google-chrome`. rustc
  has no part in that: it only makes the cryptography and `far`.
- `./do run` and what is made or tried by hand take functions that didn't change from the last time, out of
  `~/.cache/frde-lang/kept`. Checks, e2e, landing and `./do build` make everything. `./do language again` checks that both give the same.
- The kernel can use the vector registers of 128 bits: interrupts save and restore them. The e2e case `registers` boots a
  kernel in which every interrupt spoils all of them.
- What runs the apps is a program of its own. It's built first, and it's a part of the kernel. Pages load it later.
- A program doesn't say in which folder it was built, so the same source gives the same file everywhere.
- [Its README](https://github.com/FredericDesgreniers/frde-lang) shows it in short, and [its reference](https://github.com/FredericDesgreniers/frde-lang/blob/main/REFERENCE.md) has the language, how it's tested and how fast it is.

## Security

- **Attacks.** Each contract says what the layer distrusts, and `attacks` in
  `layers.toml` names the tests that send it exactly that. `./do check` fails when
  one is missing, renamed or ignored.
- **Dependencies.** `./do check` compares them with the RustSec list of known holes
  and refuses any that isn't from crates.io. It needs the internet for that, and
  can start failing on its own when a hole becomes known.
- **Encryption.** HTTPS uses X25519MLKEM768 wherever the site can, so that what is
  recorded today stays closed to a quantum computer. Other sites get a classic exchange.
  Certificates still use classic signatures, as everywhere on the web.
- **Memory.** Of the system, only the kernel and what connects the web page to the browser have unsafe code. Only code can execute, and code
  can't be written.
- **Apps.** What runs an app, with its compiler, has unsafe code too, but it's not trusted: it runs in the outer ring of the processor, with page
  tables of its own, where only its own memory can be reached. It has nine calls: what to do next, read a file, list them, take what was found, the time, whether to
  go on, how much memory is left, that it has too little, and that it got nothing more, and those that its library needs: for memory, for where its thread is, and for a line in the kernel's log before it gives up. Anything else ends it, and the app shows an error. One that ends because it got no more memory did nothing wrong: it goes on in the background when there is some, or says that it needs more than is free. It can take
  whatever memory is free, and what the kernel remembers for it counts too. The system keeps 192 MB for itself, or half on a small computer. On a web page, it's a program of WebAssembly with memory of its own, of which the browser
  never gives it more than 2 GB. The
  e2e case `spaces` starts programs that try to get out, `crates/web/tests/walls.mjs` does so in the page, and `crates/app/tests/hostile.frde` answers as one
  that someone took over. An answer can have at most 64 MiB, and is refused before it's read if that would take more than 128 MiB of memory.
- **Programs for Linux and Windows.** They run in the outer ring too, with page tables of their own, and aren't trusted either. What they ask goes to `linux`, which has no
  unsafe code. They reach copies of the files that they were given, and nothing else: no network, no device, no app and no secret. Only files and text come out, and those are
  checked like what an agent writes. The e2e case `programs` has one that tries to get out, and `crates/linux/tests/calls.frde` asks for random things.

What it doesn't do yet:

- The disk isn't encrypted, except in a web page, where `/lock` puts its key behind a passkey. Who has another one can read everything, also history.
- An agent that reads a hostile page or file can be talked into something, and it
  may do anything, also send your files away. Its instructions tell it not to
  listen, which helps but guarantees nothing.
- A token that you or an agent put in a web request is kept in the log, like the
  rest of the request.
- `http://` addresses work, and `./do run --web` uses one. Neither is private.
- Only the system itself reaches the services that the computer around it gives it, at 10.0.2.100, which hold the sign-ins. Nothing that an agent, an app or a page
  leads to gets there, under any name. What else that computer and its network offer, such as a server at 10.0.2.2, an agent can reach like any site.
- Nothing checks that the system itself wasn't changed before it starts.
- A web page can neither stop a program that it waits for, nor learn how much memory the browser takes for its instructions. The compiler puts a look at the time in every loop
  and call, but an app that got around it could make its own tab wait forever, or end it. It can't reach anything else, and what was saved stays. The real machine stops such an app after 5 seconds.
- On processors from before about 2019, a program can find out what is in memory that it can't read, by how long things take. The system's memory is in
  the tables of an app's space, out of its reach, so it would be of use there. But an app first has to get around the compiler to run such instructions.

## JSON

Everything on the disk, and everything that agents, apps and services say, is JSON. `frde-lang/libraries/json`
reads and writes it, and the compiler writes that code for a type:

```rust
#[derive(FromJson, ToJson)]
#[json(tag = "event", rename_all = "snake_case")]
enum Event { AppSet { name: String, #[json(default)] values: Map } }
```

- It works for structs, with names or without, and enums, also generic ones. `#[json(...)]` can be `rename`,
  `rename_all`, `alias`, `default`, `skip`, `skip_serializing`, `skip_serializing_if`, `deserialize_with`, `flatten`,
  `tag`, `content`, `untagged`, `other` and `deny_unknown_fields`, which mean what they do in serde. In `serialize_with`,
  the function gives what is written instead. `first` is a function that gets the value before it's read. A word that
  means nothing where it is, is an error when it's compiled.
- What it writes is the same to the byte as what `serde_json` wrote before, also numbers and the order
  of keys, because old disks and fingerprints of apps depend on it. `frde-lang/libraries/json/tests/form.frde` holds that.
- It refuses text that is nested over 127 deep, numbers that don't fit, half characters, and anything after the end.
- Other than with serde, a struct whose fields have names is always an object, and never a list.
- A key that is there twice is an error in a type. In a `Value` the last one counts.
- A `Value` can take many times the memory of its text. `read_str` gives a text in pieces, to count them
  before the rest is read. `JSON.parse` in an app uses that.

## Network stack

It is ours except for encryption, which comes from rustls and RustCrypto. The
simulator tests it against a different TCP (smoltcp) and different TLS
implementations (ring and AWS-LC).

It asks sites to pack their answers with gzip, unless a request has a `Range` or `Accept-Encoding` of its own, and
unpacks them as they arrive. If a packed answer stops early, what came is kept, and marked as not all of it.

After an answer the connection stays open for a minute, at most 6 of them, and the next GET or HEAD to the same site
uses it. If it turns out to be dead, which takes 2 seconds if nobody says so, it asks again on a new one. Every other request
has a connection of its own, because nobody could tell whether it had arrived on one that was just being closed.

## The screen

The page fills the screen, and the agent is a layer on top of it.

- You talk to it in the pill at the bottom. The f in it opens into an
  amber ring and the room lights up while it works. Your request stays above the pill until it
  answers. The button at the end of the pill stops it. What it says shows there for a moment,
  or as long as you point at it, and problems stay until you press Esc or their ×.
  Its × puts it away, also an answer that is still coming. On a touch screen a swipe down does that, and only problems have a ×. What
  the agent said is still in the conversation. A step of the tour is gone until the next one,
  and for a question it means "Not now".
- The way back is at the top left: to Home, or to Files from a file. Esc puts away
  what lies on top, or leaves an input so that nothing typed in it is lost. If there is nothing like that, it goes Home,
  also from a game or a file. What is typed in the pill stays. A page remembers how far it was scrolled.
- Several screens can be beside each other. The button beside the clock, or `/split`, puts an empty pane
  beside what is open, or below it where that fits better. It shows Home, to choose from. `/split Notes` does it at once. See [Layouts](#layouts).
- Scrolling follows a finger or a touchpad at once, and goes on when a finger lets go. The wheel of a mouse and
  the keys glide. One movement stays with the box or the page it began on, until the hand rests for 0.3 seconds
  or is somewhere else. When something comes or goes further up in an app, the words you're reading stay where they are.
- A page comes in from a little below while the one before it fades, and going back comes from
  above. What the agent just made or changed glows. If you asked your system for less motion,
  everything in a browser only fades. Your browser's Back does the same as the way back.
- In a browser, a screen reader hears what the picture shows, and can press all of it. What the
  agent says is read out (`shell/src/words.frde`). A `label` that isn't drawn is heard too, and so is
  the rest of a text that is cut.
- On a touch screen, everything you can press is at least 44 pixels for a finger, however
  small it's drawn. A page that is at its end gives a little and comes back.
- What you press lights up at once, and it counts when you let go on the same thing. Let go
  elsewhere to change your mind. In an app it also doesn't count if a word or an icon on the
  page changed or moved in the meantime, since the button may be for something else by then. A number may be
  a clock, and drawings and colours move all the time in some apps, so those don't count.
  A `label`, what is cut from a text, and what there is no room for at all count like what is drawn. A finger on a page that still moves only stops it.
- Space and Enter press what has the focus. The only button of its name, such as "Next", keeps it
  whatever the page around it says, also if only that one says something else then. One of several with the same name keeps it only while all else that
  is written on the page stays the same and exactly where it was, as for a press. Otherwise nothing has it, and Tab goes on from
  there. If buttons are the items themselves and only one of them says something else, that's taken for
  a switch. Enter for a
  button that is gone, also with its page, does nothing, even if there is something in the prompt. Other letters go to the agent, unless you are in an input.
- Tab goes along everything you can press: first the page, then the way back, then the agent's layer.
  Enter in an input goes to the next one, and from the last one it presses the main button.
  If what had the focus is gone, Tab goes on from there.
- Home and End go to the start and the end of a page, unless there is a text for them to move in.
- Click the pill to type in it. The button at its end, a click on what the agent just said,
  or Ctrl+K (also Cmd+K in a web page) opens the whole conversation, with every screen at its top. The button,
  Ctrl+K, Esc or a click beside it closes it, and so does asking for something. A swipe down does
  too: on the names at its top, on the prompt, beside it, or on its words once they are at their start.
- The prompt and every input work like text elsewhere: Shift selects, Ctrl goes by
  word, and Ctrl+A, C, X and V do what you expect. Click to place the caret, drag to
  select, double-click for a word. The caret blinks, and stays in sight while you type.
  There is no undo. In a web page on a Mac, the keys
  are the Mac's, such as Cmd+Delete. On our own kernel, what you copy stays in the machine.
- An app that uses keys has the arrows, until you type something in the prompt.
- Type the name of a screen to go there, without asking the model.
- Cards that an agent changed glow for a moment, in apps too. That comes from who
  caused the event in the log.
- Below each request is what it changed. Undo, there or beside what the agent
  just said, brings its files and views back, except what someone else has changed
  since, and an app that someone used since, or that got an answer they were waiting for.
  What an app did because the agent used it counts too. If nothing is left of it, it isn't
  offered, and neither is what turned out to be damaged. If more arrives later,
  such as a file, that can be undone too.
  Timers and sent messages stay. Up to 500 names are known of one request, and
  1000 of the last ones together.
- A new machine shows its person around, and that has the whole screen (`shell/src/welcome.frde`). In place of Home
  is a question with the pill right below it and three ideas, and then what is being made. Only what waits for an answer from the
  person brings Home back before that. News of updates can wait until the tour goes on. After that, a headline
  above the page says what to try next, and the agent suggests a request for it. Each step goes on once
  that has happened, in whatever way (`harness/src/tour.frde`): ask for something, use it by hand, let the agent go
  on from there, and find it at Home. How far it is, is in the log. "Skip" at the top right ends it, and
  so does going on with something else at the end. Typing `tour` starts it again.
- On a low screen, and with pages side by side, the tour leaves the page its room and says nothing.
- A new machine starts with the light theme. The sun at the top left switches to the dark one and
  turns into a moon, and back, while the whole screen fades from one to the other. A machine from when dark was the first theme keeps what it had.
- What Home and the tour suggest goes to the prompt first, and Enter sends it.
- While an app has the keys, the pill shrinks to its f. Ctrl+K brings it back, and Esc goes Home.
- A view with a picture in it sits in the middle.
- Only the agent is made of glass. It limits how bright or dark it gets, so that
  text on it stays readable over any picture, and the tests check that.

On our own kernel, everything is drawn by the processor. In a browser with WebGL 2, the graphics processor does it:
the machine sends it a list of what to colour in (`crates/ui/src/gpu.frde`), and `worker.js` carries that out. Colours may
differ a little, at most 6 of 255 in the tests. For the ground of a map, the machine only sends the outlines, and the graphics processor adds up what they
cover (`order::COVER`). When a map moves, only the strip that comes into sight is drawn.
A browser that has no WebGL 2, or only a slow one, gets pixels as our kernel does. When the graphics processor loses what
it had, all of it is drawn again, and if it isn't back in 5 seconds, the page starts the machine again without it.

While only the agent moves, only its part of the screen is drawn again. A display with more pixels gets a sharper picture: up to three
times in a browser, where a computer that can't keep up gets fewer while things move, and twice on our own
kernel from 1600 lines on, if the firmware starts the screen that way. Everything is laid out in the same pixels, so sizes don't change.

`./do gallery --system` takes pictures of the system's own pages and of the agent's layer, for free.

### Layouts

What is beside what is a small language of its own, in `crates/layout`. A layout is the name of a view, or a row
or a column of layouts. An empty pane is `"Home"`, which older layouts call `null`:

```json
{"do": "layout.set", "layout": {"row": ["Maps", {"column": ["Threads", "Home"]}], "sizes": [2, 1]}, "focus": "Maps"}
```

- **The system knows what each screen is like**: its width, height, whether it's made for fingers, and whether it's in sight. A hidden tab isn't.
  The page says so. For a new screen that is at once the event `screen_changed`, and later once nothing changed for half a second, so that pulling a window is one event. Agents see it in `screens`, and scripts in `system().screens`. Apps don't hear of it, because
  an app is drawn once for all screens: what depends on the screen is for the layout. The machine's own display counts as in sight, unless it started without one.
- People, agents and apps use the same command, and it always replaces the whole layout. Each screen has its own. It's in
  the log, so it survives a restart, and `rewind` brings it back.
- `sizes` are shares and not pixels, kept in thousandths. Without them, all are as large. A view can be there only once,
  because an app has only one set of variables.
- Home, Files, Help and About come with the system. They have names like any other view, for `view.open`, `view.close`
  and `layout.set`, so an agent sees when one is open and can put it anywhere. Nobody can save a view with one of these
  names, or delete them. A view that had one before is called "Files 2" since. There was a History page, and what still showed it on an old disk shows Home.
- In a browser, "OS Database" on Home opens the page of the database in a new tab, or in the same one if the browser refuses that.
- About (`shell/src/about.frde`) says what the system is and who made it. In a browser its links open the same way, and on a
  screen of the machine itself they show their address. An old disk may still have `fred.md`, a file that the website brought before.
- One pane has the focus, with a line around it. The way back at the top left, the prompt and "this" are about that one. A press
  goes to where it is and takes the focus there. A wheel scrolls what is under it and leaves the focus. F6 goes to the next one, and Tab gets to all of them.
- `view.open` takes the place of what has the focus, or goes there if it's on the screen already. What an app opens
  takes the place of that app, so an app in another pane never replaces what someone is using.
- `view.close`, Esc and the way back show Home in the pane. Once more closes it. So does deleting its view.
- Drag what is between two panes to change their sizes, also with a finger, or use the arrows once Tab is there.
  The system hears of it once the hand lets go. Nothing gets smaller than 320 by 220 pixels.
- If the screen has no room for all of them, it shows the one with the focus, and "1 of 3" at the top leads to
  the next. The layout stays the same, so a larger screen still has all of it.
- All apps in a layout run, also those that a small screen has no room for. At most 64 panes, 8 rows and columns deep.

## What an agent can do

Everything, without asking: files, timers, views, messages, web requests with
any method, prompting itself, and restarting. Every event records who caused it,
and which event led to it: a press leads to the commands that an app then gives, and
to the answers that these get later. What the agent does has the number of its request instead.

The exception is what only the person can approve, with a passkey: Face ID, Touch ID or a security key. An agent can
press every button, but it can't sign. So far that is only which passkeys can approve.
[Permissions](permissions.md) says what comes next, and [the lock](lock.md) what else a passkey could open.

- What waits is on Home, with "Answer" and "Refuse". "Approvals" there lists the passkeys and adds this device. It opens a sheet
  that belongs to the page around the screen, since an app could draw one that looks the same. What it shows is read from the text that is signed.
- Browsers only have passkeys on a page with `https://`, or on the computer itself, and a passkey only works at the address it was made at. The machine's
  own screen, `/screen` and the windows of home-made Mac apps have none. The first two can still refuse, and the last leads to the browser.
  A Mac app that keeps a passkey itself, behind Touch ID, says so to the page with `ownPasskeys` and answers for `navigator.credentials`. Its passkey is
  added and checked like any other. It's a bit weaker, since another program of the same person could copy it and ask for their finger. So the sheet
  doesn't offer it as the first one. That is only advice to the person: the machine can't tell such a passkey from another.

- The first passkey counts at once. `passkey.add` only takes it from the person at a screen: not from the agent, an app or any script.
- Another one, or removing one with `passkey.remove`, is a question that waits until a passkey that is there approves it. The last one can't be removed.
- `permission.give` hands in an approval. Anyone may, since only the signature counts. `permission.end` refuses, or takes a question back.
- An approval works once, for exactly the words that the person saw, and only on the site of the page where the passkey was made.
- At most 5 questions wait for each asker and 20 in all, for a week each. There can be 20 passkeys.
- Going back in history changes none of this.
- Whoever controls the computer that runs the machine can go around it, and so can whoever can write to [your threads](#your-threads-in-t3-code).

## What screens are made of

Seven primitives, in `crates/ui/src/prim.frde` and `picture.frde`. There is no HTML or CSS, but the layout
will be familiar.

| | |
|---|---|
| `box` | The only container. `flow` is `column`, `row`, `wrap`, `grid` or `layers`. It has a `gap`, `pad`, `fill`, `border`, `radius` and `ratio`, and with an `action` it can be pressed. |
| `text` | One of 11 sizes, bold, mono, struck through, cut after some `lines`, or in `spans` that look different. |
| `icon` | One of 185, by name. They come from [Lucide](https://lucide.dev). One in a see-through colour is made easier to see, unless it is larger than 64 and only decorates. |
| `input` | A line to type in. |
| `canvas` | Rectangles, circles, lines, paths, curves, arcs and text, for drawings and charts. |
| `map` | The world, with streets and names, and with markers, lines and circles on it. See [Maps](#maps). |
| `picture` | A photo, a screenshot or a drawing from elsewhere. See [Pictures](#pictures). |

- Anything can have a `width` and `height` (pixels, `"50%"`, `"fill"`, `"2fr"`, `"fit"`), a `min` and
  `max` width, a `col` and `row` in a grid, and an `x` and `y` in layers.
- The other components, such as `card`, `list`, `chart` and `button`, are short forms.
  `preset.frde` writes each one in the primitives.
- A component of an app's own is a function that returns a box.
- **Nothing sticks out at the side.** Widths come from outside and heights from inside, so
  a row that doesn't fit breaks, on any screen. A button is as wide as its words, or can shrink to its `min`. Where that makes no sense, as in a week, a box has a
  `scroll`: the least width it keeps inside. It then moves with a wheel, a finger, a drag or Tab.
  With a fixed `height` it scrolls down too. One can't be inside another.
- **`height="fill"` on a page is what is left of the screen**, above the pill, worked out on each screen by itself. If all else on the page
  takes more than there is, a map keeps 240 pixels, a box with a `scroll` 160 and anything else what is in it, and the page scrolls. Columns and cards pass it on by themselves,
  while a row or a grid needs it too.
- **What has a shape can get as large as fits, in both directions**: a `canvas` with `"size": "fill"`, a box with a `ratio` and `height="fill"`, and a grid
  with `height="fill"`, equal columns and the same `ratio` on every cell. It's in the middle of what is left, and not lower than 160 pixels: then the page scrolls.
- **A `text` with `"size": "fill"` is as large as its box allows**, in the largest of the 11 sizes in which all of it fits. It never makes its box larger.
- **A word that has no room is cut**, and ends in an ellipsis.
- **Charts keep their height.** A canvas that is `wide` only grows across, and leaves out labels that would touch.
- An `input` can have several `lines`. Enter then starts a new one. With `send`, Enter presses the
  first button after it instead, Shift+Enter starts a line, and it grows from one line (or its `height`) up to `lines`.
  With `focus`, it's ready to type in when it comes because someone pressed something, and never by itself.
- **`markdown`** shows a text as agents write them: headings, lists, tables, quotes, links and code, with
  colours for code whose language is named, and line numbers for ```` ```diff ````. What isn't finished yet
  shows as far as it goes.
- **A page that grows at its end**, such as a conversation, has `follow` on the box around everything, with
  a name for what it shows. It begins at the end and stays there, unless someone scrolled up. After a look at
  another page of the app, it's where it was. It opens at the first of the words in the `mark` of a `markdown`.
- **The last child of that box can be its `foot`**, with `"foot": true`. It stays in sight at the bottom while
  the page scrolls behind it, unless it's higher than two thirds of what shows. Its main button goes to the end, and so does a round button
  above it that comes when someone reads further up. What the agent says shows above it too, so nothing moves.
- **The first child of that box can be its `side`**, with `"side": true`, such as a list of what there is to go to.
  It stays in sight at the left, scrolls by itself, and is 280 pixels wide unless it has a `width` from 200 to 400. The page then takes the
  whole screen. Narrower than 900 pixels, the side isn't there, so nothing may only be in it.
- **An `icon` with `"spin": true` turns** once every 1.2 seconds, for something that goes on right now. For someone who asked their computer for less movement, it stands still.
- **A press counts only if nothing around it changed meanwhile**, but for numbers, because an app's button
  may be for something else by then. With a `key` next to its `action`, an app says that it always does the same,
  and then a press counts whatever else moves, and also when what it says has changed, such as how long ago
  something was. It never counts for another one that is called the same.
- A page is 1080 pixels wide at most, or up to 2000 if one box around everything has that `max`.
- **Text can be read on any fill.** A colour that contrasts too little with what is behind it
  is made lighter or darker, up to the 4.5 that WCAG asks. This leaves out text on a canvas.
- A property, colour or icon that doesn't exist is an error that says which ones do, so that
  a model can correct itself.
- A view has at most 10,000 components, 14 deep, and 512 KB of text. Its paths and arcs have at most 20,000 points
  together, where a full arc counts for 181 and each point of a smooth path for 8.

What is missing: photos, dragging one thing onto another, and anything that moves by itself,
other than an icon that turns with `spin`, or by drawing it again.

`./do gallery [model]` lets a real model design 20 screens from the primitives alone, and puts
pictures of them in `run/gallery`: dark, light and on a phone. It costs a few cents with the
default model. `--only=week,shop` makes some of them, and `--again` takes new pictures of the same ones for free.

## Pictures

`{"type": "picture", "src": "https://…", "label": "A cat"}` shows a PNG, a JPEG or a GIF, of which only the first
picture. It keeps its shape, and is as large as it is or as fits in its `width` and `height`.

- **What is in a picture is not in the log**, only its address. It's fetched once it's in sight or at most a screen away, at most 3 at
  a time, and kept in memory, at most 48 MB. One that doesn't come is tried 4 times, and shows its `label`.
- `picture` (`crates/picture`) reads files, `ui` draws them, and `effects` gets them from the computer that runs the machine
  (`xtask/src/pictures.frde`), which asks the site. So the site sees the address of that computer. It follows at most 8 redirects, asks only
  over HTTPS, and never asks anything that isn't on the internet, such as a device next to it. Only what is a picture is passed on.
- An address that starts with `t3://` is one of [your threads](#your-threads-in-t3-code).
- A file can have 8 MB and 50 million pixels, or 12.5 million if it can only be read as a whole: a GIF, a PNG that comes in passes, or
  a JPEG that does. It's read into the size that it's shown at, at most 6 million pixels. Colour profiles are left out, and photos are turned the way that the camera was held.
- WebP, AVIF and SVG aren't shown. Nor is any picture on the website, where only the label shows.

## Maps

`{"type": "map"}` shows everything that is on it, or a `center` and a `zoom`. A hand moves it with a
drag, a finger, two fingers, a wheel, the buttons on it, the arrow keys, + and -, or two clicks.

- **Where a map is, is in the log.** While a hand moves one, only the screen knows. Once it lies still for 0.3
  seconds, the shell sends `map.move`, the same command that an agent uses. It then holds on every screen and
  after a restart, until the view itself says something else about where the map is. `open_view_maps`, or `maps` in
  `open_app`, tells the agent where the maps on the screen are and how far the markers are from there: the closest 20, and how many more there are, which `view.read` lists. The past has a map where it was, and an app hears the event `{type: "map"}`.
- **The streets are not in the log.** They come as vector tiles from [OpenFreeMap](https://openfreemap.org),
  which needs no key, and are only kept in memory, at most 48 MB. Without them a map only shows less: a small map of
  the world is built in, a tile that isn't there yet is drawn from the one around it, and the map says so when it
  can't get any. OpenFreeMap sees which parts of the world someone looks at, from the address of the machine.
- `map` (`crates/map`) reads tiles and knows where things are, `ui` draws them, and `effects` gets them, at
  most 4 at a time, without following a redirect. In a browser each tab gets its own. A tile is refused if it's
  damaged or has more than 600 000 points, and values longer than 256 bytes are left out. Drawing a tile stops after
  8 million steps for each 512 pixels, about ten times what the densest city takes, and all maps on a page together after 64 million.
- Closer than zoom 14, the same tiles are drawn larger, up to zoom 20.
- Names are in the Latin alphabet where the map has them so, and others are left out, because the font lacks their letters.
- A map has at most 300 markers, and a view 4 maps. It's at most 4000 units wide and high, and of its picture only as
  much is kept as fits on the screen, for all maps together at most twice that. Maps that
  don't fit in there, such as many on top of each other, are plain. If the shapes on a map are too much
  work to draw, they lose their fine corners, and then some are left out.
- `assets/map/world.pbf` is the map that is built in. It's made from
  [Natural Earth](https://www.naturalearthdata.com) 5.1.2 at 1:110 million, which is in the public domain:
  the sea, the borders, and the names of countries and large cities.

The extension `Maps` finds places with [Photon](https://photon.komoot.io) and routes with
[OSRM at FOSSGIS](https://routing.openstreetmap.de/about.html), for people and for the agent. Both are free, and ask
for little use: it only asks after a press of a button or a request.

What is missing: turning or tilting a map, live traffic, directions for each corner, and where you are.

## Apps

A view is either a fixed tree of components or code that returns one. The code
is a subset of JavaScript, which the machine compiles by itself, also in a browser:

```js
let state = {count: 0};                  // also survives new versions of the code
let every = 1000;                        // milliseconds between ticks
function tick() { state.count++ }
function key(k) { if (k === " ") state.count = 0 }
function event(e) { if (e.type === "timer") os({do: "theme.set", name: "light"}) }
function view() {
  return (
    <column>
      <text>{state.count} seconds</text>
      <button action={() => { state.count = 0 }}>Reset</button>
    </column>
  );
}
```

Tags are JSX, and stand for plain data: `<text bold>Hi</text>` is
`{type: "text", bold: true, text: "Hi"}`, which works too. A `text`, `heading` or `button` can also hold others, such as
an icon, in `children`. A button shows those instead of its `label`, which is then only its name. In an app from before
there were tags, these did nothing there, so it can look different now. A name with a capital is a function of the app,
which gets what it's given, and what is between its tags as `children`. There are no hooks: what changes is in the app's
variables. Code that is only tags is a screen without behaviour.

An app is a reduction of the log and holds nothing itself. For each key, press,
tick or system event, the harness loads the app's variables, runs the code once,
and writes one event with the input and what it changed. Of a request that was made
from a file, the answer is left out, because it may repeat the file. Commands the app gives
are in the same batch, so a power cut leaves all of it or nothing. The screen
runs `view()`, which can't change anything.

Because of that an agent can read every variable of every app (`view.read`), use
it like you do (`app.press`, `app.key`), and change any part of it (`app.set`).

- `os(command)` does anything an agent can do, including asking the agent, so a game can have
  the model make its move right after yours.
  `read(path)` and `files()` read files. A `canvas` component draws shapes and
  takes clicks, and a `map` takes them as a latitude and a longitude.
- New code is tried on a copy first. If it fails, the agent gets the error and
  the line, and the old version stays. If there isn't enough free memory for all of that, it's saved and the agent is told.
- What an app does for longer than about 40 ms goes on in the background. The app says that it's still working on it, with a button that
  stops it, and everything else goes on. There is no limit on how long that takes. What waits for the app comes after it, in
  order. Any number of apps can do that at once, as long as their memory fits. When it runs out, the one that began last makes way: it says which apps it waits for, and begins again when they are done, both of which the log has. In a web page none makes way, because the browser gives each its memory, and one that gets no more shows an error. After a restart it begins again, because nothing of it was saved,
  but not once the system went down 3 times during it, for whatever reason, also when the web page is closed. Then the app shows that, and waits for someone to start it.
  An agent that asked for it goes on without it after 60 seconds, also if it has yet to begin, hears what it waits for, and has `app.stop` for that. Only what can't go on
  later has to be done in about 400 ms: `view()`, a script, and the trial of new code.
- An app that can't be drawn doesn't keep the system from starting. The log has when the first picture since the start began and when it was done, as the event
  `first_picture`, if anything is open. Once the system went down twice in a row in between, an app that was open is stopped, with buttons to fix it or try again.
  A page without code, or one of the system, is closed instead, and the conversation says so. If something else on the screen was the reason, that doesn't help.
- An app can use whatever memory is free: on a computer with 512 MB that is around 170 MB, and with more, nearly all of the rest. In a web page, which can't know
  what is free, it's 256 MB, and what needs more goes on in the background, where it can have 2 GB if the browser has that much. A script finds how much it is in `system().memory_for_apps`. One that needs more than there is shows an error
  and the machine keeps running. JSON is counted while it's read, and so is the app's own code, which is counted as about 70 times its length.
- What an app keeps in its variables is read and written each time that it does something, so that can be 32 MB as text. Files can be larger.
- A file counts for its content, its name and 128 bytes, and a view or app for its content and 1240, with 200 for each map on it that was moved. There can be as many as fit.
- Data of very many tiny values counts for more than its length as text, because it takes much more memory.
- Only apps on a screen tick, unless their `every` is a minute or more: those
  always do. All of them hear `event(e)`, open or not.
- By itself, an app may give 30 commands at once, and one more every 5 seconds.
- Ticks are written together every quarter of a second, so a power cut can take
  back that much of an app's own motion. What you or an agent do is written at once.
- What's typed into a field becomes an event when a button is pressed, not letter by letter.
- Larger apps are made of files, such as `apps/snake/main.js`, which import from each
  other. `view.save` with a `file` puts them together into one piece of code, so
  the files are a draft: the app stays as it was until it's saved again, and needs
  none of them to run. An error names the file and its own line. There can be any number of
  them, but they can't import each other over 64 deep.
- All that an app gives for one input can take 16 MB of memory together, and so can what it answers. As text, both together can be 31 MB, and what a script gives 63 MB.
  Names and descriptions of its actions can have 64 KiB, because an agent sees them in every step.
- An app's variables and files can take all the storage there is. Functions made while it runs
  can't be kept, and are refused with an explanation.
- Classes, regular expressions and `async` are missing.
  `crates/harness/src/instructions.md` describes the rest.

### Apps that work for others

An app can be of use without being on screen, or without having a screen at all.
This is how the system gets new abilities, and an agent can write and change them:

```js
let every = 3600000;
let state = {rate: null};
function tick() { os({do: "web.request", url: "https://rates.test/eur", tag: "rate"}) }
tick();
function event(e) {
  if (e.type !== "web") return;
  if (e.status === 200) state.rate = Number(e.body);
  return {rate: state.rate, error: e.error};
}
const actions = {
  convert: {about: "euros in dollars. with: {euros}", run(w) { return w.euros * state.rate }},
  refresh: {about: "get today's rate", run() { tick() }}
};
```

- **`actions`** are what an agent (`app.run`) or another app can ask of it. The
  agent sees the names and `about` of them with every request, unless very many apps have some. What `run`
  returns is the answer. An app that asks another gets none back, and reads what
  the other keeps in a file instead. A mistake in it is an error for who asked, and the app goes on.
- **A web request with a `tag`** is answered to the app that made it, as an event.
  The answer and what the app did with it are saved together, so it hears of each
  once. If an agent's request led to it, that request waits, and gets what `event` returns.
  A POST that was cut off by a power failure is the exception: as with any other,
  you or the agent decide first.
- **`watch: true`** waits for news for as long as it takes. It's only for addresses that start with
  `t3://`. A newer one with the same `tag` takes its place, a broken connection is made again without
  the app hearing of it, and news comes at most 4 times a second.
- **`os({do: "notice", text})`** tells you something above the pill, wherever you are. A press on it
  opens the app. The conversation has only the latest notice of each app, as one small line
  that also leads there, so an app should show by itself what it has to say. The log has all of them.
- **What an agent sees of it.** A request isn't over while an app still waits for an answer
  that it asked for, also if the agent said it was done. Then the agent is told how that went and what changed,
  and sees what the page says, so that it notices an error that the app only shows.
- **`sign_in: "google"`** uses your account. The log, the agent and the app only
  know that name. The part of the system that sends requests gets a token for each,
  shows it only to Google's own addresses, and takes it out of any answer.
- An app that asks for the same page again before it has the answer gets one answer.
- Before new code is saved, its web requests are tried too, with failures as the answers.

### Extensions, and which build has them

An extension is such an app in a file, for `/install` or the agent to install. Its
first line says what it is, as in `// Lamp: the light on the desk`. Those for
everyone are in `extensions/`. An edition is a list of the ones that a build offers:

- `extensions/computer.frde` is for `./do run`.
- `extensions/web.frde` is for the website. A new extension isn't there until it's
  added to that list, and a test refuses anything that isn't in this repo.
- `./do run --edition=<file>` takes a list from anywhere, with paths from where that
  file is. That is how to keep extensions of your own in a repo of your own. If one
  needs something that the system can't do, add that here in a general form.

Installing copies the code into the log. From then on it's the machine's own: it
stays, also under a build that doesn't offer it, and a newer version of the file
changes nothing until you install it again, which replaces the code there. When a build comes with a newer one,
Home says so, with a button that installs it. What the app holds stays, if the new code can work with it.

## Programs for Linux and Windows

The machine can run programs that were made for 64-bit Linux, as they are. There is no Linux in it: `crates/linux` answers
what they ask its kernel for. Windows programs run on top of that with [Wine](https://www.winehq.org), also as it is.

```sh
./do program linux tools/programs.frde wine <folder with your own programs> wine.img   # Wine from WineHQ, and a shell and the usual tools from Ubuntu's packages
./do program linux tools/programs.frde folder "A name for it" <folder> programs.img    # or any folder that looks like the root of a Linux system
./do program linux tools/programs.frde t3-code t3.img                                  # Chrome, for the T3 Code of this computer. `wine-and-t3-code <folder> <image>` makes both
./do run --programs=wine.img
```

Then `/run hello.exe` starts one, and an agent does it with `program.run`. What isn't in a folder of Linux belongs in `/programs`.

- **What goes in and comes out.** A program gets copies of the files of a folder, or of all files, and begins in that folder. When it has ended, the files that
  it wrote, changed or deleted there are events like any others, by whoever started it, so they can be undone. Everything else that it did is gone, and the next one
  starts with everything as the image has it. Links that it made, and files whose path has more than 512 bytes, don't come back, nor do
  those after about the first 100,000, or more than the system keeps of all files together (32 MB), or than can be kept with the memory that is free by then, which takes up to 32 times as much for a moment (so about 28 to 32 MB with 2 GB), and it says so. That goes for what it deleted, too.
- **What is not text** has `.base64` after its name in the system, and doesn't for the program, unless another file has the name without it.
- **Text** has `\n` at the end of each line here, as everywhere in the system. If a program wrote `\r\n`, the next one gets `\n`, and the result says for which files.
- **What others change meanwhile** stays as they made it. What the program wrote instead isn't kept, and it says so. Nor does a program replace a file
  that it wasn't given, and it isn't given those whose names it can't have, such as `a//b`, or `a/b` next to a file `a`. That is said too.
- **The image** is a disk of its own that is only read, with up to 200,000 files and folders whose names take 32 MB together. It isn't part of the log, so a machine without it has no programs, and says so. One that is damaged
  or can't be read isn't used, and that is said too. The agent is shown the names in `/programs` up to 3 KB, and how many more there are.
- **The power may fail** at any moment. The program is then started again from the beginning, with the files as they are by then. That's fine, because nothing that it did had left it.
  One that was running each of the last three times that the system went down isn't started again.
- **Windows.** A program draws them itself, in memory that it shares with the system over Wayland, the way that programs for Linux do today. They are all on one page,
  "Running program", which opens with the first and closes with the last. Home has it too while you're elsewhere, with a button that stops the program. While that page is open, every key and the mouse are for the program, until Ctrl+K gives the keys
  to the prompt and back. That there is a window, and its title, is an event, at most one a second, but for its end. The title may be words of a file that the program was given, so it goes when that file is erased. What is in it, and what is typed and pressed there, isn't, as it's lost with the program anyway.
  So an agent can start and stop a game, but not see or play it. Of parts that lie on top of each other, the 32 in front are drawn, and at most eight times as many pixels as the screen has.
- **Direct3D and OpenGL** are drawn by the processor, with [Mesa](https://mesa3d.org). A Windows version of Quake makes about 30 pictures a second in 800 × 600. Vulkan isn't there.
- **Time.** Without a window, it's stopped after two minutes, or what `secs` says, up to 30 days. While it shows one, that time doesn't pass, and it begins again when the last one closes, so a game can still save. They run one after another, and the system goes on next to them.
  Only when a program with much memory makes a copy of itself, ends, or makes a large file longer again that it still shows in its memory, it waits until that is done. If all of a program waits
  for something that can't happen any more, it ends at once.
- **Memory.** It gets what is free, except for what the system keeps for itself. With `--programs`, a machine has 2 GB, which Chrome needs. Of what it says, 16 MB is kept, or what half of the free memory can keep in the end, which takes up to 45 times as much (so 16 MB with 2 GB). What the system keeps for itself
  stays in long stretches, so a program that leaves only small holes between its pages is stopped although much is free. Like Linux, the system also ends how many
  files, tasks, locks and waiting messages there can be, and tells the program.
- **In a browser on another device** the window is shown and used the same way. The machine sends what changed in it since the last picture that the page drew, as JPEG,
  and never has more than two on their way. So a slow connection gets fewer pictures, and not older ones. Colours are coarser while it moves, and sharp again once it's still.
  When a game wants the mouse for itself, a click on the window gives it, and Escape gives it back. Escape alone also reaches the game. Keys that were down are let go when the page is left or its connection ends.
  The size of the screen that a program finds is that of the page that was used last, from 800×600 to 1920×1200, and stays so until it ends.
- **The website has none of this.** Its page is compiled without it (`without_what_is_usual` in `frde-lang/tools/src/layers.frde`, which leaves out the feature `programs`), into `target/site.wasm`. Publishing refuses a page that still has
  any of the words that only this part says (`xtask/src/site.frde`).
- **Between programs.** The programs of one run reach each other by pipes, sockets and ports, as on any computer, so a server and the browser that shows its page work together. No other run, no app and nobody
  outside reaches these ports, and a program that asks which connections there are hears only of the computer itself. Terminals are there too (`/dev/ptmx`), for programs that run a shell inside them, but Ctrl-Z stops nothing.
- **T3 Code.** If the image has `/programs/t3-code`, Home has a tile for it. It shows the page of the [T3 Code](https://t3.codes) that runs on the computer around the system (`127.0.0.1:3773`
  there), in Chrome, already signed in, so its threads are used here as in any browser. That is the one way out for a program: it's open while the program of the image that is called `t3-code` runs,
  without arguments, typed text or a folder to start in, and for no other (`crates/linux/src/door.frde`). Another gets "connection refused", and a file of an agent that has the same name only starts as `./t3-code`, without the door. The computer signs in itself, with
  `~/.local/bin/t3`, and gives Chrome only the cookie, so no code is in an address, a title or the log (`xtask/src/door.frde`). In T3 Code's settings the device is called frde_os, and can be removed there. Each start of the computer's side adds one.
  Only what stays of any program does, such as the titles of its window: closing it ends it, while the threads go on where they are. An agent can open it, but not see what is in it. It has **Threads** for that.
- **What isn't there:** any other network, sound, 32-bit programs, and more than one processor. Of what Linux can do, there is what shells, the usual tools, threads, Node, Chrome
  and Wine use. Anything else gets the same answer as on an older Linux that doesn't have it yet.
- In a web page there are none.

`./do e2e programs` runs some of our own, and `./do e2e windows` downloads Wine and runs a Windows program and a game in its window. The second only runs when you name it.

## Your calendar and mail

```sh
./do connect google client.json   # once. Without the file, it says how to get it
```

This is an experiment, so connect an account that you made for it, not your main one.
The command and the web page both say so, and go on only once you type "I understand".

Then start the system again and ask `what's on tomorrow?` or `did Sam mail me?`.
The agent installs the **Calendar** or **Mail** app for that. `/install Calendar`
does the same without it. Both only read: Google itself refuses anything else.

- Calendar keeps the next 30 days of the calendars you have switched on, and looks
  for changes every 10 minutes. It also writes them to `calendar.txt`, for other apps.
- Mail keeps the start of the last 20 mails in your inbox, and looks every 5
  minutes. Searching and reading a whole mail ask Google at that moment.
- The key to your account is in `~/.config/frde-os/google.json` on the computer that
  runs the system, readable only by you. The system gets tokens that last an hour.
  To take it back, remove the file, and the access at
  [myaccount.google.com/connections](https://myaccount.google.com/connections).
- What they read is in the log, on a disk that isn't encrypted, and stays in history
  after you delete the app.
- A mail can hold text that tries to give the agent orders. Its instructions say to
  ignore that, which helps but guarantees nothing.

## History

Everything that happened stays until the disk is full, and
any moment of it can be looked at and brought back. People have Undo for that, and the agent has the rest:

- `/undo` takes back what the agent changed in its last request, and again the one
  before. An agent has `undo`, `rewind`, `history.read` and `history.find`, and its scripts can ask for anything else, so ask it for anything earlier.
- A script can ask the log. `system()` is all that the system knows, now or at a moment such as `{ago: 3600}`, `events({kind, text, ago, since, before, most})`
  is what happened, and `read("a.txt", {ago: 3600})` is a file as it was. Counting, comparing and adding up is up to the script, so nobody has to build a
  command for each question. `print(Object.keys(system()))` says what there is, and a wrong kind of event names all of them. One script gets 5000 events
  or 4 MB of them at most, with texts cut to 2000 bytes, and hears where to go on. Apps can't ask, because what they do has to come out the same when it's done again.
- What a request shows the agent and what `system()` gives have the same names. `passkeys` has both uses of one: `opens_the_disk`, and `approve_requests` with
  those that approve. The instructions name every part and every kind of event, and a test compares them with what there is.
- What a request shows stays small however much there is: 30 files and timers, the start of 8 files, 100 names of views, what 40 apps can do, and the code of the
  app on screen if that has at most 3000 bytes. It hears how many files, timers and views there are, and looks up the rest. What changes least comes first, and what changes at every step last,
  because a service only keeps the start of a request ready that is the same as before.
- What only the page or the kernel can know, such as whether the disk is locked, they tell the machine, and it's an event like any other.
- Going back is a new event, so that can be taken back too. It doesn't unsend messages.
- `/erase name` deletes a file and removes its content from history, for good, also
  where an agent read it, itself or with a script. Copies elsewhere stay, such as in the chat, in other
  files, in an app that was built from it, kept some of it, answered with it or stopped with it in an error, in the agent's plan, in commands that it gave about something else, under a name it had before, and in what was sent to a model, a site or a person.
  What was still on its way when you erased it, such as the model's next step or the answer of a site, is cleaned as it arrives,
  and isn't saved to a file. A program that was told something of it goes on, but one that still waits isn't started.
  What code of the agent printed or answered goes too, if the
  request had seen the file, because nobody can tell where it had its words from.

How it works: events are the transactions of [our database](https://github.com/FredericDesgreniers/frde-db/blob/main/ARCHITECTURE.md), and each field of the state, each file and each app is a fact in it, which knows
since when it holds. Small files and apps are saved with each change, but for the ticks of an app. Of a large one it's only noted that it changed. The rest is saved now and then, and a look at a moment in between does the
events after it again. So one file at any moment takes a tenth of a millisecond, and the whole state a few. Old files are
joined and packed in small steps between other work. When the disk is full, the oldest moments go first, and whatever needs room to be merged keeps it.

Measured with Snake running all the time, on a PC, with `crates/sim/examples/scale.frde`:

| | 1 million events | 10 million events |
|---|---|---|
| History, per copy | 12 MB, and 3.5 MB of old states | 119 MB, and 34 MB of old states |
| Start, without the firmware | 8 to 16 ms | 12 ms |
| Longest pause | 2 ms | 2 ms |
| One file at any past moment | 0.06 ms | 0.09 ms |
| Everything at any past moment | 2.4 ms | 10 ms |

`./do run` makes a disk of 4 GB, which only takes the space it uses. A disk from before the database (2027) is too old to
be read. The system sets it up as a new one, also in a browser, and what was on it is gone. One that an
earlier version had already moved into the database still opens, even if that was cut off before its very last step. If the power fails while a disk
is set up, the next start does it again. A device that leaves rubbish in a sector it was writing at that moment is the exception:
the system then takes the disk for someone else's and leaves it alone.

## Your threads in T3 Code

**Threads** is an app for [T3 Code](https://t3.codes): the coding agents that work on your computers,
with everything they say, ask and change. It isn't made by T3 Tools. The system signs in as a phone does,
so T3 Code goes on running where it is.

`/install Threads`, open it, and press **Connect a computer**. In T3 Code, on your phone or a computer, open
Settings, then Sharing & access, make a pairing link and copy it. Paste it in the box that came up, and your
threads appear. If the computer isn't in your tailnet, choose its T3 Connect address for the link. An address in your local network only works for the computer that runs this system. In that
box, only the code of the link works too. It goes to T3 Code on the computer that runs this system, unless you fill in another address. More
computers are added the same way, one link each, and **Computers** below the list also removes them.

That box (`xtask/src/pairing.html`) belongs to the pages that show the machine in a browser, and not to the system: the link is a key,
and never gets into the system or its log. For the same reason, a pairing link that you paste anywhere
else on that page opens the box. Only the code can't be recognised, so don't paste that elsewhere. The page itself is plain HTTP, so it only takes a link on the computer that
runs the system, or over Tailscale. What passes a page with `--port` on to others has to be private too.
Without a browser, or by hand:

```sh
t3 pair                                    # on the computer that runs T3 Code. It prints a link
./do connect t3 '<the link>' [name]        # on the one that runs this system
```

`./do connect t3` lists the computers, and `./do connect t3 forget <name>` removes one.

- What it does: read, search, send, queue, steer, stop and go on, approve, refuse with what to do instead, answer, look at changes,
  reply to an answer or fork from it, ask something on the side, go back to before a message, also with the files if the thread has a copy of its own, start
  threads in the project's folder or in a copy of their own, choose the agent, its model and options, what it
  may do, plan first, and pin, settle, snooze, archive, rename and delete. Also add a folder of the computer
  as a project, find words within one thread, and use its terminals.
- Every list has first what needs you or is done, then what is settled or snoozed as one line that opens, and last what
  works. It holds 80 threads, of which the newest 30 settled ones, and says how many open and how many settled ones it leaves out.
  Each thread there can be settled, pinned, snoozed, marked unread and archived without opening it. On a screen of at least
  900 pixels, that list is also beside the thread that is open.
- `/side` or `/btw` before a question, or **Side chat** under More, asks it in a chat of its own. That one knows the
  conversation up to then, also while the thread works, and nothing of it goes back. A thread's side chats are one line above
  its prompt, which opens to go to them or delete them. The list of threads doesn't have them, unless one needs you.
  The newest 20 are known. A side chat can't have others.
- A terminal keeps the last 300 lines. One that never stops printing is shown at 8 KB a second, because
  all that shows also goes into history. What you type goes there once: if the connection breaks just then, it
  says so and gives your text back, instead of typing it again.
- It can't sign in with a T3 Connect account and find all computers by itself. T3 Connect lets only
  T3's own apps connect that way, so each computer needs a link once.
- After a stop, messages that wait stay where they are until you press Go on.
- When a thread needs you or is done while you're elsewhere, it says so above the pill. That can be turned off.
- The system's own agent can do the same through the actions of the app: `what are my threads doing?`,
  `tell the login thread to add a test`.
- Everything you send has a name of its own, by which T3 Code knows it. So it can be sent again after a
  power cut or a lost connection, and still happens once.
- **Who can use this system can run anything on that computer**, and so can whatever fools its agent. The
  box and the command say so first. To take it back, remove the device in T3 Code's settings too.
- The sign-in is in `~/.config/frde-os/t3.json` on the computer that runs the system, readable only by you,
  and is bound to a key that is in there too. The system never sees either.
- The link has to be `https://`, or lead to this computer itself or over Tailscale. Anything else could be
  read on its way.
- What it shows is in the log, on a disk that isn't encrypted. The app keeps the list and the end of one
  conversation, and gets the rest when you ask for it.
- It speaks the protocol of T3 Code 0.1.18, which isn't a public one, so an update there can break it. It then
  says so, and skips what it doesn't know.
- Files go with a message: press the paperclip, paste a picture, or drop files on the page, up to 50 MB each. The page that
  shows the screen sends them to T3 Code through the computer that runs the system. The system only gets their names, so
  what is in them is never in its log. It takes them while a thread or a new one is open. T3 Code keeps what wasn't sent for a day.
- Pictures show in messages and in answers that name one, and a press shows one by itself. T3 Code gives out an address for each that works for a while without a
  sign-in, and only the computer that runs the system sees it. A picture on a site shows once you press for it, because that tells the site. Others, such as WebP and those over 8 MB, only have their name.
- Not there: the browser preview, voice, suggestions for a next message,
  and moving a thread to another project.
  What asks for one of those says to answer it in T3 Code itself.
- It isn't on the website, because a web page can't keep that sign-in safe.

For other apps, the addresses are:

| | |
|---|---|
| `GET t3://threads`, `t3://threads/ID` | The list, and a conversation. With `?after=<cursor>`, only what changed since then, and with `watch`, once something does. |
| `GET t3://threads/ID/find?q=WORDS`, `t3://folders?path=PATH` | Where the words are in a thread, and the folders of a computer: what is in `PATH` if it ends with a slash, and otherwise what begins like it. |
| `GET t3://threads/ID/terminal/NAME` | What a terminal shows, with `?after=<cursor>` as above, or `?words=1` for plain text. |
| `PUT t3://threads/ID/terminal/NAME/open`, `…/write`, `…/close` | `write` needs an `id`, and as `seen` the cursor of what you saw. |
| `PUT t3://projects` | Add a `folder` as a project. |
| `PUT t3://files`, `t3://files/ID` | Ask the person to choose files. A list that is watched tells of each in `files`: `new` until an app says with `to` or `project` what it's for, then `coming`, and `here` or `failed`. Send `files` along with a message when they're `here`. |
| `PUT t3://pairing` | Ask the person for a pairing link. The answer only says that they were asked. |
| `GET t3://threads/ID/before/ITEM`, `…/items/ITEM?from=N`, `…/changes` | What came before, all of one item, and the files that changed. |
| `GET t3://search?q=`, `t3://agents?on=`, `t3://branches?project=` | Searching, and what a new thread can be started with. |
| `PUT t3://threads`, `t3://threads/ID/VERB` | Start one, or do something with one: `send`, `stop`, `answer`, `settle` and so on. The body has an `id` of 6 to 80 letters, digits and hyphens. |

## Updates

Something outside the system gets, tests and installs its new versions, and the system says when. `./do run --updates=<folder>`
connects the two through a folder:

- The updater writes `versions.json` there, under another name first and then renamed. `now` is the version that runs, `ready` one that passed its tests, and `last` how it
  ended when it tried to update or was asked to, without a new version coming of it. Without `failed`, there was nothing newer.

  ```json
  {"now": {"name": "29 Dec 2026 (9255145)", "news": ["Side chats"]},
   "ready": {"name": "30 Dec 2026 (1a2b3c4)", "news": ["Updates from inside"], "more": 3},
   "last": {"at": 1798556400000, "failed": "It doesn't start"}}
  ```
- When there is a `ready`, the system asks for it by itself as soon as that disturbs nobody: no person did anything for 10 seconds, no agent, program or
  request is at work, and no file is being erased from history, which a restart would begin all over. It leaves a file `wanted` in the folder that says `ready`. The updater removes it and restarts the system with that version at once.
- Until then, Home shows what is new, with **Update**. That, `/update` and saying "update" to the agent leave `wanted` empty. Then the updater looks for
  the newest version first, and tests that. So the system can only ask: it never says which version, and nobody in it can choose one.
- While `last` has a `failed`, the system doesn't ask by itself, and it asks only once for each version since it started. The updater takes `failed` away once another version is ready.
- An open page stays as it is meanwhile, for up to 15 seconds before it says that the computer doesn't answer. Then it goes on as the new version:
  what is half typed, marked or scrolled goes along, and what was asked in between is done once. Only a click in the moment of the change itself counts for nothing. It only loads again if the page around the system
  changed too. That shows for a moment, and nothing typed is lost either. While
  something is half typed at the machine's own screen, without a browser, the system doesn't ask by itself, because that would be gone. The first update from a version that can't do this yet loads the page again.
- `./do build` in a folder without changes keeps the page that it made under `target/pages`, so that the next start doesn't have to make it.
- After the restart, `now` has another name, and the system says that it was updated and what is new. If the new one didn't start, the
  updater puts the old one and its disk back, and `last` says why.
- A request that a power cut interrupts is made again, with the name of the version that it's from. If that isn't `now` any more, it's done and nothing happens.
- The system reads the folder within a second or so, and keeps 20 things that are new. A name is one line of up to 80 characters, and another one for each version.
- Without `--updates`, nothing about this shows, and `/update` says so.
- On the website, the tab with the machine looks for a new version every 10 minutes, loads all of it, and waits until a restart disturbs nobody, as above. Then it
  goes on as that version in place, and so do the other tabs. The key of a locked disk goes from the old worker to the new one in memory, so nobody has to
  touch a passkey again. If the page around the system changed too, the tabs only load again while nobody sees any
  of them, nothing is half typed in one, the disk isn't locked and nobody signed in to Google. Otherwise that waits until the person loads one. Then the others
  do so at once, also if that ends a request to the model, because the new one can't go on before they do. Any older tab moves on at once like that when a tab with a newer version is opened. Nothing of the machine is ever written to the browser's storage for this, because that isn't encrypted.

## Large things

Nothing an agent may do has a limit on size, apart from the storage. Only what the model is
shown at once is limited, and then it's told how much there is and how to see the rest.

Files and results:

- `file.read` shows 32 thousand characters, or up to 64 with `length`, starting at `from` or at a `line`.
  `file.find` searches files and apps by line, 100 at a time, and with the `path` of a file it gives each
  place in it. `file.list` lists a folder, and `file.edit` changes one piece of a file.
- `view.read` and `history.read` read on in the same way, and `view.read` can `save` all of it in a file.
- An answer from the web, of an app or of a program that is longer than 32 thousand characters is kept whole in a file
  under `web/` or `programs/`, and the agent sees its start. When something else needs the room, the oldest of these go
  first. One that is renamed or changed stays. If what it answers was made from a file, and that is
  erased, it goes too.
- The agent sees what it did in this request: each command in short, and its result. The newest results are
  whole, 32 to 64 KB together if there are more. Older ones are shortened, and `result.read` has them. When they are more
  than 128 KB together, the oldest are shortened for good, and then left out. Both are said.
- `plan` keeps a text of its own in sight.
- Of an open app with long code the model only hears how long it is, and of an interrupted request it sees 1000 bytes of what that sent.
- A page shows the first 256 thousand characters of a file, and says how much there is. Files, and lists of files and
  timers, together get 512 KB on a page. What comes after that isn't shown there, and that is said in its place.

Work:

- All commands in a reply run, however many there are.
- `run` runs a script once, in the language of the apps. The commands that it gives run after it ends, and
  none do if it fails. `app.try` uses an app without anything happening, and tells what each input does.
- Code that fails its trial is kept as a new file in `apps/`, so that one edit can fix it.
- One step does only so much work, about 3 seconds of it, and writes 32 MB, or one thing that is larger. So nothing
  else waits long. The rest is refused, and goes in the next step.
- However much apps do, a request to the model waits for them at most twice. What an app can
  do is then left out if it isn't known yet, and the model is told so.
- An app gets every answer whole, unless it's larger than all storage. Then it gets the start, and is told so in `error`.
  Keeping more of it than there is room for stops the app with "storage is full", and it can only have as many values at once as fit in the memory that is free.
- A request has no limit on steps, but on what it costs: 1 dollar, until someone changes it with `/budget 2`, or an
  agent with `budget.set`. That also counts for those that are running, and the agent sees how far it is. At the end the
  request stops, and asking to go on gives it as much again. The computer or website that asks the model says what each step cost, in a last
  line after the answer: `cost 0.0012`. A step that nobody knows the price of, or that failed, counts for a cent, and none for less than a twentieth of one.
  What a request starts by asking the agent again is paid from the same budget.
- However many requests there are, the agent works on 8 at once, and 64 messages and web requests are on their way at once. The rest wait,
  and a person is told so. Apps can watch for news of any number of things. Of more than 32, they take turns of 10 seconds, so some news comes later.
- There can be as many timers as there is storage. The agent is shown those that go off first, and `timer.find` finds the others.
- What someone asks or an agent says can be of any length. Of more than 8 KiB, the start stays in the conversation, and all of it goes to a file: what someone
  asked under `asked/`. What an agent or an app asked goes there too, and what an agent said to `said/`, until something else needs the room
  or a file that it may repeat is erased. Of a timer's label, apps hear the first 2000 bytes.
- When apps have made 80 web requests in one step of a request, it no longer waits for what they ask after that. They go on by themselves.
- Events that are too large for the disk at once aren't saved themselves, but what they led to is, and history has a gap.

`tools.frde` in `crates/harness` has most of this.

## Rules the tests enforce

`rules.toml` names the most important of these, the code that sees to each and the
test that guards it. `./do check` builds a copy of the code in `target/rules`, apart from the real one, in which every
rule has a switch, and runs each test with its rule off. If it still passes, the
rule could be lost without anyone noticing, so the check fails. The same goes for a test
that fails with every rule in place, that is gone, or that takes over a minute. Of one that fails with every rule in
place, the check shows what it said.

- An event reported as saved is never lost, whenever the power fails.
- An app, the commands it gave and what it was given always agree, whenever the power fails.
- Damage to one mirror is repaired. Damage to both is refused, never hidden,
  except when it hits only the very last batch: that looks like a torn write.
- Any moment in history is exactly the state as it was.
- Damage to both copies of an old record loses that part of history. The closest
  moment before it is shown instead, never something that wasn't so.
- The content of an erased file is gone from the disk once the system says so.
  It says so only when every block was checked or written again, in both copies. If a part
  of the disk is broken, it goes on without saying so, and tries again every ten minutes and at every start.
- Messages and web requests that change something are never repeated by
  themselves. If one is interrupted, the user or an agent decides. The exception is what goes to T3 Code,
  which does each thing once, however often it's told.
- A program for Linux or Windows changes nothing but the files of its folder, and those only once, when it has ended.
- An agent sees what its apps made of the answers they waited for, before its request is over.
- What is left out of something for lack of room is said, to an agent and to an app.
- An app hears of each web request it made once, whatever fails, and in one piece with what it does about it.
- What proves who you are to a site never reaches the log, an app or the agent, and goes to no other site.
- Work that needs the network waits for it, also across restarts.
- Downloads arrive exact or not at all, however bad the connection.
- Traffic to a site that can do it is safe from a later quantum computer.
- A site with an expired, mismatched or untrusted certificate is never sent anything.
- JSON is written as it always was, and every number reads back as exactly itself.
- Broken, deeply nested or huge JSON is refused or read in good time, also with keys chosen to be slow.
- Any component tree from a model is either rejected or drawn inside its area.
- Nothing sticks out at the sides of the screen, from 320 pixels up: no part of a page, of the pill or of what
  shows above it. The drawing code itself checks this in every test, because clipping would hide it.

## Not there yet

- **Real hardware.** Only virtio disks and network cards and PS/2 input work. A
  PC needs NVMe, USB and its own network card driver.
- **Network limits.** IPv4 only, and only outgoing connections. At most 8 MB of
  an answer is kept, counted after unpacking.
- **Large storage.** All files and apps are in memory, so together they can take a twelfth
  of the room for files on the disk, and at most 32 MB. In a browser that is about 2 MB.
- **Isolation.** The system itself runs in one address space on one core. Only apps are apart from it.
- **Windows of programs.** An agent can't see or use those for Linux and Windows, as no model is shown a picture.
- **Other services.** Any that speaks HTTPS works, but only Google and T3 Code can be signed
  in to. Nothing can reach the system from outside, so apps have to look for news, except from T3 Code.
- **Other scripts.** There are letters for Latin, Greek and Cyrillic. Anything else, such as
  Japanese, Arabic or emoji, is kept and sent as it is, but shows as an empty box. A browser
  shows it while it's being put together.
- **Larger text.** In a browser, zoom the page, on a phone with two fingers. There is no setting
  of our own yet.
- **Endless history.** When the disk is full, the oldest moments go. After ticks
  were joined, the moments between them can't be seen any more.
