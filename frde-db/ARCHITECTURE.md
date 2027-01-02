# frde-db

A database in [frde-lang](https://github.com/FredericDesgreniers/frde-lang) that never overwrites anything. It knows what was true at any time,
and what was known about that at any other time. It knows nothing of
who uses it. An operating system is one of its users, and a made-up trading firm in `finance` is another, which pushes it harder.

## What it keeps

A **fact** says what an *attribute* of an *entity* is, from one moment to another. A **transaction** adds facts, and gets the next number.

```frde
write.push(Write::from_now_on(b"trade/7", PRICE, last_monday, Value::Decimal(price)));
db.commit(now, &[Tx { partition, tenant, note, writes, id: order, ..Default::default() }])?;

db.get(tenant, b"trade/7", PRICE, At { valid: last_monday, known: db.last_number() }, |r| …)?;  // as we know it now
db.get(tenant, b"trade/7", PRICE, At { valid: last_monday, known: before_the_correction }, |r| …)?;  // as we knew it then
```

Both times are in every question: when it was true (`valid`), and which transactions count (`known`). A correction
doesn't change the old fact. It's a new one, which wins from then on. `history` gives every fact about something, `transactions` what
happened in order, `transactions_before` the same from the newest, and `changes` what is different between two moments.

- **A transaction names its partition**, and each partition has one log and one writer. A number means something in its partition only.
- **The same log always gives the same database**, with the same indexes, answers and rights. That is what copies are made with.
- **Transactions sent together are saved together**, or none of them. If the disk fails while they are saved (`Failed`), nobody can tell which until it's opened again. Sending them once more with the same `id` is safe either way. After one that tells the system something, such as what has to be kept, the others have to be sent again, as it decides what they may do.
- **A transaction can say what it saw** (`expects`), and does nothing if that has changed. One with an id happens once, however often it's sent.
- **Money** is a `Decimal`, which is exact.
- **What comes with time**: `what_happens` says what begins or ends between two times, of what is known already.
- **Forgetting** is the one thing that rewrites files. `forget` hides at once, then clears every place where it was, in both copies, and only
  then says so. What has to be kept until a date can't be forgotten before.

## Who may see what

Whoever owns the machine uses `Db`. Everybody else gets a `Session` from a `Guard`, which knows only what they may.

- A *grant* gives rights (see, change, see the past, correct the past, forget, see who did what, rule) on a tenant, on entities whose name begins with something, on some attributes, and if wanted only on
  entities with a label. A role has grants, and a user has roles.
- These are facts too, so they have a history, can end by themselves, and reach each copy in order with the data.
- What somebody may not see isn't there for them. No answer, error, count or wake-up tells it from what doesn't exist. The two exceptions are names, and when something planned begins:
  who may make things with their own label under a name learns when it's taken, as they can't label what is there already. And `changes` names all that changed in what they may see, also what is gone already or only
  comes later, as it can't know who saw it before. `expects` and a wake-up tell the same about a name that somebody gives,
  and `next_time` says when something planned begins, so that whoever waits wakes up in time.
- Who did what: `who_changed` says who changed one thing that they see, and when. The note of a transaction is about all that it wrote, so `transaction` needs the right to see everything, the past of it, and who did what.
- The owner can also lend rights to somebody for as long as a `Guard` lives (`Guard::that_lends`). They are written nowhere, and are the only way for a user to see what belongs to the
  machine itself (tenant 0). This is how the page that shows the database of the system looks at it: it may see everything and change nothing.
- A right that is taken away is gone for the next question, also in sessions that are open.

## Waiting for changes

`watch` takes a place and hears when something in it changes, by a write or because time went on. It goes through the same rights, and what a value was before is only told to who may see the past. `changes` since the
number that somebody saw last is all that they need to catch up. So a page that follows a query needs only a connection on top of this.
The page that shows the database of the system works like that: it asks with the number that it saw last, and the machine answers once something in what it asked about is newer.

## As a service

`./do database` makes one database for all programs of a computer, in `~/.local/share/frde-db`, and starts it with systemd. Only its owner can reach it. They ask through the command, with the crate `db-client`,
or with lines of JSON on the socket `socket` in that folder:

```sh
frde-db put landing/12 state=queued branch=topic   # each of these is an event: one transaction, saved before it answers
frde-db look landing/12                            # or landing/ for all that begins with it, and --time=<ms> for what was true then
frde-db history landing/12 state
frde-db events landing/ --most=20                  # what was written there, the newest first, with what each write changed
frde-db room landing/                              # what takes how much of the disk
frde-db follow landing/12 --until=state=landed     # what is true now and then each change, until that is so
```

A program in frde-lang uses `db-client`, and so does the command itself:

```frde
let db = Client::of_this_computer();                       // waits up to 30 s while the database is away, or .that_waits_at_most(…)
let seen = db.look(&["landing/"])?;                        // its facts, each with its time, and `at`: the number and time that they're right for. Or look_at(names, time)
db.history("landing/12", "state", None, None)?;            // each value and when it began, from one time to another if given
db.events(&["landing/"], None, None, 20)?;                 // the newest writes, and before which to ask for the older ones
db.write(&Write::new().says("landing/12", "state", "runs").unless_changed("landing/12", seen.at.number))?;
let mut follower = db.follow(&["landing/"], Some(seen.at.number));
loop { let news = follower.next()?; … }                    // what changed, or with `starts_over` all that there is
db.ask(json!({ "look": "landing/", "attribute": "state" }))?;  // any other question, as in the table below
```

- **A restart of the service is only a short wait for it.** It asks again after a pause that grows from about 3 ms to a quarter of a second, with some chance in it, so that not all come at once.
  After as long as it may wait, it gives up with `NoAnswer`, which says why. What was refused (`Changed`, `Refused`) or is wrong (`Wrong`) is an answer, and is never tried again.
- **A `Write` has an id from when it's made, and counts once.** After `NoAnswer` nobody knows whether it was written. Writing the same `Write` again, or a clone of it, is safe then, also much later. A new one with the same words is another write.
- **A follower goes on by itself** after the last news that came whole. If the database doesn't have the number that it saw last, as it's another one or an older copy, it `starts_over`:
  what it says then is all there is. An older copy that has grown past that number again can't be told from the right one. After `NoAnswer`, `next` can be called again and misses nothing.
- **When the disk can't save something**, the service starts again to see what was saved. The writer gets `NoAnswer` with that reason at once, and doesn't ask again by itself.
- **`./do database` also updates it**, starts it if it's off, and does nothing if the same program is at work already. A new one is first tried on a copy of what is there: for a client of now it has to find the same facts as the one of now, each since the same time,
  and to still have what it said was saved after it was killed. Then it starts for real. If it doesn't answer there, the one from before is at work again, if that one can go on with a copy of what is there then.
  An update never touches the file with the data itself. Whoever is stopped in the middle of one, at any moment, is helped by the next: it ends well if the new one works, and is undone otherwise.
  Copies from right before an update are in `~/.local/share/frde-db-before-update`: `database` is from the last one after which all was well, also if that meant going back. That of one that didn't end stays beside it, as `while-updating-`, until all is well.
  Nothing starts on the data before there is such a copy. If a new one is found to have lost something, or left what no other can read, then as soon as `./do database` sees that, the database is off and that program is gone, so that it can't lose more. Its copy is called `before-something-was-lost-`, and nothing starts until you put it back, or moved that folder away because nothing is missing. `./do database` says how. Only how far it got is compared: what was written in the moment before the new one started isn't, and a write that comes after it, before anybody looked, can hide that one was lost. An update looks at once, and one that was killed leaves that to the next.
  A version that can't read the form that the data has by now is refused, also an older one that worked before.
- systemd holds the socket (`frde-db.socket`), so whoever connects during a restart waits there. To stop the database, stop both: `systemctl --user stop frde-db.socket frde-db`.
  `frde-db serve` by hand refuses to take it away from systemd. Without systemd it makes the socket itself, and who comes while it's away is turned away and tries again.

| Question | Answer, one line for each, and then the `number` and time that it's right for |
|---|---|
| `{"write": [[name, attribute, value], ...]}` | Only the number and time. With an `id` it happens once, however often it's sent: the same again gets the first answer, and anything else with that id is refused. The id is for what is written and its `note`, and not for `expects`. With `expects: [{entity, attribute, since}]` it's refused if that changed after the number `since`, with the place of it in the list as `changed`, and it's an error if that number is still to come |
| | If the disk couldn't save it, `unsure` says so, and the service starts again. Only the same `id` again tells whether it was written |
| `{"look": [name, ...]}` | What is true, or was at a `time`, or as it was known at a `number` |
| `{"history": name, "attribute": a}` | Each value and when it began, or null for when it was taken away. With `from`, the first line is what was there at that time, and its time is `from`, and then comes each change until before `to`. A `from` after `to` is refused |
| `{"events": [name, ...]}` | Each write that is about one of them, the newest first: its number as `event`, its time and `note`, and in `changes` what each thing was and became. With `attribute`, only changes of that one. At most 100 at once, or `most`, and it looks through 10,000 writes at once. If the last line has `before`, ask again with that for the older ones, also if none came. `without_a_list` counts the writes it looked through that an older version made, about anything: these didn't say what they were about, and `history` has their values |
| `{"room": name}` | How many bytes of the disk things take, with both copies, and how many values they are: first by the next part of the `name` after this one, the largest first and at most 200 or `most` (`others` is the rest), then by `attribute`. About everything, `""`, `own` says what the database keeps for itself. The last line has the `whole` file: the fixed `log` for new writes, the `journal` of who wrote what, and the files with the `facts`. Things are packed together, so each gets its part of the packed bytes by what it was before. Of a large database only about 400 blocks are read, evenly apart: then, or when a part of it is damaged, `all_was_read` is false, the sum is still right, the parts are about right, and something small may be missing. That takes about 0.1 s, in which nobody else gets an answer. What is only in the log yet isn't counted |
| `{"follow": [name, ...]}` | What is true, and then what is different after each change. With `since`, only what is different after that number, so nothing is missed between two connections. If nothing is, only the `number` comes. If the database never had that number, `starts_over` comes, and then all that is true |

- A value is a text, a number, true, false, or null for what is gone. Whole numbers are right up to 2^63, and others to about 15 digits. Attributes have names, which the service numbers itself. `kind` is the label that a grant can ask for.
- Whoever follows hears what something is, not each step on the way: two changes close together may come as one, and who reads slowly gets all that is new at once. `history` has every step: writes never share a millisecond, and when the clock goes back, they go on from the last one. An empty line only says that it's still there.
- The file says that it has 1 TB, and only takes the room of what is in it, and 16 MB for new writes. Merging needs room for a while, at most about as much as the data again. Nothing in it is dropped by age. When the disk is full, it says so and starts again with all that it had confirmed.
- Everybody who reaches the socket counts as the owner. Another computer only gets there through ssh, as somebody who may run programs here anyway.

## A second computer

`./do database --copied-to=desk` on the computer that has the database makes `desk` a copy of it, which can take over. `desk` needs nothing but Linux with systemd, and ssh without a password both ways, so try `ssh desk` here
and `ssh <this one>` there once. If `desk` knows this computer by another name than its `hostname`, add `--reached-as=<name>`. It installs the program and its service there, gets all that is here, and says when both are in step. Doing it again changes nothing.
It refuses if `desk` has a database of its own (move only that file away, `~/.local/share/frde-db/database`), or reaches another computer than this one.

- **What was told is on both.** While the copy is in step, nobody hears that something is saved, or sees it, before the copy has it on its disk too. That makes a write take about 10 ms longer.
- **If the copy is silent for 2 seconds, this computer goes on alone.** The copy catches up by itself once it's back, and nobody waits for it until then. If more than 64 MB is new, or this one started again meanwhile, it may take all of it again, which it looks at before it gives up its own. Where the file system can't copy a file at once (XFS and Btrfs can), everybody waits while that is made ready.
- **`frde-db copies`** says on either which one leads, whether the copy is in step, how far each is, and what the trouble is. Nobody is told by themselves when a copy falls silent, so look there.
- **To switch, run `frde-db takes-over` on the copy.** The other one stops first and follows from then on. Nothing is missing, and it takes about a second.
- **If the one that leads is gone,** run `frde-db takes-over --without-the-other` on the copy. Nothing that was told while it was in step is missing. What the other one said while it was alone is. Never do it only because the network is gone: then both would lead, and what one of them saved meanwhile is put aside later. If that happened, the one that took over last goes on, and the other follows. Each knows how often the lead changed hands, as `turn` in `frde-db copies`. If the network goes in the middle of a switch, neither leads: run `takes-over` again.
- **Nothing takes over by itself.** With two computers, neither can tell whether the other is off or only out of reach.
- **When the old one comes back,** it asks the other first, follows if that one leads now, and takes what it lacks. If it has something that the other never had, its whole file stays beside the new one as `database.apart-<time>`, and nothing of it is used. While it can't reach the other, starting takes up to 5 seconds, and it leads, and asks again every 30 seconds. If its disk was lost, it doesn't begin an empty database, and gets all of it back once the other leads.
- **Programs on the copy get an error** that says so. They don't reach the other computer by themselves.
- **`./do database` updates the copy first**, so that it's never the older one, and changes nothing here if the new program can't read the database there. On the copy it only updates that one, so do it on the one that leads too, before you switch.
- **There is one copy.** Another computer that asks is refused, and can't take over. `./do database --copied-to=laptop --instead` moves the copy to `laptop`. From then on `desk` refuses to take over too, once it has heard of it, so if it was off meanwhile, don't make it. Until `laptop` has all of it, what is told is here only. A computer that is the copy of one never becomes the copy of another before the first one was told so.
- **If the copy is gone for good** and there won't be another, run `frde-db is-copied-to nobody`. From then on it's refused, and can't take over. Only say that, or `--instead`, of a copy that is off if you know that it never took over: this computer asks it first, and otherwise both would lead. Until then `./do database` refuses, as it can't update the copy.
- Both computers trust each other with everything: whoever may come in by ssh may do all. Which role a computer has is in `database.copies-from` and `database.copied-to` beside the database.

## Copies

`ACopy` applies the records of a leader one after another, refuses to skip one, and says how far it is with each answer. One that has heard nothing
for the length of its lease stops answering, because a right could have been taken away meanwhile. There is no network in
here: `server` brings the records to the other computer, and the test here is a leader and copies with a line between them that loses, repeats and delays.

Who takes over the writing has to name the last number of the one before (`Stopped`), and is refused if it doesn't know all up to there. Something
counts as forgotten once each copy has said that it's gone there, and one that hasn't answered counts as one that still has it.

## The layers

| Layer | What it owns |
|---|---|
| `disk` | Two copies of each block, checksums, and repairing one copy from the other |
| `wal` | A ring of records that are on the disk before anyone is told |
| `runs` | Sorted files, what is in memory, merging, the journal of transactions, room, and forgetting |
| `facts` | What a fact is, transactions, both times, indexes, watches, holds and copies |
| `access` | Roles, sessions, and that nothing gets past them. It's the crate `frde-db` that others use |
| `server` | The database as a service: its file, its socket, and the words for it |
| `client` | How a program uses that service: waiting, asking again, the ids of writes, and following. It has nothing of the database in it |

`sim` has the disk that loses power, breaks and rots, and `finance` the firm. Both are only for tests.

**Writing.** A transaction is one record in the ring, one flush, and is then in memory. Later a file is written from memory, in small steps.
A key in a file has its time and number at its end, the newest first, so one read gives the answer.

**Reading now and reading the past.** Merging puts what still holds in one file, and what was replaced in others. So the present doesn't
get slower as the past grows. A question about the past also looks at what was replaced, by a filter and an index of each file. Such a file stays small (4 MB, or 1/512 of a large disk), and is about a time of its own. So a look at the past
leaves out the files in which everything came later or was replaced before, and doesn't get slower as more is replaced after it.

**Many tenants.** Facts lie in the order of tenant and entity, so a question costs what its answer holds, and little more when others have much:
with 10 million changes of a thousand others next to it, one value of a tenant takes 0.4 µs instead of 0.25, and all of its thousand values
0.14 ms instead of 0.07 (`bench/tenants.frde`). What the tenants of a partition share is its one writer, the cache, the room and the list of transactions.
So a very busy one gets a partition of its own. Moving one that is there already isn't built.

**Compact files.** With `Packs::All`, a file says each name only as far as it differs from the one before, and each time only where it isn't that of its transaction, before it's
compressed. On two hours of the fleet's own data that took 45% of the room it did before. What was merged is in blocks of 64 KB instead of 16, so the first look at a fact that isn't in memory takes about 0.1 ms instead of 0.03.
Files from before this are read as they are, and become compact when they are merged.

**Giving room back.** What neither of the two newest roots names goes back to the device (`nobody_needs`), also what was half written when the power went. The service makes a hole in its file there. Other devices may do nothing. It only happens while every root that could come back is known, and no write was missed since. Otherwise the room is used again as ever, and goes back after another opening.
The file system may keep the old bytes where nobody can clear them. So on such a device `forget` hides something, but always says that it may still be somewhere.

**Opening.** A root says which files there are, and the two newest are kept. After a power cut the older one may not lead to all that is there, so opening saves one more where that's needed, and from then on either can be lost.
If a root can't be read, it may be the newest, and come back later. Then nothing is written but the first block, if that is damaged, and who only reads leaves everything as it was. The first write replaces both roots first, by some that count as newer, and repairs the ring. A root counts by what was saved when it was written, and then by how many came before it. So of two openings that couldn't see each other's roots, the one that saved more wins, and a write that was cut off before anyone was told never wins over one that was told. One case is left: two sides that couldn't see each other, each of one or more openings, and that were both told nothing, but refused or cut off in a write for which they had already written files. Nothing tells which of them is right, so the database may then say that it's damaged.
If the root that is there is in one copy only, it may be far behind, and its files may be gone. So that first write reads all files before, and is refused with `Unreadable` if one is damaged. Another opening may find the right root. If both stay that way, the database can only be read.
If the older root can't lead to all without the hidden one, opening says that the disk can't be read now (`Io`), and not that it's damaged. A record that is too large for the ring has a block there, which says before any root has it that it may be in one, and then that it's saved. So if it was cut off, who can't read all roots says `Io` too. That holds for as long as that root can't be read, as nothing else tells whether the record is in it: see what it doesn't do. Clearing the ring leaves blocks that say up to where it was. If its two copies together hold more than one round, one of them is behind, and that is said too. Merging, erasing and putting in files wait until something is written, and until then an erase says that it may still be somewhere.

**Room.** A fact that was replaced goes only when nobody can ask for it. With `forgets_the_oldest_when_full`, a full
disk forgets the oldest moments first, whole files at a time. As much room as all that is true now stays free, because merging has to write it once more. What wouldn't fit even without the past is refused, and the past stays.

## What it promises

Each is tested by a disk that fails. Every failure names its seed, and most have a rule in `rules.toml`, which takes the code that sees to it out and wants a test to fail.

- What was committed is there after a power cut at any moment, and what wasn't is gone as a whole.
- Damage to one copy is repaired, but for one case below. Damage to both is said, and never gives a wrong answer. The one exception is the very last record, which looks like a power cut.
- No bytes on a disk, and no record from outside, make it crash.
- What was forgotten is in no block of either copy once it says so.
- A user can't tell what they may not see from what isn't there.

```sh
./do test frde-db                                 # all of its tests, and ./do check has them too
./do test db_runs chaos                           # one file
./do program db_finance bench/store.frde
```

## What it doesn't do

- **Forgetting rewrites files.** It takes longer the more there is, and backups elsewhere need their own. A key for each person that is thrown away would be quicker there.
- **Names stay.** The name of an entity that was forgotten is still in the record that says so. Don't put secrets in names.
- **The id of a transaction is kept for ever**, as the transaction itself is, so that the same one never happens twice, however late it comes. With the ids that `db-client` makes,
  that is about 13 bytes in each of the two copies for a program that writes a lot, and 50 for one that writes once. It takes about 2 µs for each write, next to the flush.
- **Numbers show how busy a partition is** to everyone who may use it. Time that an answer takes isn't hidden either.
- **Whoever may rule a tenant can give themselves everything in it.**
- An index needs room for itself. If there is too little, turning it on is refused, and so is a write that changes too much of one, and nothing else changes. How much room something takes is worked out before it's saved.
- What an index finds is looked up once more, as a value may have been cleared since. That is about 1 µs for each.
- **An index leaves out what a redactor puts in the place of a value**, until it's written again or the index is made again. `get` and `scan` have it at once. A value that is only cleared leaves no such gap.
- Only values of up to 512 bytes are in an index. One that is made again starts anew, and the next erase clears the old one.
- After an error while saving, a database saves nothing more until it's opened again, as it may not know all that it saved.
- Files can use about 25 to 40% of a disk for what is true now. The rest is the second copy and the room to merge.
- A version from before files were compact (January 2027) can't read newer files. Keep a copy of the database if you may want to go back.
- A copy that is too far behind for the journal starts from a copy of the disk.
- **One block of the ring that can't be read can keep it from opening**, if it's in the half of the ring that comes after the last record, or the first one of it. Each write goes to two copies, but counts if only one took it. So that block may have something that was told and that the other copy lacks, and it says `Io` instead of guessing. Nothing is lost. Try again first, as the block may be readable later. If it stays that way, keep a copy of the disk, and then write zeros over that block, which also makes most disks replace it. If it had the only copy of something, that is gone: the last record without a word, and for an older one it says that the database is damaged.
- An opening writes over the start of a record that was cut off, so that what is written later never makes it whole. If a copy refuses that too, and later takes just what was missing, that record can still count instead of one that only the other copy has.
- **One place that can't be read can keep it from opening**, if it's one of the four that say which files there are, and the last large write was cut off. Large is what takes more than a quarter of the ring. Nothing is lost, but it can't be read either until that place can. If it stays that way, write zeros over it, which also makes most disks replace it. Then it opens with all that anyone was told of, but for a case in which that place had the only root with the last large write.
- A large record from a version before January 2, 2027 left nothing in the ring while it was written. If the newest root can't be read the very first time that a newer one opens such a disk, that record can be missing without a word, as before. Once all roots could be read, that's over.
- What the database itself has to know and is damaged in both copies stops it from opening. Other damage stops only who asks for it. It says so, and guesses nothing, but for one case: if the very last record is damaged in both copies, and nothing that came after it is left, it's as if it had never been. Only a search backwards through the transactions passes over a damaged part without a word.
- A device whose first copy has a block that can't be repaired doesn't get a database in the place of something else, as the only whole copy would be written over.
- Nothing spans two partitions in one transaction, and nothing speaks over a network yet, only through a socket on the same computer.
