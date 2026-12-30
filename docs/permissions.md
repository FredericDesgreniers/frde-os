# Permissions: a design

**Built so far:** passkeys, questions, checking the approval of one, and the sheet that asks for it. No place outside is guarded yet. The owner agreed to the idea on December 29, 2026. What is still to decide is at the end.

## The idea

An agent may do anything inside the machine, because all of it can be undone. What leaves the
machine can't: a mail that was sent, a robot that drove off. So the check belongs where things
leave, and only for the places that the person wants guarded. Everything else stays as free as it is.

- **Free by default.** A machine without guarded places works exactly as today.
- **The person proves it, not the screen.** They approve with a passkey: Face ID, Touch ID or a
  security key. An agent can press every button that a person can, but it can't sign.
- **Whoever has the power checks.** The part that holds the key to an account checks the approval.
  So does a service outside that controls a device, by itself, and it doesn't take the machine's word.
- **Nobody describes their own request.** The words that the person reads come from the request
  itself, never from the app or the agent that made it.

## Example: sending a mail

Mail only reads today, and Google refuses anything else. To send, it would work like this:

1. An app or the agent gives an ordinary `web.request` to Gmail with `sign_in: "google"`.
2. The harness sees a guarded account, and that this request does more than read. It keeps the request and waits.
3. It reads the finished mail and shows whom it goes to, its subject, its text and what is attached.
4. The person approves. Exactly those bytes are sent, once.

**The check is not in the Mail app.** Agents can rewrite an app, and can send the same request
without it. The app is still what makes this pleasant: it writes the draft, shows "Waits for you",
and can ask for something that lasts, such as "mails to Sam, at most 5 a day, until March".
If the app is wrong or was changed, the worst that it can do is ask for something silly.

| | Mail app | Core |
|---|---|---|
| Write and show the draft | yes | |
| Say what is about to be sent | may, on its own page | yes, on the sheet, from the bytes |
| Decide whether it may go | | yes |
| Have the key to the account | | yes, only for the request it lets go |

## What a permission is

```json
{
  "id": "made from the question and the number of its event",
  "place": "account:google",
  "asker": "app Mail",
  "what": {"kind": "mail.send", "request": "SHA-256 of all of the request"},
  "limits": {"times": 1, "until": 1798600000000},
  "text": "Send a mail to sam@example.com …"
}
```

- **Once** names the hash of one request, and is the default. **Lasting** names a kind and its limits
  instead, such as `{"kind": "mail.send", "to": ["sam@example.com"]}`. It always has a last day, at most a year away.
- A lasting one is only possible for a kind that the checker understands. For anything else there is only once.
- The passkey signs the hash of all of this, also the text. So nobody can show one thing and have another signed.
- An `id` is never used twice. Whoever checks remembers the ones that ended, so an old approval can't be played again.
- `asker` tells the person where it came from. It limits nothing, since an agent can make an app do things.

## The two places that check

**Accounts.** Before a request gets its token, the core decides:

- Only what is on a short list of harmless requests is free, such as reading mail. **Whatever isn't known to be
  harmless needs permission**, because sites have side doors: a batch of requests in one, another
  address for uploads, a header that changes the method. Headers that aren't on the list are refused.
- A *reader* turns a request into words. There is one for each kind, in the core. Without a reader, the sheet says that the
  system can't tell what this does, and shows the address and the content as they are.

**Services outside**, such as one that controls a vacuum:

1. The core sends the request as always. The service refuses it, does nothing, and answers with the permission it needs, in its own words.
2. The core adds which place asked, and shows the sheet.
3. It sends the request again, with the approval. The service checks the signature and the limits itself.

The core only does this for places on the person's list, and shows the place on the sheet. Otherwise any site
could ask for signatures, or pass on a question that is meant for another. A service accepts only
approvals that name itself, as it is on that list.

A service can keep a lasting permission and act on it alone, also while the machine is off. It tells the
machine what it did when asked.

## In the core

| Layer | What is new |
|---|---|
| `vault` | Checking a P-256 signature, and SHA-256. Both come from RustCrypto, which was in the build already. The kernel hands them to the harness |
| `harness` | In `permits`: the shape of a permission, its words, its limits, and whether an approval is good. The commands and events below, and an effect that waits for permission |
| `effects` | Gives a token only to a request that the harness let go. Takes the refusal of a service apart |
| `shell` | On Home: what waits, with "Answer" and "Refuse", and the way to the passkeys. Still to come: "Waits for you" above the pill |
| `link` | Carries the question to a screen, and the approval back |
| the page around the screen | The sheet and the passkey (`xtask/src/approvals.html`). It's outside the picture that apps draw in. It gets the question as the text whose hash is signed, and reads its words from that |

