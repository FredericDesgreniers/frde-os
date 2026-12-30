# The lock: a design

**Built so far:** the sheet that asks for a passkey, and the lock on the disk of a machine in a web page, with `/lock`
([reference](reference.md#in-a-web-page)). The rest isn't. It continues [permissions](permissions.md), and uses the same passkeys for three more things:
to set up a new machine, to get into one, and to read its disk.

**It's one choice, and nobody has to make it.** A machine is either protected, and then every way to see or use it is behind a passkey, or it isn't.
On a protected one, someone without a passkey can only erase it. What that doesn't hold against is said below: someone who controls the
computer that runs it, and a stolen computer that may [start by itself](#after-a-restart).

## What someone sees

**A new machine.** Before the tour, one page: "Protect this machine". Two steps, and then the tour goes on as it does today:

1. **Face ID, Touch ID or a security key.** This makes the first passkey. It counts at once. The page says plainly that
   without it the machine can only be erased, and offers to add a second one, on another device.
2. **After a power cut**: "Start by itself" or "Wait for me". See [below](#after-a-restart).

"Not now" skips all of it. The machine then works as today, and doesn't ask again: "Approvals" on Home is the way back to it.
The page says once what skipping means: whoever has the address can get in, and can add the first passkey themselves.

**Coming back.** A page that isn't let in shows the name of the machine and one button, "Unlock". Behind that it gets
[what it takes to ask](#before-its-open), and nothing else from the machine. After that this browser is known for 30 days, and Home lists all that are, each with "Lock out".

**Without a passkey.** The only way on is to erase the machine, from the computer that runs it. There is no recovery code, because that
would be a second way in, for whoever finds it. A button on the page can't erase it either, or anyone who finds the address could.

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

- `harness` makes the question and decides whether the answer is good, as for a permission. `link` asks it on a `Hello`, and lets
  nobody join without. Today its contract says that it never decides who may connect, so **the contract has to change**. Until then a page gets no state, no
  name of a file, and nothing that it says is passed on.
- The question has 32 random bytes, counts once, for one connection and for a minute. The passkey signs its hash.
  It is another kind of question than a permission, so neither can be passed off as the other.
- A browser that was let in gets a random secret and shows that the next time. The page keeps it in its own storage
  and not in a cookie, which every port on the same name would get. `/screen`, `/live`, `/pairing` and `/picture` need it too, and it's never part
  of an address, because those end up in logs. The log keeps only its hash, the name of the
  device, which passkey let it in and when it came last, so an agent that reads all of the state still can't get in as someone.
- `browser.end` locks one out at once, and anyone may do it, since it only takes something away.
- **Every way in has to be behind it**, or it's worth nothing: also `/screen` with `/live`, which bring pictures of the machine's own screen
  and pass keys on, `/pairing`, and `/picture`, which reads files.
- **The machine's own screen, on a monitor, is behind it too.** It has no browser and so no passkey, so it shows the address of the machine, and it's opened from a page that
  was let in, with a permission like the ones below. It closes again with a command, and when the machine starts. Until then the keyboard there does nothing else.
- **A passkey belongs to the name of a computer, not to one port.** So another service on the same name could ask for a signature that
  opens the door. The answer says which address asked, with the port, and the door only takes its own. The machine can't
  see its own address when something in front of it takes the connections, so the setup saves the one that the first passkey was made at, and
  another one is added with a permission. That can be another port, but not another name, because the passkeys don't work there.
  How a machine gets a second name is still open. If the address changes before that, the owner has to bring the old one back, so a protected machine never moves to another
  port by itself, as one does today when its own is taken.
- **Making the lock weaker needs a permission, signed with a passkey**, as removing a passkey does: turning it off, going from "Wait for me" to "Start by itself",
  opening the monitor, another address, and a longer time that a browser stays known. An agent may propose these and never do them. Making it stronger needs no passkey, and an agent may do it too. Today only requests to guarded places
  and changes to the passkeys wait for approval (`AGENTS.md`, `permissions.md`), so **this adds a third kind, which the owner has to agree to**. `rewind` and `undo` leave
  all of this as it is, as they leave passkeys. Turning it on
  where there are passkeys already needs one of them, or someone who found the address could lock the owner out.
- **Removing a passkey also locks out the browsers that it let in.**
- A machine that isn't protected has no door, as today, even if it has passkeys for permissions.

### Before it's open

A page that asks for a passkey needs to know which ones count. So anyone with the address can read this, and it's all that they can:

- the name of the machine, and whether it's the door or the disk that is closed,
- for each passkey its number and the name of the computer that it belongs to, and the salt for the disk,
- the question.

It's the same before the disk is open and after. Nobody gets in with any of it. The names of the devices aren't in it, but how many passkeys there are is.

## The disk

- **One random key of 256 bits encrypts everything.** It is made by the machine and never leaves the computer. It is kept on the disk
  only wrapped, once for each way to open it: each passkey, and the security chip of the computer if it may start by itself.
- **Taking one of these away needs a new key**, or it takes nothing away: whoever has the old passkey and an old copy of the wrapped keys has the key
  of every later copy too. A new key means writing the whole disk again. So removing a passkey offers that, and says that copies from before stay readable for it.
- **A passkey can give a secret, not only a signature.** Browsers call this PRF. The secret is made in the device from its own key
  and a salt of ours, is the same every time, and needs the person. It wraps the key of the disk.
- **Any page on the same name can ask for that secret too**, on any port, and it gets no address of who asked. So this needs a name that only the machine
  has. On one that it shares with other services, they have to be trusted as much as the machine.
- **In a web page, each block is encrypted by itself**, below `log`: a file in a browser has room for a nonce and a tag next to each block. It is from the
  first start, and a lock then only needs a new key. A disk that only has whole blocks has no such room, so there it's different:
- **It's encrypted inside `log`, a record at a time**, and not a block at a time. A record is written once and never changed, so
  there is room for a tag, which takes the place of today's checksum. Each record has a random nonce of 24 bytes, and
  its place and generation are part of what the tag covers. So a record that was changed or moved is noticed.
- **Two things can't be noticed from the disk alone:** an older copy of all of it, and that the last records were cut off, because that
  looks like a power cut. So someone who can write to the disk can undo the last things, such as the removal of a passkey.
- What stays readable, because a closed machine needs it to ask: that this is a disk of ours, how large it is, the name of the machine, its address, and for each
  passkey its number, the name it belongs to and the salt, next to the wrapped keys. The names of the devices stay inside.
- **It holds against a quantum computer** as far as it's ours: the records and the keys that wrap are symmetric, with 256 bits. What the chip seals is only as strong as the chip. On the way from the browser
  to the computer, it needs a connection that holds too, and a page that isn't encrypted never asks for the secret.
- `log` has no cryptography. It gets two functions, as the harness does for signatures, and `vault` has them, from
  RustCrypto (XChaCha20-Poly1305 and HKDF). The simulator plays them, and changes bytes, moves records and cuts the power.

**A machine from before** is copied to a new encrypted disk, by the computer that runs it, as `./os run` does now for an older layout. The old
disk stays until the new one has started once and the owner says that it can go. What an SSD kept of
the old one can't be erased for certain, so only a machine that was encrypted from the start has never been readable.

**Losing all passkeys.** Then nobody can add a new one, and the machine has to be erased. With "Wait for me" the data is gone for everyone once it has stopped.
With "Start by itself" the chip still opens the disk, so someone who controls the computer can get at the data. A browser that is still known goes on
seeing everything until its time is over, or with "Wait for me" until the machine stops. Passkeys of
Apple and Google are on all devices of the same account, so losing a phone isn't losing the passkey.
Deleting it by hand is, everywhere. A second passkey, such as a security key in a drawer, is the way to be safe from that.

## After a restart

A machine that can't read its disk can't do anything: no agents, no timers, no apps in the background.

- **Start by itself.** The security chip (TPM) of the computer opens the disk. This protects a disk that was taken out, thrown away or copied.
  **It doesn't protect a stolen computer.** The thief can start it with a system of their own and ask the chip for the key, or change the system on it.
  Tying the key to exactly the system that was started closes the first way, but needs secure boot, and a new seal with every update of the
  computer. The second also needs the computer's own disk to be encrypted or checked.
- **Wait for me.** Only a passkey opens it. Until someone comes, nothing runs. A stolen computer that was turned off is closed.
- **Updates restart the machine too**, and more often than power cuts do. With "Wait for me", the program that runs the machine
  keeps the key in its own memory from one version to the next, and nowhere else.

The proposal is "Start by itself" where there is a chip, because agents that work while nobody looks are the
point of a machine that is always on. The setup says plainly what that doesn't protect. A computer without a chip waits.

## What still has to be found out

Each needs a real device, and comes before the code that depends on it.

1. That the secret is the same on an iPhone and a Mac with the same passkey, and after updates. Apple's first versions
   with it (iOS 18.0 to 18.3) could give a wrong one when a phone unlocked another computer. So a key is only trusted after it opened the disk once.
2. Which browsers give it. Safari from 18 and Chrome from 132 do on a Mac with a passkey from iCloud. Some password managers don't. Such a passkey can't protect a machine, and the setup says so before it is made the only one.
3. That the windows of home-made Mac apps can hand this over to the browser and get the answer back. An app with a passkey of its own could make
   the secret itself, which nobody tried yet.
4. How fast it is. Every record is encrypted, and starting reads the whole log.

## In which order

Each step lands by itself. **"Protect this machine" is only offered when the door and the disk are both there**, so that it never promises more than it does.

1. **The sheet**, for adding a passkey and approving, on the page around the screen. It's built.
2. **The lock in a web page.** It's built. There the disk is the only way in, so it needs no door, and no choice for restarts. It also tries
   out the secret on real devices, because the disk of every other machine depends on it.
3. **"Protect this machine"** in the setup of a machine in a web page.
4. **The door** of a machine on a computer of its own, for every way in.
5. **The encrypted disk** for those that are new, and the choice for restarts.
6. **The same step** in their setup, which turns on both.
7. **Moving machines from before.**

Rules that need a test and an entry in `rules.toml`:

- Before the door opens, a page gets nothing but what "Before it's open" lists, and a monitor shows nothing but the address and the name.
- Nothing makes the lock weaker without a permission, or opens the monitor: not an agent, a script or an app.
- `rewind` and `undo` leave the lock alone, and bring back no browser.
- An answer to the door never counts as a permission, and the other way around.
- No secret of a browser, and no key is ever in the log, in a prompt, or in an error.
- A changed or moved record is never read as a good one.
- A power cut while a way to open the disk is added or removed leaves at least one that works.

## What the owner decides

1. **After a power cut:** start by itself, or wait? The proposal is to start by itself where the computer has a chip, and to let people choose. Only waiting protects a stolen computer.
2. **How long a browser stays known.** The proposal is 30 days.
3. **The contract of `link`:** it would hold back who hasn't answered, though it "never decides who may connect" today. `harness` would decide.
4. **Whether making the lock weaker waits for a passkey**, and opening the monitor. `AGENTS.md` says that nothing but guarded places and the passkeys themselves does. The proposal is yes, or an agent that was fooled could turn it off.

Decided already: protecting is a choice that people can skip, and whoever makes it has everything behind the passkey, with erasing as the only other way on.
