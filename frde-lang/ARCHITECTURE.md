# How the compiler is built, and where it's going

The plan for the compiler, worked out backwards from three things: clean layers that are each tested, data that
makes it fast by itself, and tests of whole programs in which every rule is checked. What is done has a ✓.

## The layers

Each is a library of its own. It can only name those that it says it uses, which the compiler itself enforces.
Each takes data in and gives data out, and keeps nothing for itself.

| layer | in | out | never |
|---|---|---|---|
| `base` | | numbers for names and things, places in the source, mistakes, memory, threads | knows what a name means, or how a program is written |
| `syntax` | text | a tree | knows what a name means |
| `names` | trees | tables of all that is declared, with full types | looks into a body |
| `form` | | types, and the steps of a body: their form and their text | works anything out |
| `types` | a body | the body with types, and for each use of a trait the **reason** that it's allowed | says how long something lasts |
| `steps` | a typed body | steps between blocks, and what is dropped where | |
| ✓ `lives` | steps and reasons | a list of rules about lifetimes, and whether they hold | looks for an impl, or works out a type |
| `ir` | | code for no machine yet: its form, its text, what is a mistake in it, and what it does | knows types of the language |
| `lower` | steps, for one set of types | `ir`, and bytes for constants | |
| `fast` | `ir` | `ir` that does the same in less time, and what is proven of it | knows where code came from |
| `x64`, `web` | `ir` | instructions | change what it does |
| `link` | instructions and bytes | a program | |
| `js` | steps, for one set of types | JavaScript, and the page that starts it | uses the bytes of what isn't a number, or knows what a page means |

`js` starts from the steps and not from `ir`, because a script is only short if it still has the objects and names that `ir` takes apart.
Tags become calls of `web` while they're read, in `src/tag.frde`, so nothing after that knows of them.
How pages work is in `WEB.md`.

## What went wrong until now, and what makes it impossible

| what happened | what stops it |
|---|---|
| A trait question was answered once by the types and again by the lifetimes, and not the same way | It's answered once. `lives` gets the reason, and has no way to ask |
| No answer counted as yes: nothing found, or too deep | An answer is `Proven` or `Refused`. There is no third |
| Something was decided before all was known | First all rules are collected, then they are solved. Nothing can be added while solving |
| A lifetime that stands for any was taken for one that is known | Each kind is a type of its own |
| Constants, and what impls promise, were forgotten in the checks | One list of all that has to be checked, made from the tables. A `match` without a rest, so that a new kind doesn't compile until it's looked at |
| A type that grew without end | One budget for each question, and running out is `Refused` |
| Arguments were read too late, after another one had changed them | What `steps` and `ir` do is written down as a small interpreter each, and random programs have to do the same in both |
| Numbers that ran into others (256 statics, address ranges) | Numbers of different things are different types |
| A test passed for the wrong reason | What is refused is written down with why |
| Another compiler was tested than the one that was approved | What is tested is a copy that nobody else writes to |

## Each layer is tested by itself

- **Its data can be checked.** Every form of data has `sound()`, which says what is broken in it. In tests it's called
  after each step, also after each step inside of `fast`.
- **It has a text form**, so that a test of `fast` starts with `ir` and not with a program.
- **Random input of its own**, made from a seed, that needs no other compiler:
  - `syntax`: broken text gives a mistake, and never a crash.
  - `types`: what is accepted with a type still open is accepted with that type filled in.
  - ✓ `lives`: a program that is accepted never uses what is gone. Each value in it notes when it goes away.
  - `fast`: the interpreter of `ir` says the same before and after each step.
  - `x64`, `web`: the instructions do what the interpreter says.
- **Rules can be taken out.** Each rule that keeps programs safe is taken out once, and a test has to notice. For `lives`,
  `./do language random rules` does that with those in `layers/lives/rules.txt`.

Whole programs then run through all of it with every check on: the test programs, the compiler itself and the system.

## Fast because of its data

Where the time goes when the compiler makes itself (one thread, 7.7 s; with all threads about 2 to 3 s):

| read | declarations | check | build | lower | make it fast | link |
|---|---|---|---|---|---|---|
| 0.13 | 0.06 | 0.34 | 0.75 | 0.73 | **4.99** | 0.82 |

30,773 functions are lowered, with 1.14 million steps, and 2,434 of them are left at the end. So:

1. **Never do what isn't needed.** Small functions are made fast once, and put in place as they are then.
2. **Lists instead of pointers.** A function is a few flat lists with numbers into each other. A step is a line in a table, so
   that a pass reads memory in order. Nothing is taken apart and allocated again between passes.
3. **Work on what changed.** Each pass says which blocks it touched, and the next ones only look there.
4. **Keep it for next time.** As a layer is data in and data out, the result for a function that didn't change can be used again.
   That only works because no layer keeps anything, and nobody sees what another thread is still working on.

## The order

Everything works and lands after each step. One layer at a time, from the back, because that's nearly apart already:

1. ✓ `base` and `ir` are libraries. `ir` says what is wrong in a function, and has an interpreter that says what it means.
2. ✓ `fast` is a library, and `./do language random` compares random functions before and after it. It took a third off the work of the whole compiler.
3. ✓ `form` and `lives` are libraries, and `./do language random lives` looks for holes with random programs. `types` hands out the reasons, each
   when it's needed first. It isn't a library of its own yet.
4. `x64`, `web` and `link`, tested against the interpreter. `./do language random` does that already for what is going to be `x64` and `web`.
5. `syntax`, `names`, `steps` and `lower`, until no global tables are left.
6. ✓ Results are kept between runs, at two places: what `lower` made of a body, as long as nothing outside of bodies changed (`front.frde`), and
   what `fast` and `x64` made of a function, as long as all that they could hear is the same (`keep.frde`). A full run gives the same, to the last byte.