**Commands**, the same for everyone but the last:

- `permission.ask`: ask for a lasting one ahead of time. Not built yet.
- `permission.give`: hand in an approval. Anyone may, since only the signature counts.
- `permission.end`: refuse or cancel. An agent may too, since that only takes something away.
- `passkey.remove`: ask to remove a passkey.
- `passkey.add`: only from the person at a screen.

**Events**: asked, given (with the whole approval, so it can be checked again later), used, ended, passkey added, passkey removed.
They are in the log like everything else, so every screen changes at once and the agent can tell who asked for what.

Rules that need a test and an entry in `rules.toml`:

- "Used" is on the disk before the request goes out. After a power cut, a permission may be used up for nothing, but never used twice.
- **Going back in history never brings back a permission**, a use or a passkey. `rewind` and `undo` leave all of it alone. No line does this, since
  they only bring back what they name, so it has a test and no entry.
- No command and no app can write any of this in another way.
- A request that waits can't be changed. A different one is a new question.
- A request that waits for a person doesn't hold up the agent's turn. The agent is told that it waits, and later how it ended.

## Passkeys

- The first one is added on a screen that shows the machine, with `passkey.add`. That is the one command that isn't the same
  for everyone: it only counts from the person, and never from a script, or an agent could make a key of its own.
- Each further one, and removing one, needs an approval with one that is known.
- Services outside get their first passkey from the person directly, and follow the same rule for the rest.
- Someone who lost all of them starts over from the computer that runs the machine, not from inside.
- Passkeys need an `https://` page. **A machine on its own screen, without a browser, has none**, so there the sheet says to
  open the machine on a phone. The windows of home-made Mac apps have none either, and lead to the browser,
  unless the app keeps one itself behind Touch ID ([reference](reference.md)). The owner decided on December 30, 2026 that it counts as a passkey.

## So that people don't stop reading

- At most 5 questions wait for each asker. They end after a week.
- Only something that the person just asked for opens the sheet. The rest waits above the pill.
- Names of devices and apps are only plain letters on the sheet. Some characters can't be seen, or turn around what comes after them.
- "Later" and "Refuse" are always there. After a refusal, the same question isn't asked again in that request.
- The sheet suggests something lasting after the third time that the same kind was approved, never before.

## What it protects against

| | |
|---|---|
| An agent that was fooled by a mail or a page | Yes, for guarded places |
| An app that lies about what it does | Yes, for guarded places |
| Someone who copies an approval | Yes: one machine, one place, and its limits |
| The machine itself taken over | Services outside still check. Accounts don't, until the computer that holds their key checks as well |
| Data that leaves through a place that isn't guarded | **No.** An address alone can carry data out. A list of known sites would be a later step |
| Someone in control of the computer that runs the machine | **No** |
| A person who approves without reading | Only what is above |

**Threads in T3 Code are the widest door.** Whoever can write to a thread can run anything on that computer, and so
change the machine and the services on it. An agent that means harm can go around all
of this there. **That is a decision, not an oversight:** threads stay open as a way out that always works. So all of this
protects against mistakes and against tricks that don't know of that door, and not against an agent that uses it.

## In which order

1. The events, the passkeys and the check, with nothing guarded. The simulator plays the enemy: forged, old, changed and repeated approvals. **This is built.**
2. The sheet on the page, and the list of permissions. **The sheet is built**, and the list comes with the first lasting permission.
3. The first service outside, with a lasting permission.
4. Sending mail. This also needs a new right from Google, `gmail.send`, which the person gives when they connect the account.

## What the owner decides

**Decided:** agents are unrestricted inside the machine, and only a request to a guarded place waits, or a change to the passkeys. Threads in T3 Code stay open.

**Still open:** what is guarded. The proposal is anything that an account does beyond reading, and the services that ask for it. Both only exist
once someone connects them, so nothing changes for others.

A machine in a web page, without a computer behind it, can't check signatures yet, because the vault isn't in there. It approves nothing.
