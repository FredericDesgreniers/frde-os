# Working on frde-infra

What checks, lands and runs several repos on one computer. It needs frde-lang and frde-db inside this folder or next to it. Read `README.md` first, and the contract at the top of the layer that you change.

- **Nothing here knows who uses it.** What is only about one project belongs to that project.
- `layers.toml` says which layer may use what. Changing it, or making a contract weaker, is the owner's decision.
- `rules.toml` lists the rules that matter most, each with the test that guards it. Keep the entry right when you change that code.
- New behaviour needs a test in its own layer.
- A comment is the last resort: first a type, a name or a test. One that is left starts with `// WHY: ` or `// SAFETY: `.
- Write for people, in simple words.

```sh
./do test              # all tests, or of one layer, or of one file
```

**To land a change, work in a repo that has this one inside it**, such as [frde-os](https://github.com/FredericDesgreniers/frde-os):
edit the files in its folder `frde-infra/`, then `./do commit <message>`, `./do review` and `./do land` there. That tries the change with what uses it, and moves `main` in both.
