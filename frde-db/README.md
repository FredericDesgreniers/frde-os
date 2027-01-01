# frde-db

**The database that remembers.**

Most databases know what's true now. frde-db also knows what was true last Monday, and what you *believed* was true last Monday before someone corrected it.

Nothing is overwritten. A change adds a fact, a correction adds another, and you can ask about any moment.

## What that looks like

### Correct the past without losing it

On Monday, Ann books a trade at 101. On Wednesday, Ben sees that it should have been 110.

```rust
// Monday
ann.commit(b"", b"", &[], &[Write::from_now_on(b"trade/7", PRICE, MONDAY, Value::Int(101))])?;
let report = ann.now();

// Wednesday
ben.commit(b"", b"", &[], &[Write::from_now_on(b"trade/7", PRICE, MONDAY, Value::Int(110))])?;
let today = ben.now();

// What was Monday's price?
ben.get(b"trade/7", PRICE, At { valid: MONDAY, known: today.known }, number)?;   // 110

// And what did Monday's report say?
ben.get(b"trade/7", PRICE, At { valid: MONDAY, known: report.known }, number)?;  // 101
```

Every question has both times in it: when it was true, and what was known.

### Ask who did it

No audit table, and no triggers.

```rust
let change = ben.get(b"trade/7", PRICE, today, |row| row.number)?.unwrap();
ben.who_changed(b"trade/7", PRICE, change)?;  // ben, on Wednesday
```

### Write the future down today

A new price from Friday on needs no job that runs on Friday.

```rust
ben.commit(b"", b"", &[], &[Write::from_now_on(b"trade/7", PRICE, FRIDAY, Value::Int(120))])?;

// Asked on Thursday: 110. Asked on Friday: 120.
```

### Let the database guard the data

Sam, the intern, may see prices as they are now, and nothing else.

```rust
Rule::role(b"intern", &[Grant {
    attributes: Attributes::Only(vec![PRICE]),
    ..Grant::under(Rights::SEE, b"trade/")
}]);

sam.get(b"trade/7", PRICE, now, number)?;     // 110
sam.get(b"trade/7", CLIENT, now, text)?;      // None, as if it weren't there
sam.get(b"trade/7", PRICE, report, number)?;  // None, the past isn't Sam's to see
```

### Hear about changes

```rust
let prices = sam.watch(&[(Which::Under(b"trade/"), Some(PRICE))]);

// Ann books another trade
db.woken(now)?;  // SomethingChanged(prices)
```

### Send it twice, and it happens once

```rust
ann.commit(b"order 9", b"", &[], &order)?;  // Done
ann.commit(b"order 9", b"", &[], &order)?;  // Done before, nothing changes
```

## How it compares

| Compared to | frde-db gives you | You give up |
|---|---|---|
| **Embedded SQL**, like SQLite | History, corrections and permissions without designing tables for them | SQL and joins: you look things up by name, by range or by index, and combine them in your own code |
| **A database server**, like Postgres | No server to run, and the past built into every question | Access over a network, many writers at once, and one transaction across all of your data |
| **Key-value stores**, like RocksDB | Time, indexes, permissions and watching for changes | Several threads writing at once, and disk space: an overwritten value isn't replaced, it's kept |
| **Event stores**, like Kafka or EventStoreDB | The state at any moment, without replaying events or building views | Sending events to other machines |
| **Analytics databases**, like ClickHouse or DuckDB | Quick answers about single things, and small writes that are safe one by one | Columns: a sum over one attribute of everything reads far more than it needs |
| **Other databases with history**, like Datomic or XTDB | Permissions down to one attribute, in a library inside your program | A query language with joins, and access over a network |

**What it costs, whatever you compare it to:**

- **Disk.** Everything is kept twice, so that one copy can repair the other, and merging needs free room. What is true now can fill about 25 to 40% of a disk, and the past has to fit next to it.
- **One writer.** Each partition takes its transactions one after another, and no transaction spans two partitions.
- **Slow forgetting.** Really erasing something rewrites the files that it was in, so it takes longer the more there is.
- **One language.** You call it from frde-lang. There are no bindings for others yet.

**Choose it** when you have to explain the past: money, audits, undo, or agents that change things on your behalf.

**Choose something else** when only the present matters, when you need SQL, or when many machines have to share it.

## Where it is today

frde-db is what [frde_os](../README.md) runs on: every file, app and undo is in it. It's written from scratch in our own language, [frde-lang](../frde-lang/README.md).

It's young. It runs inside your program, and doesn't speak over a network yet.

[How it works, what it promises, and what it doesn't do →](../docs/database.md)
