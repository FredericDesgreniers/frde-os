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
| **Embedded SQL**, like SQLite | History, corrections and permissions without designing them yourself | SQL, joins, a small footprint, and decades of tools and trust |
| **A database server**, like Postgres | No server to run, and the past built into every question | Access over a network, many writers at once, and a huge ecosystem |
| **Key-value stores**, like RocksDB | Time, indexes, permissions and watching for changes | Simplicity, and the disk space that history takes |
| **Event stores**, like Kafka or EventStoreDB | The state at any moment, without replaying events or building views | Streaming between machines |
| **Analytics databases**, like ClickHouse or DuckDB | Quick answers about single things, and safe small writes | Fast sums over billions of rows |
| **Other databases with history**, like Datomic or XTDB | Fine-grained permissions, and real forgetting, in a library inside your program | A rich query language, and years of use in production |

**The price of remembering:** it needs much more disk than your data alone. Everything is kept twice, so that one copy can repair the other, and the past takes room until you let it go. Each partition also has a single writer, which keeps its history in one clear order but limits how much it can take in.

**Choose it** when you have to explain the past: money, audits, undo, or agents that change things on your behalf.

**Choose something else** when only the present matters, when you need SQL, or when many machines have to share it.

## Where it is today

frde-db is what [frde_os](../README.md) runs on: every file, app and undo is in it. It's written from scratch in our own language, [frde-lang](../frde-lang/README.md).

It's young. It runs inside your program, and doesn't speak over a network yet.

[How it works, what it promises, and what it doesn't do →](../docs/database.md)
