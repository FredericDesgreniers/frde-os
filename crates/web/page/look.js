// WHY: while no tab has the machine, this reads a copy of its disk and never asks for the disk itself, so that it can't write to it.
const EVERY_MS_WHILE_A_LONG_ANSWER_COMES = 10_000;
let saidThatWeListenAt = -EVERY_MS_WHILE_A_LONG_ANSWER_COMES;
const asked = new Map(), UNTIL_A_PAGE_THAT_LOADS_AGAIN_HAS_IT_MS = 1500;
let from = "looking", ofTheCopy, aMachineIsHere = () => {};

function isFrom(where) {
  if (where !== from) postMessage({ from: from = where });
}
function told(n, looked) {
  if (asked.delete(n)) postMessage({ told: { n, looked } });
}
function put(n) {
  const { seen, question } = asked.get(n);
  if (!ofTheCopy) return tellTheMachine({ ask: { tab: name, n, seen, question } });
  if (seen === ofTheCopy.upto) return;
  const looked = ofTheCopy.look(question);
  ofTheCopy.upto = looked.upto;
  told(n, looked);
}
function tellTheMachine(note) {
  const text = JSON.stringify(note);
  if (!wayToAnotherComputer) return others.postMessage({ note: text });
  if (wayToAnotherComputer.say(text) === false) isFrom("lost");
}
function askAllAgain() {
  for (const [n, a] of asked) {
    a.seen = 0;
    put(n);
  }
}

const TOLD = '{"told"', HERE = '{"here"';
send = (event, body) => {
  if (event.rejoin !== undefined) return askAllAgain();
  if (event.coming !== undefined && performance.now() > saidThatWeListenAt + EVERY_MS_WHILE_A_LONG_ANSWER_COMES) {
    saidThatWeListenAt = performance.now();
    tellTheMachine({ got: { tab: name, n: 0 } });
  }
  if (event !== "note") return;
  const text = new TextDecoder().decode(body);
  if (!text.startsWith(TOLD) && !text.startsWith(HERE)) return;
  const note = JSON.parse(text);
  if (note.told?.tab === name) {
    isFrom("live");
    told(note.told.n, note.told.looked);
  } else if (note.here && (note.here.tab ?? name) === name) {
    ofTheCopy = headOfTheDiskHere = undefined;
    aMachineIsHere(true);
    askAllAgain();
  }
};

async function copyOfTheDisk() {
  const folder = await navigator.storage.getDirectory(), names = [];
  for await (const name of folder.keys()) names.push(name);
  for (const n of numbersOfLocksFromTheNewest(names)) {
    const handle = await folder.getFileHandle(LOCK_NAME_WITHOUT_ITS_NUMBER + n), all = new Uint8Array(await (await handle.getFile()).arrayBuffer());
    if (all.length < HEADS) continue;
    const { head, isDamagedAndAnyOlderOneMayBeFromBeforeTheLock } = await readHeads(all);
    if (head) return { n, head, all };
    if (isDamagedAndAnyOlderOneMayBeFromBeforeTheLock) throw new Error("Its lock is damaged");
  }
}
const readOnly = (all) => ({
  read(to, { at }) {
    const part = all.subarray(at, at + to.length);
    to.set(part);
    return part.length;
  },
  write: () => 0,
  flush() {},
  close() {},
});
async function keyOnceItIsKnown(head, vault) {
  if (!head.id.length) return vault.openKey(SECRET_THAT_EVERYONE_KNOWS, head.key);
  headOfTheDiskHere = head;
  if (keyOfTheDisk && !same(keyOfTheDisk.salt, head.salt)) keyOfTheDisk = undefined;
  if (keyOfTheDisk) return keyOfTheDisk.key;
  const heard = new Promise((r) => (heardTheKey = r));
  others.postMessage({ wants: "key" });
  const asks = setTimeout(() => askForItsPasskey(head), MS_FOR_ANOTHER_TAB_TO_SAY_THE_KEY);
  await heard;
  clearTimeout(asks);
  return keyOfTheDisk.key;
}
async function lookerAt({ n, head, all }, isOver) {
  const vault = await loadTheVault(), key = await keyOnceItIsKnown(head, vault);
  if (isOver()) return;
  if (!key) throw new Error("Nothing opens its lock");
  const { first } = machineOf(await WebAssembly.compileStreaming(fetch("OS_NAME")), page);
  if (isOver()) return;
  [wasm, file] = [first, unsealedForWhoUsesIt(readOnly(all), vault, key, n)];
  if (!wasm.look_at_the_disk(BYTES)) throw new Error("It can't be read");
  return {
    upto: undefined,
    look(question) {
      const json = new TextEncoder().encode(JSON.stringify(question));
      bytes(wasm.inbox(json.length), json.length).set(json);
      const length = wasm.look(json.length);
      return JSON.parse(text(wasm.inbox(length), length));
    },
  };
}

async function lookHereWhileNobodyHasIt() {
  for (;;) {
    let isOver = false;
    const someoneHasIt = {}, found = await navigator.locks.request("frde_os", { mode: "shared", ifAvailable: true }, (free) => free ? copyOfTheDisk().catch((e) => e) : someoneHasIt);
    if (found === someoneHasIt) {
      await navigator.locks.request("frde_os", { mode: "shared" }, () => {});
      await new Promise((r) => setTimeout(r, UNTIL_A_PAGE_THAT_LOADS_AGAIN_HAS_IT_MS));
      continue;
    }
    const machine = new Promise((r) => (aMachineIsHere = r)).then(() => void (isOver = true));
    if (!found) isFrom("none");
    else {
      try {
        if (found instanceof Error) throw found;
        const looker = await Promise.race([lookerAt(found, () => isOver), machine]);
        if (looker && !isOver) {
          ofTheCopy = looker;
          isFrom("rest");
          askAllAgain();
        }
      } catch (e) {
        console.error(e);
        if (!isOver) isFrom("damaged");
      }
    }
    await machine;
  }
}

function look({ name: own, link }) {
  name = own;
  onmessage = ({ data }) => {
    if (data.ask) {
      asked.set(data.ask.n, data.ask);
      put(data.ask.n);
    } else if (data.enough && asked.delete(data.enough) && !ofTheCopy) tellTheMachine({ enough: { tab: name, n: data.enough } });
    else if (data.secret) tryToOpenItFromAnyTab(data.secret);
  };
  if (link) return followAnotherComputerAgainAndAgain(link);
  holdTheLockWhile(`frde_os tab ${name}`, {}, () => new Promise(() => {}));
  others.postMessage({ wants: "key" });
  lookHereWhileNobodyHasIt();
}
