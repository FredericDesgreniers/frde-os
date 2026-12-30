# The lock: a design

**Nothing of this is built.** It continues [permissions](permissions.md), and uses the same passkeys for three more things:
to set up a new machine, to get into one, and to read its disk.

## What someone sees

**A new machine.** Before the tour, one page: "Protect this machine". Three steps, and then the tour goes on as it does today:

1. **Face ID, Touch ID or a security key.** This makes the first passkey. It counts at once, so it should be the
   owner's from the first minute, before anyone else who finds the address can add theirs.
2. **A recovery code**, to write down. The machine asks for a part of it back, so that it isn't just clicked away.
3. **After a power cut**: "Start by itself" or "Wait for me". See [below](#after-a-restart).

"Not now" is there too. Then the machine works as today, and Home keeps a line that says it isn't protected.

**Coming back.** A page that isn't let in shows the name of the machine and one button, "Unlock". It has nothing
else from the machine. After that this browser is known for 30 days, and Home lists all that are, each with "Lock out".

**Without a passkey.** The recovery code lets someone in to add a new one. Without that too, the only way on is to
erase the machine, from the computer that runs it. A button on the page can't do it, or anyone who finds the
address could.

## Two locks

They protect against different things, and neither replaces the other.

| | The door | The disk |
|---|---|---|
| Keeps out | someone who has the address | someone who has the disk, or a copy of it |
| How | the passkey signs a question, as for a permission | the disk is encrypted, and its key is wrapped |
| Works while the machine runs | yes | no: a running machine has its key in memory |

Neither helps against someone in control of the computer that runs the machine. They can read its memory. That includes
agents in T3 Code, which stays open on purpose.

## The door

- `link` answers a `Hello` with a question, and lets nobody join without an answer. Until then a page gets no state, no
  name of a file, and nothing that it says is passed on.
- The question has 32 random bytes, counts once, for one connection and for a minute. The passkey signs its hash.
  It is another kind of question than a permission, so neither can be passed off as the other.
- A browser that was let in gets a random secret and shows that the next time. The log keeps only its hash, the name of the
  device and when it came last, so an agent that reads all of the state still can't get in as someone.
- `browser.end` locks one out at once, and anyone may do it, since it only takes something away.
- **Every way in has to be behind it**, or it's worth nothing: also `/screen`, which shows pictures of the machine's own screen
  and passes keys on, and `/pairing`. The machine's own screen, on a monitor, stays open: whoever sits there has the computer.
- A machine without a passkey has no door, as today.

## The disk

- **One random key of 256 bits encrypts everything.** It is made by the machine, never changes, and never leaves the computer. It is kept on the disk
  only wrapped, once for each way to open it: each passkey, the recovery code, and the security chip of the computer.
- **A passkey can give a secret, not only a signature.** Browsers call this PRF. The secret is made in the device from its own key
  and a salt of ours, is the same every time, and needs the person. It wraps the key of the disk.
- **It's encrypted inside `log`, a record at a time**, and not a block at a time. A record is written once and never changed, so
  there is room for a tag, which takes the place of today's checksum. Then nobody can change the disk unnoticed either.
  Each record has a random nonce of 24 bytes, and its place and generation are part of what the tag covers.
- What stays readable is that this is a disk of ours, how large it is, and the wrapped keys.
- Someone can still put back an older copy of the whole disk. Nothing on the disk itself can show that.
- **It holds against a quantum computer.** Everything on the disk is symmetric, with 256 bits. On the way from the browser
  to the computer, it needs a connection that does too, and a page that isn't encrypted never asks for it.
- `log` has no cryptography. It gets two functions, as the harness does for signatures, and `vault` has them, from
  RustCrypto (XChaCha20-Poly1305 and HKDF). The simulator plays them, and changes bytes, moves records and cuts the power.

**A machine from before** is copied to a new encrypted disk, by the computer that runs it, as `./os run` does now for an older layout. The old
disk stays until the new one has started once and the owner says that it can go. What an SSD kept of
the old one can't be erased for certain, so only a machine that was encrypted from the start has never been readable.

**Losing everything.** Without all passkeys and without the recovery code, the data is gone, for everyone. Passkeys of
Apple and Google are on all devices of the same account, so losing a phone isn't losing the passkey.
Deleting it by hand is, everywhere.

## After a restart

A machine that can't read its disk can't do anything: no agents, no timers, no apps in the background.

- **Start by itself.** The security chip (TPM) of the computer opens the disk. A stolen disk or a copy is
  still closed. A stolen computer starts, but its door is locked. It can be attacked while it runs, so this is weaker.
- **Wait for me.** Only a passkey or the recovery code opens it. Until someone comes, nothing runs.
- **Updates restart the machine too**, and more often than power cuts do. With "Wait for me", the program that runs the machine
  keeps the key in its own memory from one version to the next, and nowhere else.

The proposal is "Start by itself" where there is a chip, because agents that work while nobody looks are the
point of a machine that is always on. A computer without one waits.

## What still has to be found out

Each needs a real device, and comes before the code that depends on it.

1. That the secret is the same on an iPhone and a Mac with the same passkey, and after updates. Apple's first versions
   with it (iOS 18.0 to 18.3) could give a wrong one when a phone unlocked another computer. So a key is only trusted after it opened the disk once.
2. Which browsers give it. Safari from 18 and Chrome from 132 do on a Mac with a passkey from iCloud. Some password managers don't. Such a passkey still opens the door, and the page says that it can't open the disk.
3. That the windows of home-made Mac apps can hand this over to the browser and get the answer back.
4. How fast it is. Every record is encrypted, and starting reads the whole log.

## In which order

Each step is useful by itself, and lands by itself.

1. **The sheet**, which `permissions.md` has as its next step: adding a passkey and approving, on the page around the screen.
2. **"Protect this machine"** in the setup, with the passkey only.
3. **The door**, for every way in, with the recovery code.
4. **Trying out the secret** on real devices.
5. **The encrypted disk** for new machines, then the choice for restarts, then moving old ones.

Rules that need a test and an entry in `rules.toml`:

- Before the door opens, a page gets nothing but the question and the name of the machine.
- An answer to the door never counts as a permission, and the other way around.
- No secret of a browser, no key and no recovery code is ever in the log, in a prompt, or in an error.
- A changed, moved or older record is never read as a good one.
- A power cut while a way to open the disk is added or removed leaves at least one that works.

## What the owner decides

1. **After a power cut:** start by itself, or wait? The proposal is to start by itself where the computer has a chip, and to let people choose.
2. **How long a browser stays known.** The proposal is 30 days.
3. **Whether "Not now" is there at all.** The proposal is yes, with a line on Home that stays.
