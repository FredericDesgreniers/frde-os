# The frde-lang reference

What it takes and refuses, what its proofs mean, how it's tested and how it's built. For a first look, start with the
[README](README.md). `ARCHITECTURE.md` has the plan for the compiler itself.

- [The commands](#the-commands)
- [The language](#the-language)
- [In a web page](#in-a-web-page)
- [How it's tested](#how-its-tested)
- [What a proof says, and what it doesn't](#what-a-proof-says-and-what-it-doesnt)
- [How fast its programs are](#how-fast-its-programs-are)
- [How it compiles](#how-it-compiles)
- [What isn't frde-lang](#what-isnt-frde-lang)

## The commands

`frde --help` lists what the compiler takes. Here there is also:

```sh
./do install [folder]   # frde and its std, in ~/.local or a folder of your choice
./do compiler           # the compiler makes itself, to target/frde
./do release            # the compiler that others start from
./do test [layer]       # the tests of the libraries and tools, and ./do language those of the compiler
```

An installed `frde` finds its library in `lib/frde/std` of the folder that it was installed to, so install it again rather than move it.
`FRDE_STD=<path to lib.frde>` chooses another one.

What didn't change comes from the last time: what is made by hand, as with `./do compile` and `./do test`, keeps each function that was made, with its instructions, in
`~/.cache/frde-lang/kept`, so a large program takes about a quarter of the time after a small change. If only the inside of functions changed, only those are
checked, and of a library only if something uses them. Everything is checked again, but only what came out different is made fast again, if anything else changed: a new function, an
import, a comment between functions, or the inside of a function that runs while compiling, returns an `impl Trait` or declares something. The same goes for
every change to a program in which a macro declares an impl inside a function. The program is the same as a full one, to the last byte. `FRDE_KEEP=` makes
everything, as `./do check` and `./do land` do, and `FRDE_KEEP=<folder>` turns it on for `target/frde` itself.

Only those functions, constants and statics of a library, also of `std`, are looked at that the program uses, and what is in another function isn't
even parsed, only looked through for where it ends. So a mistake in one only shows once something uses it, or with `--all`. What `std` declares is only checked with `--all`,
or if an impl outside of it is a `Drop`, `Send`, `Sync` or `Unpin` for one of its types, but whether two impls clash is always checked. A
function that is only named, and never called, isn't used, and neither is one that only an element of a
list needs of which just the length is asked. The program itself is always looked at in full, and so is what a library asserts, and each
function that others can't do without: one that returns an `impl Trait`, or in which a macro could declare something. A macro could if it has or is
given a name that leads there, also if it doesn't call it. `--used <file>` writes down which functions a program uses, with a line for each (`unused.frde`).

`FRDE_TIMES=1` shows where the time goes.

Whoever wants to follow all of it live binds a datagram socket at `$XDG_RUNTIME_DIR/frde-listens`, or where `FRDE_LISTENS` says. The compiler and each program with tests look
once whether someone is there, and then send a line for each thing that they do, with tabs between its words. Several lines can come at once, up to 64 kB, and a word is cut after 600 bytes. The first is the number of the process:

| After that | When |
|---|---|
| `compiles <file> <folder>` | the compiler begins, in that folder |
| `did <what> <µs>` | a part is done: `read`, `declarations`, `check and build`, `lower`, `optimise`, `narrow`, `link`, ... |
| `slow <function> <µs>` | the program is made: up to 20 functions that took longest to optimise. A function is optimised twice, and each time counts from 1 ms on. It is the time that passed, so on a busy computer it is longer. What was kept from before takes no time |
| `tests <program> <folder> <how many>` | a program with tests begins |
| `begins <test>`, `passed <test> <µs>`, `failed <test> <µs>` | each test, of which up to 16 run at once |
| `ended ok <lost>`, `ended failed <lost>`, `ended refused <lost>` | the tests are over, or the program is made or refused, and how many lines were lost. Whatever is stopped or ends in another way says nothing |

Nothing depends on a listener. What it has no room for is kept, up to 64 kB, and comes with the next line. Only what doesn't fit there either is lost, and `ended` always fits and says how many lines that were. Only at the end does a program wait for it, for at most a hundredth of the time that it ran. A compile isn't measurably slower for it, and a test takes about 5 µs more.

### For a Mac

`frde` makes a program for the system that it runs on. `--mac` and `--linux` choose the other one, and either system makes both, the same to the last byte.

- It's for Apple's own processors and macOS 14.4 or later, and needs nothing of Apple's to be made: no Xcode, no linker and no `codesign`. The signature names nobody.
- A Mac only promises that its libraries stay as they are, and not its system calls. So `std/mac.frde` asks `libSystem` for what `std` asks Linux for, and is all that `std` has of the Mac.
- `#[link(name = "AppKit", kind = "framework")] extern "C" { … }` uses a library of the system. Each function in it is found by its name when the program starts. To
  a function that takes as many things as it's given, such as `open`, those come on the stack there, so fill the eight registers first.
- Loops run once around at a time, since there are no vectors of ARM yet.

### An app

`frde build --app Tasks.frde` makes `Tasks.app`, a Mac app with a window of its own, of a program that is also a page with `--js`. There is no browser in it and no
JavaScript: the tags, what follows from a signal, the styles, the letters and the drawing are all in the program, in `std/native`. `examples/app/Tasks.frde` is one.

- `css.frde` reads the styles, of the program and of each library that it names, `layout.frde` works out where everything is as a browser does, and `paint.frde`
  draws it into dots, with the letters that `font.frde` reads from the fonts of the styles and then from those of the system. Only what differs from before is drawn again.
- All that only a Mac does is in `window_on_a_mac.frde`: the window, mouse and keys, the clipboard and the menu. `view.frde` also knows where a Mac has its fonts, and what an app is made of there.
- It knows the part of CSS that our own libraries use: blocks, lines, flex, grid and tables, layers, what scrolls or sticks, rounded corners, shadows,
  straight gradients, transitions, `::before`, `::after` and media queries. What it doesn't know changes nothing. There are no pictures but `svg` with lines and shapes, no letters in color and no text from right to left.
- If the program has anything that is `#[server]` or `#[shared]`, there is a server behind it, and the app asks it the same things as a page does, in the same words (`native/server.frde`, and `WEB.md` for how to write one):
  - **In the app.** Without more words, the same program is also made as with `--serve`, without the page, and is in the app as `<name>-server`. Its `main` is the one under `#[cfg(server)]`, which ends with
    `Server::new(names).listens("127.0.0.1:8080")`. In an app it hears that app instead, through a socket in a folder that only who uses the app can open. It begins with the app's own folder around it, ends when the app
    does, however that ended, and begins again if it ended itself. Two never have the same folder: the second one waits 5 seconds for the first to end, and then gives up. An `eprintln!` of it is one of the app.
  - **Elsewhere.** `--app --asks https://example.org` leaves it out and asks the one there, which `--serve` made of the same program. `http://` is only for this computer, as `--asks http://localhost:8080`.
    With `https` the system's own library hides what is said, with TLS 1.3, and checks who answers as it does for a browser. The app refuses a server that doesn't agree on a key that is safe from a quantum computer
    (X25519MLKEM768), before it has said anything to it (`native/hidden_on_a_mac.frde`). That takes macOS 26 and a server, or what stands before it, that knows it. An app for Linux can't hide what it says yet, and isn't made with `https`.
  - Nobody signs in yet: an app has no passkeys and keeps no cookies. So a server that a whole house or the internet can reach has to let in by something else, or nobody.
  - Why a server can't be reached is on the app's stderr, and the page says that it's so after 3 seconds. What someone does meanwhile is tried once, for ten seconds at each address of the server, and never again later. One that answers then has 20 seconds to agree on a key, and is given up after 5 minutes without a word. All that time the window goes on, and a change that may have arrived is never sent again.
  - `examples/app/Groceries.frde` is a list that is in the app, on a server for several apps, or a page in a browser, all from one file. `examples/Stock.frde` of frde-db has
    that whole database in its server and shows what is in it, live, and what it was before. `./do app <file>` makes an app with each layer that it names.
- What isn't right as a page isn't right as an app either, as waiting outside of what is `async`, or with a lock in hand. But an app can have threads and files, and the
  rest of what a program has. Only the thread that began the page can touch it, and any other one that tries ends the program.
- Whatever has to stop before its end, because something isn't there yet or failed, never goes on, and no `drop` of it runs. What could still reach what it had is taken care of,
  and `attacks.frde` has a case for each:
  - What it locked or borrowed is given back, as in a page (`holds`). In a page such a guard can also be put away, as in a cell, a box or a list, forgotten, or be what something
    `async` gives. An app that does so doesn't compile, because it could still be used after it was given back. That
    also refuses a few that would be fine, such as `for g in [a.borrow(), b.borrow()]`.
  - The threads of a `thread::scope` in it end first, and the window waits for them (`left`). One that waits for something that only the stopped part could send never ends.
  - A variable that is lent for good isn't on its stack, as in a page, nor one that who never returns lent to who called it (`lends`).
  - A list or a map that it was sorting or thinning out is as it was before, because nothing in it changes until all answers are known (`sorts`, `changes`). What was
    already on its way out of one is lost, though what stays is whole: what `drain`, the `extract_if` of a `BTreeMap` or the `append` of one had taken. A `BinaryHeap` whose
    things can't be compared to the end may lose the one in hand, and give the others in another order.
  - A `drop` of yours that would have to stop ends the app, because half of what it drops is gone by then (`drops`).
  - `unsafe` code of your own isn't right in an app if it counts on a `drop` at the end of a function that can stop.
- A link to another page, a letter or a phone goes to the system. Any other kind of address does nothing, because the system would open a program too.
- What a page asks its window to remember is in a file for each name, in `Library/Application Support/app.frde.<app>` of who uses it, or `.local/share` there on Linux.
- What a page no longer uses is given back, without anyone looking for it (`std/native/home.frde`). What a part, a handler or something `async` makes belongs to it and goes with it, and what goes from one to another
  knows how many hold it. The compiler says of each type whether it can lead to something else that a page made. So nothing ever goes through all that is there. It happens once the page is still, and takes as long as what goes.
  - Only what nobody can have kept is given back. Whatever a page shares without telling anyone goes through an `UnsafeCell`, as in a `Cell`, a `Mutex`, a channel or a static, so that is where the app sees it. Whoever runs then, and all that
    they made or read, stays for as long as the part that has the cell. If nobody knows how long that is, as with one in an `Rc`, in a static or of a part that isn't around whoever runs, it stays for good. So does what a thread of yours is given.
    A signal instead of a cell keeps nothing, and numbers and texts of their own can be anywhere.
  - While a change waits for an answer nothing is given back, and what was being worked out when it had to stop for an answer or a failure is lost, which is mostly nothing.
  - A list of things with signals of their own in them keeps what each change to it made, for as long as the list is there.
  - A `drop` of yours runs some time after nobody can reach its value any more. If what it's for leads to something else of the page, it never runs, as in a browser, and all around it stays. Once such a value becomes a `dyn`, nothing of the page
    goes any more. Nor does it if comparing two values, or asking for a key, changes something that leads to the page.
  - `unsafe` code of a page can't keep a pointer to what the page made.
- A server can say 256 MB at once at most. More counts as no answer, because an app that believed any length would take all the memory there is.
- With `--linux` it has no window, and each app can be told what to do with `--script`, line by line: `size 800 600 2 dark` first, then `press x y`, `twice x y`, `down x y`, `move x y`, `up x y`, `write`, `key`, `scroll x y by`,
  `wait ms`, which ends early if nothing more would happen, `where`, `says`, `html`, `picture file.png`, `things`, which says how much of what the page made is there, and `mistakes`, after which whoever uses what is gone finds nothing that makes sense. `tests/web/app.mjs` does the same things there and in Chrome, and compares where everything is, to within one dot. `attacks_app.mjs` has one that tries to go where it may not, and `asks_app.mjs` a server that lies.

## The language

It's Rust's language: ownership, borrowing, traits, generics, closures, pattern matching, `macro_rules!`,
`const fn`, `unsafe`. The compiler also reads `.rs` files, with the rules of edition 2021, and so it uses some
libraries of others. Next to `name.rs`, a file `name.frde` goes first.

What is different:

- What the last expression of a block works with goes away before the variables of that block, as in Rust since 2024. What an `if let` looks at is still
  there in its `else`, as in Rust before that.
- **Contracts.** `requires` is what a function asks of its callers, `ensures |r|` what it promises about its
  result, and `invariant` what is so before every round of a loop. In a promise, `old(x)` is what `x` was
  before. They are always looked at, unless they are proven.
- **`prove fn`** has to be shown to never fail, together with everything it calls.
- Any function can run while compiling, not only a `const fn`. A constant outside of an `impl` or a trait that is called `_` or
  is a `()` always does, also if nobody uses it, so `const _: () = assert!(..);` stops a wrong build.
- A trait can be implemented for any type, anywhere. Two that overlap are refused, as the compiler sees the whole program.
- There are no lifetimes to write where only one answer is possible, also in `impl Trait for Type<'_>`.
- A few right programs are refused, because the compiler looks less far than Rust: a closure in a table of a `let`, whose two
  parameters share a lifetime (name its type in a struct), `&` to a constant that could have a `Cell` in it but doesn't, and
  `Send` for types that lead to each other through an `Arc` in a `Mutex`.
- For lifetimes, a few more that Rust takes are refused: a list of `fn` pointers for one lifetime that gets one for any, and an impl of
  `Send`, `Copy` or `Drop` that asks for a trait that its type doesn't ask for.
- Also refused, though Rust takes it: calling a closure that changes something right where it is in a list (`v[0]()`, but a `Box<dyn FnMut()>` is fine there, and so is
  `for f in &mut v { f() }`), giving away the rest of an array (`let [a, rest @ ..] = array`, but not of `&array`), and a `Box<dyn B>` as a `Box<dyn A>`.
- A number that has to be known when it's compiled, such as the length of an array, a `{ .. }` for a `const N: usize` or the value of an enum's variant, can't have an
  `impl`, `trait`, `derive`, `mod`, `use` or `macro_rules` in it, nor a macro that could make an `impl`. This also goes for what `cfg` leaves out of it.
- A macro that is called in a function can make an `impl`, but not bring in a file with `mod x;`. If two functions both make one that way, or make a function
  that does, and one of them can't do without the other's, the other has to come first.
  A function that a macro makes can call a macro that makes another, up to 500 in each other. Rust stops at 128.
- What is behind an `impl Trait` that a function returns is only `Send` or `Sync` for others if it says so: `impl Display + Send`. Rust looks at the type behind it.
- Where a trait's function returns an `impl Trait`, its caller only knows what the trait says of it, also if the impl names the type. Rust shows
  that type to whoever calls it for a type that is known.
- A type is refused if it takes more than 2000 steps, from each type to one that is in it or behind its `impl Trait`, until nothing is left. Rust stops much earlier.
- A function, constant or type of your own that is needed for more than 2000 different types or numbers is refused (each closure is a type), since that is nearly always one
  that leads to itself without an end. Rust has no such limit, but stops where one leads to the next over 128 times.
- What a type of a trait asks for (`type I<'a> where Self: 'a`) is counted on in a `for<'a>`, so `for_each` of an iterator that lends works
  without `Self: 'static`, which Rust wants. It's shown where a real lifetime is put in. The same goes for all that a type
  needs to exist, as in `for<'a> &'a C: IntoIterator`. Refused is only an impl that spells such a type out in a `dyn FnMut(..)` or `fn(..)` for any
  lifetimes: write `Self::I<'_>` there, as the trait does. And a struct that keeps one, `struct Q<'a, T: L>(T::I<'a>)`, has to say `T: 'a`, as in
  Rust. And what follows from a trait `for<'a>` is known for the same
  lifetimes as that, which Rust forgets.
- `F: 'static` is about what `F` returns too, not only about what it holds. So `fn f<T>(g: impl Fn() -> T + 'static)` needs a `T: 'static` where something
  asks that of `g`, which Rust forgets. It's not about what a trait gives for something else: `P: Parser<'i> + 'static` says nothing of `'i`. And if all that is `Fn(&'i str) -> O` is a `P<'i, O = O>`, then `|i: &'i str| i` can't be given back as an `impl P<'i, O = &'i str> + 'static`, only as an `impl Fn(&'i str) -> &'i str + 'static`. And a lifetime of a `for<'a>` in what is returned has to be in what is taken: `for<'a> Fn() -> &'a str` is refused, as in Rust, also for `fn`.
- A type that gets bigger each time it's in itself (`struct S<T>(T, Option<Box<S<(T, T)>>>)`) is refused where it's used.
- A lifetime that is written inside a body is a promise, as in Rust, so `let x: &'static str = &s` is refused. What isn't written, or is `'_`, is
  worked out. In three places it isn't looked at. That is safe, as the lifetimes there are worked out too: a function that is kept in a variable
  first (`let g = id::<&'static str>; g(s)`), a lifetime that a function is given by its name without a call (`map(id::<'static>)`), and one in the
  path of a pattern (`let W::<'static>(x) = w`).
- There are no procedural macros. `derive` knows the usual traits, and frde_os's JSON is built in.
- A panic ends the program. Nothing is unwound, so there is no `catch_unwind`. After `std::thread::a_panic_ends_only_its_thread()`, which a server that `--serve` makes calls by itself, it ends only the
  thread that it happened on, and `join` gives an `Err`. The first thread, one that holds a lock or is in a `thread::scope`, and a program with a panic hook still end all of it. What a thread that panicked had is never given back,
  such as open files. So whoever waits for a message that only that one could send waits forever.

## In a web page

`--web` makes WebAssembly that needs no other program to optimise it, and `--node` the same for a program or tests that
`node.mjs` runs. With `--room 256`, the browser never lets the program have more than 256 MB of memory. Addresses still have 64 bits, so that everything is laid out as elsewhere, and are cut to 32 where they are
used. `std/page.frde` has the little that takes the place of Linux. Between a program and the page go only `i32`, `u32`, `usize`, `f32`, `f64` and addresses, and one that is too long stops the program. `./do language webassembly` runs the test programs that way.
A program that makes a `RandomState`, as a `HashMap` or `HashSet` without a hasher of its own does, imports `page.fill_with_random`, or `node.fill_with_random` with `--node`, which gets an address and a number of bytes: `(at, n) => void crypto.getRandomValues(new Uint8Array(memory.buffer, at, n))`.
It's asked once. No other program has that import.

A page can show something before all of its program is there:

- `--tells` makes a program that notes each block of each function that runs. The section `blocks` has a line for each function, with how many
  blocks it has and its name, and from the address in the exported `ran` on there is a byte for each block of each function in this order.
- `--first list` makes two files, the second with `.rest` behind its name. The list has a line for each function that belongs in the first:
  its number, a space, and its blocks with commas in between. What those blocks can reach in the data is there too. Everything else is in the second.
- When the first needs the second, it calls `rest.wait`, as often as it takes. The page then makes an instance of the second, once, with the
  exports of the first as `first` and the page's own functions as in the first. After that there is no difference, and both are about as
  fast as one. A list that leaves out something is no mistake: only the page waits earlier.
- `crates/web/tests/first.mjs` makes such a list from visits that it plays, and `./do page` puts all of this together.

## As JavaScript, and tags

`--js` makes a script instead. It's made of the same steps as the other programs, right before they become instructions, in `src/js.frde`. What a value
looks like there is in `src/js/shape.frde`, how the steps become lines in `src/js/tidy.frde`, and what every script shares in `src/js/run.js`.

- A number of up to 32 bits is a JavaScript number, and a larger one becomes a `BigInt` only where it's past 2^53. Everything still stops when it
  overflows, or when an index is too large. If two mistakes could stop it, which one it says can be another one than on Linux.
- Memory isn't made of bytes there. So looking at the bytes of what isn't a number is refused while compiling, and so are threads, files and
  functions of other languages, but for those in `run.js`. How deep a function can call itself is up to the browser, and that is less than on Linux.
- Taking what is behind a pointer with `ptr::read` gives the thing itself there, and no second one with the same bytes. A `Cell` is a thing of its own, so
  a pointer to many values can't become one to many cells, as `as_slice_of_cells` wants, and that is refused too. `Cell::from_mut` of one value works.
- Nothing is given back by hand, because the browser does that. A `drop` that someone wrote still runs.

A program can have tags in it, as `examples/web/card.frde` has. Then a page is made next to the script, and what is in the `.css` with the name of the
program comes along.

- Text is in quotes, and what is in braces is a value: `<p>"Hello " {name}</p>`. What calls something in there, as in `{count.get()}`, runs again when a
  signal that it asked changes. What calls nothing stays what it was.
- `on:click={|| ..}` is what happens, or `|e|` to also see the `Event`. `class:big={yes}` and `style:width={..}` set one class or style, and any other
  name is an attribute, which is there or not if it's given a `bool`.
- To drag something, `e.hold()` when the pointer goes down, so that it hears of every move until it's let go. `e.x()` is where that is in it, `e.left()` where it is
  itself in what it's placed in, and `e.room()` how wide that is. What only this browser has to know, `window::remember(name, what)` and `window::remembered(name)` keep,
  and a browser may forget it at any time.
- `{if a { <b/> } else { "text" }}` makes the inside again only when it's another way. `{for x in list { <li/> }}` keeps the row of each `#[key]`, moves it, and
  gives it a `Live` of what is in it. Anything else that can be gone through also works, and is compared as a whole. Each way or row is one tag, one text, or one value.
- A tag with a capital is a function that is given each thing by its name. What it takes as `Live<T>` can change, and what it takes as `T` is given once. What is between
  its two tags is its `children`.
- `web` has `signal`, `memo`, `effect`, `ask`, `hear`, `action`, `Loading`, `Failed`, `Together`, `Context` and `Elsewhere`. `WEB.md` says how they work together.
- A calculation can only read. If it holds a `Set` or an `Action`, it doesn't compile.
- What a tag uses of a function is still there after the function returned, also without `move`. But it's lent forever, so nobody can change it, give it
  away or drop it any more. What handlers change goes into a `Cell`, and something with a `drop` of its own, as an `Rc`, is moved or cloned into what uses it.
- What is put on a page is only ever text there, so nobody can write tags into it. What would be more than text there, as `srcdoc`, `onclick`, a whole `style` or
  what is in a `<script>`, can't be a value, and an address that is a program is left out.

`--server` makes a page that begins on a server: `<name>.server.js` for the server, and `<name>.js` and `.css` for the browser. `node serve.mjs <name>.server.js 8000` serves
it at this computer only, and only as `127.0.0.1` or `localhost`. A `#[server] async fn` runs there, and is a request where the browser calls it. It gives a `Result` whose mistake can be made from a `String`, and
what it takes and gives derives `Crosses`. Anyone can send it anything of those types, so it has to decide itself what is allowed.

`--serve` makes a program for Linux that has the page in it, answers its `#[server]` functions itself and needs no Node. [WEB.md](WEB.md) has how that is written.

`./do language javascript` runs the test programs in Node, random programs against what the pages run on, some pages in Chrome, the same ones begun on a server, some as apps next to Chrome, and what must not compile.

## How it's tested

`./do check` runs all of these but `random rules`, `doubt` and `sound`, and all tests of the system, which frde-lang compiles.

| `./do language ...` | what it does |
|---|---|
| `programs`, `webassembly` | run programs and compare what they say with what is written next to them, on Linux and as WebAssembly. Those in `.rs` are for the rules of Rust |
| `split` | the same as `webassembly`, with each program in two files. What is in the first is chosen by chance, also inside functions |
| `programs` | also installs `frde`, and runs the examples with it |
| `javascript` | the same programs as JavaScript, and web pages in Chrome, also begun on a server, and as apps. `SEED=<n>` tries other random programs of values that wait |
| `proofs` | contracts and proofs |
| `wrong` | small programs, most of them wrong, that have to be refused or accepted as rustc does. Two holes of rustc are closed here: lifetimes of a function pointer that can't exist, and something borrowed that is taken to last forever because the closure that could return such a thing does |
| `broken` | broken functions have to be refused |
| `random` | random functions and programs have to do the same after they are made fast, also as WebAssembly and as instructions of this processor, by comparing with the interpreter of `layers/ir`. First, that each rule in `layers/lives/rules.txt` is still in the code once |
| `random lives` | random programs, of which none that is accepted may look at something that is gone |
| `random rules` | takes out the rules for lifetimes one at a time, and a test has to notice |
| `again` | the compiler makes itself again, the same to the last byte, whoever listens hears what it and its tests do, and a program that changes step by step is the same with what was kept. What is wrong in a library only counts if something uses it. A released compiler that isn't the right one never runs |
| `doubt` | compiles the test programs with a compiler that keeps every check that was proven, and stops when one fails after all |
| `sound` | compiles them with one that looks over the program after each step, and that every value is where the machine code expects it. Both end by saying how to build something larger with that compiler |

- The files with small programs have a line above each. `//# name` has to compile and work, `//# name more` too, although Rust refuses it, and `//# right-name` also says
  what is in `wrong/right.out`. `//# name stops what` has to stop with these words. `//# name refused what` may not compile, and has to say this, and
  `//# name web what` not for a web page. In `keep.frde`, a line that starts with `//3 ` is only there from the third step on, and one that ends with `//-3` only until then.
- `./do language random [lives] 500 7` makes 500 programs, from the seed 7 on.
- `webassembly` leaves out what needs files, other programs or threads. `javascript` also leaves out what looks at the bytes of what isn't a number, or calls itself deeper than JavaScript lets it.
- What makes functions fast counts with the same functions of `simple.frde` as the interpreter, so a sum that is wrong in there shows in `programs` instead of `random`.
- `./do compiler` has a released compiler make the new one, and that one makes itself. It downloads the release once, keeps it in `~/.cache/frde-lang`,
  and refuses one that doesn't have the SHA-256 that `./do` names. So every check also shows that a new computer can build the compiler, without Rust.
- `tools/` has all of that. It uses nothing but `std`, so it also runs on a Mac, and tests what the compiler makes for one. `./do test` runs the system's own tests, and only on Linux.
- **A new release.** The compiler's own source can only use what the release understands. To use something new in it, first land a compiler that
  understands that. Then run `./do release` on `main`, which makes the same bytes on every computer, put the three files on GitHub as `compiler-<next number>`,
  and name that and their sums in `./do`. One of the files has the `std` of that release, for the system's own tools. Releases stay online, because old commits need theirs.
- A program with tests takes parts of their names, or with `--exact` whole ones. `--list` only names them, `--one` runs them one after the
  other, `--at-once=32` that many side by side instead of 16, and `--marks=folder` keeps which functions each of them enters, if the
  compiler was asked for that too. It takes the other words that rustc's tests take and ignores them, and ends as they do.
- A crate that says `#![forbid(unsafe_code)]` has none, except for what macros of other crates write.
- No hole in the check of lifetimes that we know of is open, but reviews found some in rare code. The compiler itself isn't proven.

## What a proof says, and what it doesn't

A `prove fn` never panics, overflows, goes out of bounds or breaks a contract, whatever it's given that it
asked for. It can still run out of memory or stack, or go on forever. Whether the contract says what you
meant is up to you. In `unsafe` code, it says nothing about whether a pointer leads somewhere. As in Rust, nobody may go on from
`ptr::null()` or `ptr::dangling()` to something that is there.

A program's own functions don't need contracts for this. `--proven <file>` names those that matter most, and it only builds if they're still proven.
`frde check --sure` shows the rest: every place that can still fail, in the libraries too, which functions never can, and why the others aren't on that list.

The prover knows sums, comparisons, constant factors, powers of two, lengths and what tests on the way there say. At the end it
looks at the whole program: what is ever put into a field, given to a function or returned by one is all that can come out
of there again, so a field that only ever holds 0 to 3 needs no check where it's used. It takes two things for granted:

- A number of 64 bits that starts at 2^62 or less and only grows by up to 8 at a time never passes 2^62 by half. That would take a processor years of doing
  nothing else.
- `unsafe` code only writes to the fields of a type by their name or as a whole, unless the program lets go of that
  type somewhere: it says how it's laid out (`repr(C)`), it's turned from or into another type, a number or bytes, so is
  a function or a `dyn` that takes or returns it, `&raw` gives the address of a part of it, or it's given to a function
  that isn't compiled with it. Then those fields can be anything, and so can what is behind the
  addresses in that type. What is in an `UnsafeCell`, such as in a `Cell` or a `Mutex`, always can.

It doesn't know about all elements of a list at once ("it's sorted"), and refuses what calls through a pointer or
something from outside. Contracts can't be written on the functions of a trait yet.

## How fast its programs are

Next to rustc with the settings of the kernel, on the same Linux computer (2026-12-29): whole pieces of the system's
work take about 5% longer, and what the app language does about 2% longer. frde-lang looks for every overflow, and rustc doesn't
there; with that it's 2% slower itself. Since then the code got faster (2026-12-31): the compiler, as a program, takes 8% more cycles than
from `rustc -O`, where it was 21%, and twenty small programs take 9% fewer on average, between 0.4 and 1.3 times as many.
Numbers taken while other work runs on the machine differ by a few percent each time. `./do profile` shows where a program spends its time.

## How it compiles

Everything is read and compiled at once, on all processors. What can be kept from the last time are the steps after `lower` (`front.frde`, with
`pieces.frde` to see which bodies changed and `noted.frde` for what they leave for others), and after them the fast steps and instructions (`keep.frde`).

```text
lex, parse     words to a tree, and contracts to code
defs, check    names, types, traits
build          steps with places (MIR)
own            who owns what, and what is given away
layers/lives   how long each thing lasts: first all rules, then whether they hold. tables.frde tells it what is declared, and why
               a type has a trait
lower          values (SSA), one version for each set of types. run.frde runs them while compiling
opt, loops     inlining, values out of memory, loops. prove.frde takes out checks that can't fail
whole, spans   between what each number in the whole program is. said.frde has the names of the fields
lanes          several times around a loop at once, where it goes through rows of numbers. Not on a web page
moved, carry   values are made where they end up, and sums in a loop go on from the last time around
whose, recall  who else can know of an address, and what doesn't have to be read again
frames, merge  only the ways through a function that need room on the stack make it, and blocks that are the same become one
regs, asm      registers and x86-64 machine code. arm.frde makes that of ARM from the same plan
link           an ELF or EFI file, or with macho.frde one for a Mac, which it signs
```

The standard library in `std/` is written in frde-lang.

## What isn't frde-lang

What isn't compiled by it is the cryptography
(`crates/vault`: rustls and RustCrypto). That was made and tested to take the same time whatever the secret is, by people
who know how, and that depends on the compiler.
It's linked into the kernel as finished machine code, in the versions that the project's `Cargo.lock` names, which
`./do check` looks over for known holes. All of the unsafe border to it is in `crates/vault/src/lib.frde`.

The other end of the simulated network (`crates/far`) is other people's code too, partly C, because a test against ourselves says little.
For the tests it's a program of its own.
