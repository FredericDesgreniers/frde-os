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

These databases care about the past too. Each is built around a different choice, and no later version can have both sides of it.

| | Built around | Which is better for | frde-db chose instead | Which is better for |
|---|---|---|---|---|
| **XTDB** | Both times, in columns on shared storage | Questions over a whole table | Both times, with everything about one thing side by side | Questions about one thing |
| **Datomic** | One time: when it was recorded. Everything is sorted in several ways | Following relations in any direction | Two times, sorted one way, with an index only where you ask for one | Corrections, and less to write for each change |
| **Spanner** | Many writers around the world, put in one order by synchronized clocks | One transaction over all of your data, from anywhere | One writer for each partition, which just counts | Writes that wait for nobody, and a history with a simple order |
| **SQL with temporal tables**, like MariaDB | Tables of rows, and history for those that you choose | Data of which only some needs a past | Facts, and history for all of them | Never finding out too late that you needed it |
| **Dolt** | Versions of the whole database, with branches, like Git | Trying changes apart, and merging them | One line of history, with a time for each fact | Asking what was true on a day, not only what was in a version |
| **KurrentDB** (EventStoreDB) | What happened | Keeping the intent, and working out new views from it later | What is true | Asking for the state at any moment directly |
| **immudb** | Proof that nobody changed the past | Those who don't trust whoever runs it | A past that can be erased when it has to be | Personal data, if you trust whoever runs it |

So these are the tradeoffs at its core:

- **Remembering costs room.** Changing a value a thousand times keeps a thousand values, until you let the past go.
- **One writer, one order.** That makes history simple and copies exact. But a partition is only as fast as its one writer, and no transaction spans two of them.
- **Close together by thing, not by column.** All about one trade is one short read. The sum of one column over everything reads past all the others.
- **Erasing is the expensive part.** Files never change, which keeps them simple and safe, so really removing something means writing them again.

**Choose it** when you have to explain the past: money, audits, undo, or agents that change things on your behalf.

**Choose something else** when you mostly add up whole tables, when the same data is written from many places at once, or when you need branches.

## Where it is today

frde-db is what [frde_os](../README.md) runs on: every file, app and undo is in it. It's written from scratch in our own language, [frde-lang](../frde-lang/README.md).

It's young. It's a library that runs inside a program in frde-lang, with no query language. Sessions, safe retries and live updates are made with a network in mind, but a server isn't built yet.

[How it works, what it promises, and what it doesn't do →](../docs/database.md)
