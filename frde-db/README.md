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

### SQLite

| SQLite | frde-db |
|---|---|
| Keeps what's true now. A change replaces what was there. | Keeps all that was ever true. A change is added next to what was there. |
| Takes about as much room as your data. | Grows with every change, until you let the past go. |
| A table has columns, and a row has one value in each. | A thing has facts, and each fact has its own time. |

**Use SQLite** if only the present matters. **Use frde-db** if you'd end up building history tables on top of it.

### Postgres

| Postgres | frde-db |
|---|---|
| Many write at once, and it sorts out who was first. | One writes at a time in each partition, so there's nothing to sort out, but also no more speed than one writer has. |
| One transaction can change anything in the database. | One transaction stays within one partition. |
| Cleans up old versions, as they're only in the way. | Old versions are the point, and have a place of their own. |

**Use Postgres** if many write to the same data at the same time. **Use frde-db** if you need one clear order of what happened, and when it was known.

### Spanner

| Spanner | frde-db |
|---|---|
| Spreads one database over many machines, even around the world. | Keeps each partition's writer in one place. |
| A write waits until most of the copies have it. | A write waits for its own disk only. |
| Puts everything in one order with synchronized clocks. | Puts each partition in order by counting. |
| Lets you look back a week at most. | Lets you look back as far as you keep. |

**Use Spanner** if one transaction has to span data all over the world. **Use frde-db** if your data splits up well, such as by customer.

## Where it is today

frde-db is what [frde_os](https://github.com/FredericDesgreniers/frde-os) runs on: every file, app and undo is in it. It's written from scratch in our own language, [frde-lang](https://github.com/FredericDesgreniers/frde-lang).

It's young. It's a library that runs inside a program in frde-lang, with no query language. Sessions, safe retries and live updates are made with a network in mind, and programs on one computer can share a database through a small [server](server/src/lib.frde). One across a network isn't built yet.

[How it works, what it promises, and what it doesn't do →](ARCHITECTURE.md)
