# Pages, designed from the ground up

How frde-lang makes web pages: what is fundamental, what the compiler takes over, and in which order it's built.
It has all that [Solid 2.0](https://github.com/solidjs/solid/tree/main/documentation/solid-2.0) is made of: only what changed runs again,
waiting is part of every value, and a page can start on the server. **Most of this isn't built yet.** The last section says what is.

## What it comes down to

A page is a calculation from things that change over time. Everything else follows from four rules:

1. **A calculation only reads.** So it can run at any time, run again, stop halfway, or run on another computer.
2. **A change lands as a whole.** Nobody ever sees a part of it, or something old next to something new.
3. **A value that isn't there yet stops who reads it.** So no value is ever "maybe loading", and nobody has to check.
4. **Everything belongs to something.** When a part of the page goes, all that it started goes with it.

Solid has the same four, but JavaScript can't hold anyone to them, so it warns while you develop. We own the language, so most mistakes don't compile.

## How it looks

```rust
#[derive(Clone, PartialEq, Json)]
struct Entry { #[key] branch: String, done: u32, total: u32 }

#[server]
async fn queue_of(team: String) -> Result<Vec<Entry>, Wrong> { .. }
#[server]
async fn leave(branch: String) -> Result<(), Wrong> { .. }

fn Queue(team: Live<String>) -> Html {
    let entries = ask(|| team.get(), queue_of);
    let drop_it = action(async |act, branch: String| {
        act.guess(entries, |all| all.retain(|e| e.branch != branch));
        leave(branch).await?;
        act.ask_again(entries).await
    });
    <Failed instead={|why| <p>{why}</p>}>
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

If one more test of one branch is done, exactly one text on the page changes. If the team changes, the old list stays, marked as old, until the new one is
there. A dropped row is gone at once, and comes back if the server refuses. The first page arrives with the rows in it.

## The parts

Each only knows the ones above it, and each is tested without the ones below.

| | owns | never |
|---|---|---|
| `graph` | values, calculations, who asked what, and who belongs to whom | knows about time, a page or a network |
| `time` | changes that wait, guesses, failures, and when something lands | knows what a page is |
| `data` | the fields and rows of a value, by key | decides when something lands |
| `page` | tags, components, `Loading`, `Failed`, `Together` | touches a page itself: it asks one of the two below |
| `browser` | the page in a browser, and taking over one that came from a server | calculates |
| `server` | the page as text, sent while it's made, and calls from the browser | trusts what a browser sends |

`graph` and `time` are plain programs. So they run natively in tests, in a few seconds, with random changes against a version that works everything out from scratch.

### `graph`

```rust
let (count, set_count) = signal(1);        // Live<u32>, Set<u32>
let double = memo(|| count.get() * 2);     // Live<u32>
effect(|| count.get(), |n| println!("{n}")); // the first part reads, the second acts
```

- `Live<T>` can only be read and `Set<T>` can only write. **A calculation that holds a `Set` doesn't compile**, and neither does a `Set` that everyone can reach.
  It works like `Send`: the compiler looks at what a closure holds, through all it's made of.
- A change marks what depends on it, and a value is worked out when someone reads it. So a value is never old, and what nobody reads costs nothing.
- If a calculation comes to an equal value, nothing after it runs.
- What a component gets as `Live<T>` stays live: `<Row n={count.get() + 1} />` becomes a calculation. What it gets as `T` is given once, and
  giving it something that changes doesn't compile.
- `on_gone(|| ..)` is for what has to be given back, such as a timer.

### `time`

- What is written in one go lands together. Until then `get` says what the page shows. `settle()` lands it now.
- **`ask(question, answer)`** is a value from elsewhere. The first part is a calculation, and the second is `async` and gets what the first came to.
- A change that makes something on the page wait is held back as a whole, until the answer is there. Other changes go ahead. If two change the same thing, they become one.
- What waits for the first time shows the nearest `Loading` instead, and the change doesn't wait for it.
- Asking the same question again is quiet. `is_changing()` is only true when the question is another one, or when an action says so.
- `newest(x)` reads ahead of what is held back, as for a tab that has to look pressed at once.
- An answer to a question that isn't asked any more is thrown away, and its request is stopped.
- An answer can come in pieces, as from a socket. Each piece lands as a change.
- An error goes to the nearest `Failed`, which can try again. All else goes on.
- In an `action`, `act.guess` shows what will probably come, and is gone when the action ends. `act.until(|| ..)` waits for something to become true, without seeing guesses.

### `data`

What you keep is ordinary structs and lists. There is no second kind of value, as a store is in Solid.

- A field of a `Live<Entry>` is a `Live` of its own: `entry.done` is a `Live<u32>`. The compiler knows all fields, so this needs no proxies.
- `set_entries.at(3).done.set(5)` tells only who reads that field. `set_entries.update(|all| ..)` and a new list from a server
  can change anything, so there what is being read is compared.
- Rows stay by their `#[key]`: they move, and what is typed in them stays.
- `chosen.is(id)` in a thousand rows runs in two of them when another one is chosen.

### `page`

`if`, `match` and `for` are the ones of the language. `Loading`, `Failed` and `Together`, which decides the order in which several `Loading` appear, are components.
There is `context` for what everything inside of a component can use, `elsewhere` for a dialog that is drawn at the end of the page, `with_node` for what
needs the tag itself, `later` for a component whose code is loaded when it's needed, and `..rest` to hand attributes on.

A variable of a component **lives as long as the component**, not until its function returns. That is what everyone expects, and today it's only true because JavaScript
never takes memory back. As a rule of the language it's also true on a server, and it's checked.

### `server`

- **The same program makes both.** Tags become text on the server and templates in the browser. All that touches a page already goes through about twenty functions.
- The page is sent as soon as its first part is known. Where something waits, its `Loading` goes first, and the rest follows in the same answer.
- **Taking over** a page runs its components once, with what the server had been told, and finds the tags instead of making them. Only the questions of an `ask` run, and not
  the requests. Solid has to put a false `fetch` in place for that moment, because there the two are one function.
- `#[server]` is a function that the browser calls and the server runs. What a browser sends is checked against the types before it runs.
- **What only the server may know can't get into the script.** The compiler has the whole program, so if anything in the page reaches a file, a key or a `#[server]` body, it
  doesn't compile, and says by which way.
- `status`, `header` and `cookie` say how a page is answered, until its first part is sent. Errors reach the browser without their details.

## What the language takes over

| Solid | here |
|---|---|
| warns of a write in a calculation | doesn't compile, because of `Set` |
| warns of a read that isn't live, or props taken apart | doesn't compile, or is live, by the type of the parameter |
| stores are proxies, which are another kind of value | fields of a `Live` |
| actions are generators, because `await` forgets what it belongs to | plain `await`, because the compiler puts that back |
| warns of a read after `await` that nobody sees | the answer of an `ask` is given all that it needs, and can't hold a `Live` |
| waiting is an exception, which a `try` can swallow | the language has no `try` that could |
| a false `fetch` and `Promise` while taking over | a question and its answer are apart |
| `"use server"`, and care | `#[server]`, and the compiler looks at what the page can reach |

## What the compiler has to learn

| | for | how hard |
|---|---|---|
| a trait like `Send`, for calculations | `Set` | small: `Send` does it already |
| `entry.done` on a `Live` | `data` | small to middle |
| who can reach what, with the way there | `T` or `Live`, and `#[server]` | middle: it already collects all that a program uses. What is behind a `dyn` counts as reached |
| variables that live as long as the component | `page` | middle to hard: the lifetime checker has to know it too |
| `async` and `await` | `ask`, `action` | small in JavaScript, which has them. Hard natively |
| leaving a calculation that waits | `time` | small in JavaScript, with an exception that only the graph catches. Natively each call that can wait needs a way out |

So **the server runs as JavaScript first**, in Node or at Cloudflare. A native server needs the last three, and nothing else changes for it.

## In which order

Each step works and is tested by itself, and could be the last one.

1. **`graph` and `data`**, instead of what `std/web.frde` has now. *Done when* random changes always give what working it out from scratch gives, natively and in
   Chrome, and the four mistakes below are tests.
2. **`time`, with `ask`, `Loading` and `Failed`.** *Done when* every order in which answers can come ends at the same page, and nothing between is a mix.
   Then the landing queue of the dashboard is the first real page.
3. **`action`, guesses, and the rest of `page`.**
4. **The page from a server**: text, sending in parts, taking over. *Done when* every test page is the same from a server as in the browser, and taking over changes nothing in it.
5. **`#[server]`**, and what the page can't reach. *Done when* a test that plays the enemy sends everything wrong that it can.
6. **Without what isn't needed**: a component that never changes and is never made again needs no code in the browser.
7. **A native server.**

Not part of it: finding the page for an address, forms, and keeping answers for later. Solid has those in packages of its own too. They are built on this.

## What could go wrong

- **Step 2 is the hard one.** Which changes are held back together is where Solid spent years. So the rules above are written first as the slow and simple version, and the
  fast one has to agree with it. If a rule can't be said simply, we leave it out.
- **Size.** The script of the card is 11 kB compressed, mostly from writing numbers and errors as text. Each step has a test with a limit, and that text is the first to go.
- **`get` right after `set` gives the old value.** It surprises everyone once. Otherwise a click can read a new list with an old length.
- **Two handles for one value** is more to write than `count.set(..)`. It's what makes rule 1 a type.

## Where it is

Built: JavaScript from any program, tags, components, `if` and `for`, and signals without the rules above. These four go wrong in it, and step 1 is there to fix them:

- A value that depends on another through two steps can be read before it's up to date, which stopped a correct program.
- If one part of the page fails, others miss that change.
- A row is made again when something in it changes, and what was typed in it is lost.
- `<Shown n={count.get()} />` stays what it was, and nothing says so.

Tried: the trick of `Send` refuses a write in a closure, behind a `dyn`, and in a `static`. A graph as in step 1, with values that wait, agreed with
working it out from scratch in 19 200 reads of 60 random graphs, natively and in Node.
