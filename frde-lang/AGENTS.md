# Working on frde-lang

A language in the family of Rust, and its compiler, which makes itself. Read `README.md` first, and the contract at the top of the layer that you change.

- **Nothing here knows who uses it.** What is only about one project belongs to that project.
- `layers.toml` says which layer may use what. Changing it, or making a contract weaker, is the owner's decision.
- `rules.toml` lists the rules that matter most, each with the test that guards it. Keep the entry right when you change that code.
- New behaviour needs a test in its own layer.
- A comment is the last resort: first a type, a name or a test. One that is left starts with `// WHY: ` or `// SAFETY: `.
- Write for people, in simple words.

```sh
./do test              # the tests of the layers
./do language          # the compiler's own tests, or one of them by name
./do compiler          # the compiler makes itself
./do install           # puts it in ~/.local
```

**To land a change, work in a repo that has this one inside it**, such as [frde-os](https://github.com/FredericDesgreniers/frde-os):
edit the files in its folder `frde-lang/`, then `./do commit <message>`, `./do review` and `./do land` there. That tries the change with what uses it, and moves `main` in both.
