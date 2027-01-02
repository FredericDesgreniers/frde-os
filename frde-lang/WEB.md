# Pages, designed from the ground up

How frde-lang makes web pages: what is fundamental, what the compiler takes over, and in which order it's built.
It has all that [Solid 2.0](https://github.com/solidjs/solid/tree/main/documentation/solid-2.0) is made of: only what changed runs again,
waiting is part of every value, and a page can start on the server. The last section says what isn't built yet.

The ideas of signals that wait, of changes that land together, and of taking over a page are those of Solid, by Ryan Carniato and all who work on it, who
wrote down openly how they got there. Thank you! None of its code is in here.

## What it comes down to

A page is a calculation from things that change over time. Everything else follows from four rules:

1. **A calculation only reads.** So it can run at any time, run again, stop halfway, or run on another computer.
2. **A change lands as a whole.** Nobody ever sees a part of it, or something old next to something new.
3. **A value that isn't there yet stops who reads it.** So no value is ever "maybe loading", and nobody has to check.
4. **Everything belongs to something.** When a part of the page goes, all that it started goes with it.

Solid has the same four, but JavaScript can't hold anyone to them, so it warns while you develop. We own the language, so most mistakes don't compile.

## How it looks

```rust
#[derive(Clone, PartialEq, Crosses)]
struct Entry { #[key] branch: String, done: u32, total: u32 }

#[server]
async fn queue_of(team: String) -> Result<Vec<Entry>, String> { .. }
#[server]
async fn leave(branch: String) -> Result<(), String> { .. }

fn Queue(team: Live<String>) -> Html {
    let entries = ask(|| team.get(), |team| queue_of(team));
    let drop_it = action(async |act, branch: String| {
        act.guess(entries, |all| all.retain(|e| e.branch != branch));
        leave(branch).await?;
        act.ask_again(entries).await;
        Ok::<(), String>(())
    });
    <Failed instead={|why| <p>{why.text.clone()}</p>}>
        <Loading instead={<Bars />}>
            <ul class:old={entries.is_changing()}>
                {for e in entries { <Row entry={e} on_drop={drop_it} /> }}
            </ul>
        </Loading>
    </Failed>
}

fn Row(entry: Live<Entry>, on_drop: Action<String>) -> Html {
    <li>
        {entry.branch} " " {entry.done} " of " {entry.total}
        <button on:click={|| on_drop.run(entry.branch.get())}>"Drop"</button>
    </li>
}
```

`examples/web/crate.frde` is a whole page of this kind, a shop for records. `frde build --server crate.frde` makes it, and `node serve.mjs crate.server.js` shows it.

If one more test of one branch is done, exactly one text on the page changes. If the team changes, the old list stays, marked as old, until the new one is
there. A dropped row is gone at once, and comes back if the server refuses. The first page arrives with the rows in it.

## The parts

Each only knows the ones above it. `time` tells `signs` what waits, and keeps what was pressed for it, without looking at either.

| | owns | never | where |
|---|---|---|---|
| `graph` | values, calculations, who asked what, and who belongs to whom | knows about time, a page or a network | `src/js/live.js` |
| `time` | changes that wait, guesses, failures, and when something lands | knows what a page is | `src/js/live.js` |
| `data` | the fields and rows of a value, by key | decides when something lands | `src/js/live.js` |
| `page` | tags, components, `Loading`, `Failed`, `Together` | touches a page itself: it asks one of the three below | `std/web.frde`, `src/tag.frde` |
| `signs` | what is shown while something waits, takes long or fails, if nobody says otherwise | decides what waits | `src/js/signs.js` |
| `browser` | the page in a browser, and taking over one that came from a server | calculates | `src/js/page.js`, `src/js/over.js` |
| `shared` | what everyone sees, the order of its changes, and undoing one | trusts what a browser sends, or tells of what isn't on the disk yet | `src/js/shared.js`, `std/shared.frde`, `src/shared.frde` |
| `server` | the page as text, sent while it's made, and calls from the browser | trusts what a browser sends | `src/js/server.js`, `src/js/cross.js` |

The first three are plain JavaScript that every page shares, and only what a page uses of it is in its script. `tests/web/live.mjs` makes thousands of random
programs of them, with answers that come in any order, and compares each with a version that works everything out from scratch.
`tests/web/pages.mjs` does the same with whole pages: tables, lists and drawings made by `if`, `for`, `match` and components that wait, ask again or fail, alone and from a server.

### `graph`

```rust
let (count, set_count) = signal(1);        // Live<u32>, Set<u32>
let double = memo(|| count.get() * 2);     // Live<u32>
effect(|| count.get(), |n| println!("{n}")); // the first part reads, the second acts
```

- `Live<T>` can only be read and `Set<T>` can only write. **A calculation that holds a `Set` doesn't compile**, and neither does a `Set` that everyone can reach.
  It works like `Send`: the compiler looks at what a closure holds, through all it's made of. What hides its type, as a `dyn` or a type that is only
  given later, can still have one in it. Then the page stops at the write, and says so. The same goes for a value with tags in it, because their handlers may have a `Set`.
- A change marks what depends on it, and a value is worked out when someone reads it. So a value is never old, and what nobody reads costs nothing.
- If a calculation comes to an equal value, nothing after it runs. An effect doesn't act again if all that it asked is still the same, or if it comes to
  the same number, `bool` or `char`.
- What a component gets as `Live<T>` stays live: `<Row n={count.get() + 1} />` becomes a calculation. What it gets as `T` is given once, and
  giving it something that changes doesn't compile.
- `on_gone(|| ..)` is for what has to be given back, such as a timer.

### `time`

- What is written in one go lands together. Until then `get` says what the page shows. `land()` lands it now.
- **`ask(question, answer)`** is a value from elsewhere. The first part is a calculation, and the second is `async` and gets what the first came to.
- A change that makes something wait that is already on the page is held back as a whole, until the answer is there. Other changes go ahead. If two change the same thing, they become one.
- **What waits for the first time never holds anything up.** All else is shown at once, with a quiet sign where the value will be. Nobody has to write anything for that, and `Loading` is for showing something
  of your own instead. A server that begins the page waits for what has no `Loading` around it, so it's there from the start.
- **What was pressed, and what is about to change, says so** if it takes longer than a moment, with `aria-busy`. That goes for a change that is held back and for an `action`.
- The signs are only tags, `<is-coming>`, `<went-wrong>` and `[aria-busy=true]`, and any rule of a page's own style wins over how they look, if it isn't in a `@layer`.
- Asking the same question again is quiet. `is_changing()` is only true when the question is another one, or when an action says so.
- `x.newest()` reads ahead of what is held back, as for a tab that has to look pressed at once.
- An answer to a question that isn't asked any more is thrown away, and its request is stopped.
- `hear(question, begin)` is for what comes in pieces, as from a socket: `tell.say(v)` is the next one, and each lands as a change. `follow` does it with a `#[server]` function that waits for news.
- An error goes to the nearest `Failed`, which can try again. If there is none, it says why in the place of what is missing, with a button to try again. All else goes on.
- In an `action`, `act.guess` shows what will probably come, and is gone when the action ends. `act.until(|| ..)` waits for something to become true, without seeing guesses. Several can guess about the same at once, and each only takes its own away. A guess changes what is shown in place, so what someone is writing next to it stays.

### `data`

What you keep is ordinary structs and lists. There is no second kind of value, as a store is in Solid.

- A field of a `Live<Entry>` is a `Live` of its own: `entry.done` is a `Live<u32>`. The compiler knows all fields, so this needs no proxies.
- `set_entries.update(|all| ..)` starts with the very value that was there, and only what it writes to is copied, with what that is in. `all[7].name.push('!')` copies the list, one entry and
  its name, and every other entry stays the same object, so nobody has to compare it. The compiler makes a second version of whatever such a change can reach, which looks whose a part is
  before it writes to it. Only plain code shares, which is nearly all there is. All of it is cloned first, as it says, if the value has something in it
  with a `Clone` or a `Drop` of its own, as an `Rc`, or a cell behind a `&`, or if what the change reaches has a raw pointer or a `static`, calls a `dyn` or a pointer to a function, as `to_string()` does, asks for a `capacity()`, or can write to
  a list, a struct or a `RefCell` outside. `format!` is fine, and so is a number outside. Whatever the compiler can't follow costs time that way, and is never wrong.
- Where a part is in memory, and how much room a list has, can be something else after an `update` than after a clone.
- What an `update` doesn't write to is no news, so no `effect` that reads it runs again, also if it never equals itself, as a number that is NaN.
- A new list from a server can change anything, so what is being read is compared.
- Rows stay by their `#[key]`: they move, and what is typed in them stays. A `for` over a `Live<Option<Entry>>` is for one that may not be there: what is made of it stays until it's gone.
- `chosen.is(id)` in a thousand rows runs in two of them when another one is chosen.

### `page`

`if`, `match` and `for` are the ones of the language, but if one way has a tag in it, another can be a text. The tags of a way are only made again when it's another one, or when the pattern of a `match` gives it a name, and a way that is a text follows all that it's made from. `Loading`, `Failed` and `Together`, which decides the order in which several `Loading` appear, are components.
There is `Context` for what everything inside of a component can use, `Elsewhere` for a dialog that is drawn at the end of the page, and `with_node` for what
needs the tag itself. `window` has what's around the page as something live: its `address` after the `#`, whether it `fits`, and if anyone sees it. Its `site`, `path` and `browser` never change, and a server that begins the page knows them too. `passkeys` makes one and signs with it: what comes back is as the browser gave it, and
only a server can say if it's right. A `<select>` shows its `value` as soon as there is an option for it, also if the options come later, or go and come back.

A variable of a component **is still there after its function returned**, for whatever the page keeps of it, because JavaScript never takes back what someone can reach.
So a handler needs no `move`. All else of the rules for lifetimes stays, and is checked. What is lent to something that the page keeps is lent forever:

- Nobody can change it, give it away or drop it any more, but only put another `Box` in the place of one. What handlers change is in a `Cell`, a `RefCell` or
  a signal, also because a browser can call one again while it still runs, as when it moves the focus.
- Something with a `drop` of its own, or of a type that only the caller knows, is dropped when the function returns, so it can't be lent. `move` gives it away instead.
- What a signal had before is never dropped in a browser, because nobody knows who still looks at it, and in an app some time later. So a `drop` is no way to notice a change: that's what `on_gone` is for.
- What a component keeps of its parameters lasts forever too, so it says `&'static` or `impl Fn() + 'static`.

**What a component can do without need not be given.** Its type says so: an `Option`, a `bool` or `Children`, also as a `Live`. `<Card />` has no title then, and `<Button is_off />` can't be pressed. Where an `Option` is
wanted, the plain value does: `title="Rows"`.

**A page looks as its libraries say, and then as it says itself.** The `lib.css` next to a library's `lib.frde` goes in front of the page's own style, and fonts and pictures that it names with `url("./..")` are put into it.

### The components of the system

`frde-lang/libraries/web-ui` has the components, colors, icons and letters of the system for a page in a browser, light and dark. Give it to the compiler in front of the page, as `frde_web_ui=frde-lang/libraries/web-ui/src/lib.frde`:

```rust
use frde_web_ui::{icons, *};

fn Queue(team: Live<String>) -> Html {
    let entries = ask(|| team.get(), queue_of);
    <Page title={team} beside={<Badge text="Running" tone={Tone::Good} icon={icons::CHECK} />}>
        <Card title="Waiting"><List empty="Nothing waits.">{for e in entries { <Item title={e.branch} side={format!("{} of {}", e.done.get(), e.total.get())} /> }}</List></Card>
    </Page>
}
```

The system draws each pixel itself, and here the browser does, so the two aren't the same to the pixel. The colors, sizes, letters and icons are, because tests in `crates/ui` compare them. How wide the window is decides whether a list is beside a page, and in the system it's the room that the page gets, so just above 900 pixels the two can differ. `tests/web/look.frde` shows every component there is.

`frde-lang/libraries/web-data` has more of them for a page that shows a lot of data at once: a sidebar with sections that fold (`Bench`, `Fold`, `Go`), narrow tables (`Table`, `Line`, `Cell`), a pane beside them (`Beside`, `Part`, `Facts`), a map in which each box is as large as what it stands for (`Tiles`), several sections below each other in place of a table (`Parts`), the way to where someone is (`Path`, `Step`), and small
tools above (`Strip`, `Tool`, `Find`). Without room for the sidebar it moves over the page, and the pane takes the place of the table. Where there is room, the sidebar and the pane are as wide as someone drags their edges, and the browser remembers it. While the rows of a `Table` are on their way or after they failed, the sign for that is as wide as the table, and `empty` is only said once there are none. It uses `web-ui`, so it's given after it, as `frde_web_data=frde-lang/libraries/web-data/src/lib.frde`. `tests/web/data.frde` shows all of it.

### `server`

- **The same program makes both.** Tags become text on the server and templates in the browser. All that touches a page already goes through about twenty functions.
- The page is sent as soon as its first part is known. Where something waits, its `Loading` goes first, and the rest follows in the same answer.
- **Taking over** a page runs its components once, with what the server had been told, and finds the tags instead of making them. Only the questions of an `ask` run, and not
  the requests. Solid has to put a false `fetch` in place for that moment, because there the two are one function.
- **Nothing is taken over on trust.** The name of each tag and answer is a fingerprint of all that it was made from: what made it, the values that it looked at, its HTML, and the
  question. Both sides work it out. The keys of a `HashMap`'s hasher don't count, and its order is
  that in which things went in. What differs in any of it, because someone clicked early or a clock went on, has another name, isn't found, and is made or asked anew. An answer
  is used once, and none after the page is all there.
- `#[server]` is a function that the browser calls and the server runs. What a browser sends is checked against the types before it runs.
- **What only the server may know isn't in the script.** The body of a `#[server]` function is replaced by the call before anything else looks at it, and only what a page reaches is
  written out. So a key that only such a function uses never gets there. A `#[server]` on anything that can't be replaced so, as a function without `async`, doesn't compile.
  `serve.mjs` only gives out the script of the browser, and only answers to the names it was told, because another site can give itself the address of this computer.
- **A panic ends one answer, and the server goes on.** Everything runs in turns there, so nobody could let go of a lock while someone else waits for it. So a lock can't
  be held over an `.await`, which is said while compiling, and waiting for one that is taken is a panic too.
- **Whatever ends in the middle lets go of what it took**, on a server and in a browser: a calculation that has to wait, and all that panics. Its locks are free again, and what it
  borrowed from a `RefCell` is given back, also if it had put the guard away somewhere or given it to something that it began, but no other `drop` of it runs. What it began goes on with what that took
  itself: something `async`, and each part of the page.

### A server that is a program

`frde build --serve page.frde -o page` makes one program for Linux, with the page and its script and styles in it, and nothing else is needed to run it. `tests/web/a-program.frde` is a small one.

- `Server::new(names).listens("127.0.0.1:8080")` is all that most need. In an app of the same program (`--app`, see `REFERENCE.md`) it hears that app instead. `new` begins with what an app has to have first, so a program makes its `Server` before it touches a file, if it can be in one.
- What only the browser has is in a module with `#[cfg(not(server))]`, and what only the server has with `#[cfg(server)]`. Types and `#[server]` functions are for both. A library of components begins with `#![cfg(target_arch = "js")]`, and is then only in the page.
- `web::Server::run(&Arc::new(web::Server::new(names)), listener)` answers. `first` looks at the head of each request and can refuse it before anything else is read, or say who that is in `who`. `also` answers what
  isn't the page, where `but_with_status` is for one that isn't a 200, and `head` takes the place of its title. Whoever has to write an answer by hand, as for a WebSocket, `takes_the_wire`, and with `one_that_only_says` a thread can write while the function reads. It waits for that thread before it returns, because then its place is free. A `#[server]` function finds the request in `web::request()`.
- Each request that is answered has a thread of its own, so what waits there just waits: `.await` is nothing but the value.
- `Changing` holds what a page wants to follow. `follow(|seen| watch(seen))` in the page asks for what comes after what it has seen, and `after` answers as soon as there is something. While nobody sees the page, it stops asking. `is_lost` says
  that nobody answers any more.
- `follow_each(question, |q, seen| watch(q, seen))` follows the answer to a question that can change. With another question it begins again from nothing seen, and the old answer stays until the new one is there.
- **A panic ends one answer** there too, with the thread that it's in. If that thread has a lock, the whole program ends, because what the lock guards may be half done. So whatever starts it should start it again.
  What the thread had when it panicked stays in memory, also what was sent. So a panic is for mistakes, and what someone sends is refused with an `Err`.
- It only answers to the names it was given, takes no more than 16 kB for a head and what `largest_body` says for the rest, waits 10 seconds for a head, and refuses all that isn't written exactly as a
  browser does. No other page can put it into a frame, and one of its own site only with `in_frames_of_its_own_site`. There it can hide that frame with `window::show_own_frame`. It only speaks HTTP/1.1, and encrypts nothing itself: `begin` takes any other wire, as a socket that is a file, and is told `who` is there.
- There are 512 places for all who come, and whoever says nothing keeps one for a minute. A page that shows something that's shared keeps one for as long as it's open. Who reads an answer slowly keeps it for a minute and another second for each 16 kB of it. So if the whole internet can reach it, something in front of it has to limit how many each may have.

### What everyone shares

What a server keeps and all who look at it see is written once, for both (`tests/web/shared.frde`):

```rust
#[shared]
struct Groceries { items: Vec<Item> }

#[change]
fn add(all: &mut Groceries, name: String) -> Result<(), String> {
    if name.is_empty() { return Err("Type a name first".into()) }
    all.items.push(Item { id: Id::new(), name, is_done: false });
    Ok(())
}
#[change]
fn tick(all: &mut Groceries, id: Id) { for i in &mut all.items { if i.id == id { i.is_done = !i.is_done; } } }
#[effect(add)]
async fn order(name: String) -> Result<(), String> { shop::order(&name) }

fn App() -> Html {
    let all = shared::<Groceries>();
    <ul>{for i in all.items { <li on:click={|| tick(i.id.get())}>{i.name}</li> }}</ul>
}
```

- **A change shows at once** in the page that made it, then the server makes it too, saves it and tells everyone. If the server says no, it's undone, and why stands next to what was pressed.
  With `#[change(wait)]` it only shows once the server has made it.
- **Both sides have to come to the same**, so what could differ doesn't compile in a `#[change]`: the time, chance, the order of a `HashMap`, a `static` that changes, signals, and asking a server. `Id::new()` makes the same one on both.
  What only one of the two has by `#[cfg(server)]` isn't found, and neither are `capacity()` and an address as a number.
- **A change is made once.** One that is sent a second time is refused. The server knows that of the last 10,000 pages, and until it begins again. One that panics changes nothing and ends nothing.
  The server makes one at a time, in the order in which they come, and makes some again when one before them is undone. So a change does nothing but change what it's given. After the server began again, the first change of a page that was open takes two seconds longer, because nobody knows which ones of it came before.
- **What is too deep to be read again is refused**, so what someone sends can't keep the server from beginning.
- **An `#[effect]` is what follows on the server**, after the change is saved, as for a light that is switched. It's given all that the change was given, or nothing. If it fails or panics, its change is undone, and those that were
  made since stay, but for one that is refused without it, which goes too. While an effect runs, what is changed after it is kept in memory as well, so one that never ends costs more and more. A page has nothing of it. If the server ends in the middle of one, the change stays and the effect isn't run again.
- `Server::keeps_in(folder)` says where it's kept, as one file of JSON for each `#[shared]`. A change is flushed to the disk before anyone hears of it. A field that is new begins empty. If what is there has something that the program doesn't know, the old file stays
  next to it. If it can't be read, the server doesn't start, and changes nothing.
- The server reads and writes it with `web::shared::<Groceries>().get()` and `.change(|all| ..)`. One within another is refused, because it could wait for itself.
- Each page has one WebSocket for all of it, and gets the whole of what changed. If it's lost, the page says so after 3 seconds, tries again each second, and catches up. While nobody sees the page it doesn't try.
- What one page changes happens in the order in which it was pressed. Whoever waits for one that got lost goes on after 2 seconds.
- **Whoever may open the page may see and change all of it**, unless `first` refuses: a change asks for `/_call/<file>.<name>-change`, and what is shared for `/_shared` with the names in its question. Another site can do neither. What a change may be made to is up to the change.

## What the language takes over

| Solid | here |
|---|---|
| warns of a write in a calculation | doesn't compile, because of `Set` |
| warns of a read that isn't live, or props taken apart | doesn't compile, or is live, by the type of the parameter |
| stores are proxies, which are another kind of value | fields of a `Live` |
| actions are generators, because `await` forgets what it belongs to | plain `await`, because the compiler puts that back |
| warns of a read after `await` that nobody sees | the answer of an `ask` is given all that it needs |
| waiting is an exception, which a `try` can swallow | the language has no `try` that could |
| an address can be a program, `javascript:` | one that isn't written in the page can't |
| a false `fetch` and `Promise` while taking over | a question and its answer are apart |
| `"use server"`, and care | `#[server]`, and what comes in is checked against the types |

## How small and how fast

Compressed, with all it needs and nothing else to load (2027-01-01):

| | script |
|---|---|
| `card.frde`, one value and one button | 6.0 kB |
| `bench.frde`, a table with a thousand rows | 9.8 kB (the same with Solid 1.9: 6.9 kB, with 2.0: 14.2 kB) |
| `crate.frde`, the shop, taken over from a server | 19.2 kB |
| `look.frde`, with every component of the system | 15.9 kB, and 26.3 kB of style, most of it the letters |

In Chrome, in milliseconds with drawing it. The best of 4 runs of each, taken in turn on a busy computer:

| | here | Solid 1.9 | Solid 2.0 |
|---|---|---|---|
| make 1,000 rows | 17.9 | 16.8 | 16.9 |
| choose one | 0.1 | 0.1 | 0.2 |
| make 10,000 rows | 178 | 189 | 188 |
| clear 10,000 rows | 20.8 | 17.9 | 18.9 |

A small change is mostly drawing. Here is what it takes with that, and what the script alone takes: the middle one of 40 (of 12 with 10,000 rows), in the best of 2 runs taken in turn
on a busy computer. Solid 2.0 wasn't measured again for these, and was within 0.3 ms of 1.9 before.

| | here | Solid 1.9 | the script, here | when all was cloned | Solid 1.9 |
|---|---|---|---|---|---|
| change every 10th of 1,000 | 5.6 | 5.1 | 0.5 | 0.8 | 0.2 |
| swap two | 2.1 | 1.9 | 0.2 | 0.5 | 0.2 |
| remove one | 2.1 | 1.8 | 0.2 | 0.5 | 0.2 |
| change every 10th of 10,000 | 63 | 60 | 2.7 | 4.2 | 1.1 |
| swap two of 10,000 | 17.9 | 15.7 | 0.6 | 2.2 | 0.7 |
| remove one of 10,000 | 16.0 | 17.7 | 0.9 | 2.5 | 0.7 |

It's written differently there: each label is a signal of its own. Here it's a plain list, where each key is looked at. What is left of the difference is that each row makes signals, effects
and listeners for its parts as it runs. That texts are bytes is only a small part of it.

What made it smaller and what didn't help:

- Names that can't see each other get the same short one, so functions look alike and compress better. A `format!` with only `{}` in it puts the texts together right there.
  What the browser does itself isn't brought along: reading an `f64`, comparing texts, adding to a list.
- What stops inside of `std`, as `v[9]` on a `Vec` that is shorter, no longer says which line of `std` that was. It says why, and the browser shows who called it. Arithmetic and `panic!` in the
  page itself still say their file and line.
- Tried and left out, because it gave too little for what it costs: texts of the browser instead of bytes, one listener for all clicks, sharing a text until someone changes it,
  and arithmetic that isn't checked.

## What isn't built

- **A component that never changes still has code in the browser**, which only finds its tags.
- **A page that begins on a server that is a program.** `--server` needs JavaScript there. A program would need variables that live as long as their component, and a way out of a
  calculation that waits. `--serve` makes one that gives out the page and does what it asks, and the page itself begins in the browser.
- `#[shared]` for a server that is JavaScript, or for a part of it that only some may see.
- `status`, `header` and `cookie` for how a page is answered, its title, `later` for a component whose code is loaded when it's needed, `..rest` to hand attributes on, and
  a write to one field of one row.
- What someone clicks before the script is there is lost. What they write is kept.
- A `<tr>` right inside of a `<table>` isn't found again, because a browser puts a `<tbody>` around it. Write the `<tbody>`. A component with a `<div>` can't be in a `<p>` for the same
  reason, and the page says so. In one piece it doesn't compile.
- An `<a>`, `<title>`, `<style>` or `<script>` that an `if` or a component puts into an `<svg>` is one of the page, unless another tag of a drawing is in it. Formulas in `<math>` have to be
  written in one piece.

Not part of it: forms, and keeping answers for later. Solid has those in packages of its own too.

**What surprises everyone once:** `get` right after `set` gives the old value, because a change lands as a whole.
