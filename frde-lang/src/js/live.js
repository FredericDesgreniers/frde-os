// WHY: a name that ends in `_` is a part of something of ours, so it can be made short. All others belong to the browser.
const is_waiting = { wait_: 1 };
class Failure {
  constructor(why, asked) {
    this.why_ = why;
    this.asked_ = asked;
  }
}
const FRESH = 0, MAYBE = 1, OLD = 2;
const SHOWS = 1, ACTS = 2, ASKS = 3, CHOOSES = 4, WAITS = 5;
// WHY: only a page that asks something needs them.
let signs = null;
const NO_SIGN = 0, OF_AN_ATTRIBUTE = 1, OF_A_TEXT = 2, OF_A_PART = 3, OF_ROWS = 4;
let pressed = null;
const guessed = new Set();
class Change {
  constructor() {
    this.queue_ = [];
    this.choosers_ = [];
    this.touched_ = [];
    this.after_ = [];
    this.held_by_ = new Set();
    this.boundaries_ = new Set();
    this.rows_gone_ = new Set();
    this.became_ = null;
    this.landed_ = false;
    this.owners_ran_ = false;
    this.from_ = null;
  }
}
let made_so_far = 0;
class Live {
  constructor(f, v) {
    this.f_ = f;
    this.v = v;
    this.x_ = f ? is_waiting : null;
    this.state_ = f ? OLD : FRESH;
    this.nth_ = ++made_so_far;
    this.readers_ = null;
    this.reads_ = null;
    this.last_read_ = null;
    this.run_ = 0;
    this.runs_ = 0;
    this.worlds_ = null;
    this.own_ = null;
    this.kind_ = 0;
    this.act_ = null;
    this.sign_ = NO_SIGN;
    this.at_ = null;
    this.has_shown_ = false;
    this.same_ = null;
    this.has_ran_ = false;
    this.waits_to_act_ = false;
    this.flight_ = null;
    this.is_gone_ = false;
    this.born_ = world;
    this.up_ = owner;
    this.around_ = owner ? owner.around_ : nothing_around;
    this.extra_ = null;
  }
}
const nothing_around = { loading_: null, failed_: null, together_: null, has_: null };
let world = null, running = null, owner = null, owner_now = null;
let collecting = null, is_settling = false;
const held = new Set();
const waiting_changes = [];

function what_became_of(change) {
  while (change.became_) change = change.became_;
  return change;
}
function is_in(change, c) {
  return change !== null && what_became_of(change) === c;
}
function waits_to_land(n) {
  return n.born_ !== null && !what_became_of(n.born_).landed_;
}
function in_world(n, c) {
  if (c === null) return n;
  let o = n.worlds_;
  while (o && o.change_ !== c) o = o.next_;
  return o || (waits_to_land(n) && is_in(n.born_, c) ? n : null);
}
function own_in_world(n, c) {
  const there = in_world(n, c);
  if (there) return there;
  c.touched_.push(n);
  return (n.worlds_ = { change_: c, v: n.v, x_: n.x_, state_: n.state_, run_: n.run_, own_: null, has_ran_: false, flight_: n.flight_, next_: n.worlds_ });
}
function leave_world(n, r) {
  if (n.worlds_ === r) n.worlds_ = r.next_;
  else {
    let o = n.worlds_;
    while (o && o.next_ !== r) o = o.next_;
    if (o) o.next_ = r.next_;
  }
}
function is_seen_in(n, c) {
  return !n.is_gone_ && (!waits_to_land(n) || is_in(n.born_, c));
}

function note_read(n, by) {
  const last = by.last_read_;
  if (last && last.of_ === n) return;
  const next = last ? last.next_ : by.reads_;
  if (next && next.of_ === n) {
    next.run_ = by.runs_;
    by.last_read_ = next;
    return;
  }
  const l = { of_: n, by_: by, run_: by.runs_, next_: next, before_: null, after_: n.readers_, acted_on_: is_waiting };
  if (n.readers_) n.readers_.before_ = l;
  n.readers_ = l;
  if (last) last.next_ = l;
  else by.reads_ = l;
  by.last_read_ = l;
  if (!n.worlds_) return;
  for (let o = by.reads_; o; o = o.next_) if (o !== l && o.of_ === n) return;
  for (let o = n.worlds_; o; o = o.next_) {
    if (is_in(world, o.change_) || !is_seen_in(by, o.change_)) continue;
    old_in(by, o.change_);
    if (held.has(o.change_)) waiting_changes.push(o.change_);
  }
}
function forget_read(l) {
  if (l.before_) l.before_.after_ = l.after_;
  else l.of_.readers_ = l.after_;
  if (l.after_) l.after_.before_ = l.before_;
  if (!l.of_.readers_) l.of_.when_unread_?.();
}
function forget_reads(n) {
  for (let l = n.reads_; l; l = l.next_) forget_read(l);
  n.reads_ = null;
}
function forget_old_reads(n) {
  let before = null;
  for (let l = n.reads_; l; l = l.next_) {
    if (l.run_ === n.runs_) before = l;
    else {
      forget_read(l);
      if (before) before.next_ = l.next_;
      else n.reads_ = l.next_;
    }
  }
}
function queue(n, c) {
  if (n.kind_ === CHOOSES) c.choosers_.push(n);
  else if (n.kind_ && (n.kind_ === WAITS || !c.sees_no_guesses_)) c.queue_.push(n);
}
function mark(n, c, state, others = state, came_now = null) {
  for (let l = n.readers_; l; l = l.after_) {
    const m = l.by_;
    if (!is_seen_in(m, c)) continue;
    const there = in_world(m, c);
    if (!there) came_now?.add(m);
    const had = there && !came_now?.has(m);
    const r = there ?? own_in_world(m, c);
    const was = r.state_;
    r.state_ = Math.max(was, had ? state : others);
    if (there && was !== FRESH) continue;
    queue(m, c);
    if (m.kind_ === 0 || m.kind_ === ASKS) mark(m, c, MAYBE, MAYBE, came_now);
  }
}
function fresh(n) {
  let r = in_world(n, world);
  if (r === null) {
    if (n.state_ === FRESH) return n;
    r = own_in_world(n, world);
  }
  if (r.state_ === MAYBE) {
    for (let l = n.reads_; l && r.state_ === MAYBE; l = l.next_) if (l.of_.f_ && l.run_ >= r.run_) fresh(l.of_);
    if (r.state_ === MAYBE) r.state_ = FRESH;
  }
  if (r.state_ === OLD) run(n, r);
  // WHY: something that it read just now may have told it of a change. One that shows or acts is in the queue then.
  return r.state_ === FRESH || (n.kind_ && n.kind_ !== ASKS) ? r : fresh(n);
}
function run(n, r) {
  const was_running = running, was_owner = owner, was_now = owner_now;
  if (r.own_ && !n.stays_) {
    const own = r.own_;
    r.own_ = null;
    all_gone(own);
  }
  if (world && n.own_ && !n.stays_) world.owners_ran_ = true;
  running = owner = n;
  owner_now = r;
  r.run_ = ++n.runs_;
  n.last_read_ = null;
  r.state_ = FRESH;
  let v, x = null, is_same = false;
  const was_holder = holder, me = ++holders;
  holder = me;
  try {
    const guesses = n.guesses_ && see(n.guesses_);
    v = n.f_(r.v, r);
    guesses?.forEach((g) => (v = g(v)));
    is_same = r.x_ === null && (v === r.v || Boolean(n.same_?.(r.v, v)));
  } catch (e) {
    let_go(me);
    x = e === is_waiting || e instanceof Failure ? e : new Failure(e);
  }
  holder = was_holder;
  running = was_running;
  owner = was_owner;
  owner_now = was_now;
  r.has_ran_ = true;
  if (r === n && !n.worlds_) forget_old_reads(n);
  if (is_same) {
    if (!n.kind_) return;
    if (n.kind_ === ASKS) v = r.v;
  }
  if (x === null) r.v = v;
  r.x_ = x;
  if (n.kind_ === CHOOSES) return;
  for (let l = n.readers_; l; l = l.after_) {
    const m = l.by_;
    if (is_seen_in(m, world) && (in_world(m, world) ?? m).state_ === MAYBE) own_in_world(m, world).state_ = OLD;
  }
}
function read(n) {
  if (running) note_read(n, running);
  const r = n.f_ ? fresh(n) : in_world(n, world) || n;
  if (r.x_ !== null) {
    if (!running && owner?.f_) note_read(n, owner);
    throw r.x_;
  }
  return r;
}
function see(n) {
  return read(n).v;
}
// WHY: whoever looks at a value may still do so after another one took its place.
function get_at(n) {
  return new P([read(n).v], 0);
}
function quietly(f) {
  const before = running;
  running = null;
  try {
    return f();
  } finally {
    running = before;
  }
}

function named(n) {
  return n;
}
function made_from() {}
function belongs_here(n) {
  named(n);
  if (owner_now) (owner_now.own_ ??= []).push(n);
  return n;
}
function all_gone(all) {
  for (const n of all) {
    if (typeof n === "function") carefully(n);
    else gone(n);
  }
}
function gone(n) {
  if (n.is_gone_) return;
  n.is_gone_ = true;
  forget_reads(n);
  if (n.own_) all_gone(n.own_);
  for (let o = n.worlds_; o; o = o.next_) if (o.own_) all_gone(o.own_);
  n.when_gone_?.(n);
}
function on_gone(f) {
  belongs_here(f);
}
function carefully(f) {
  try {
    or_lets_go(f);
  } catch (e) {
    say_failure(e);
  }
}
function say_failure(e) {
  if (e instanceof Failure) e = e.why_;
  if (!(e instanceof Stop)) console.error(e instanceof P ? said(e) : e);
}

function signal(v) {
  return new Live(null, v);
}
function memo(f, same) {
  const n = belongs_here(new Live(f));
  n.same_ = same;
  return n;
}
function effect(f, act, kind, sign, at) {
  const n = belongs_here(new Live(f));
  n.kind_ = kind;
  n.sign_ = sign ?? NO_SIGN;
  n.at_ = at ?? null;
  n.act_ = act;
  first_run(n);
}
function in_a_change(f) {
  if (world) return f();
  const c = new Change();
  world = c;
  try {
    return f();
  } finally {
    world = null;
    waiting_changes.push(c);
    if (!is_settling) settle();
  }
}
function settled(n, r, c) {
  const { loading_: l, failed_: f } = n.around_;
  const waits = r.x_ === is_waiting;
  c.held_by_.delete(n);
  if (n.kind_ === WAITS) n.act_(r);
  if (n.kind_ > ACTS) return;
  if (l && !l.is_shown_) {
    c.boundaries_.add(l);
    if (waits) l.waits_.add(n);
  } else if (waits && n.kind_ === SHOWS) {
    if (signs && n.sign_ && !n.has_shown_) c.after_.push(() => signs.comes_(n));
    else c.held_by_.add(n);
  }
  if (waits) return;
  if (r.x_) {
    if (f) f.fails_(r.x_, c);
    else {
      c.after_.push(() => {
        say_failure(r.x_);
        signs?.failed_(n, r.x_);
      });
    }
  } else if (r === n) {
    if (n.kind_ === SHOWS) {
      n.has_shown_ = true;
      quietly(() => n.act_(n.v, undefined, n));
    }
    else {
      n.waits_to_act_ = true;
      c.after_.push(() => n.waits_to_act_ && act(n, n.v));
    }
  }
}
function is_news(n, before) {
  if (n.v === before && before !== undefined) return false;
  if (n.own_ || !n.reads_) return true;
  for (let l = n.reads_; l; l = l.next_) if (l.run_ >= n.run_ && l.of_.v !== l.acted_on_) return true;
  return false;
}
function act(n, v, before) {
  n.waits_to_act_ = false;
  n.has_shown_ = true;
  if (n.kind_ === ACTS) for (let l = n.reads_; l; l = l.next_) l.acted_on_ = l.of_.v;
  if (!n.is_gone_) carefully(() => n.act_(v, before, n));
}
function will_be_gone(n, c) {
  if (n.is_gone_) return true;
  if (!c.owners_ran_) return false;
  for (let m = n; m; m = m.up_) {
    if (c.rows_gone_.has(m)) return true;
    if (!m.up_) return false;
    if (waits_to_land(m) && is_in(m.born_, c)) continue;
    const r = in_world(m.up_, c);
    if (r && r !== m.up_ && r.has_ran_ && !m.stays_ && !m.up_.stays_) return true;
  }
  return false;
}
function collect(n) {
  const c = (collecting ??= (soon(settle), new Change()));
  if (pressed) (c.from_ ??= new Set()).add(pressed);
  for (const h of held) if (!h.sees_no_guesses_ && in_world(n, h)) join(h, c);
  return c;
}
function join(h, c) {
  held.delete(h);
  h.became_ = c;
  for (const n of h.touched_) {
    const old = in_world(n, h);
    if (!old && in_world(n, c) === n) c.touched_.push(n);
    if (!old || old === n) continue;
    const there = in_world(n, c);
    if (there) {
      if (old.own_) all_gone(old.own_);
      leave_world(n, old);
      if (n.f_) there.state_ = OLD;
    } else {
      old.change_ = c;
      c.touched_.push(n);
      if (n.f_) old.state_ = OLD;
    }
    queue(n, c);
  }
  for (const n of h.touched_) if (n.f_ && in_world(n, c)?.state_ === OLD) mark(n, c, MAYBE);
  // WHY: what was made in the one didn't hear of what had changed in the other before both became one.
  for (const n of [...c.touched_]) {
    for (let l = n.readers_; l; l = l.after_) if (is_in(l.by_.born_, c)) old_in(l.by_, c);
  }
  for (const n of h.held_by_) {
    own_in_world(n, c).state_ = OLD;
    c.queue_.push(n);
  }
  c.queue_.push(...h.queue_);
  c.choosers_.push(...h.choosers_);
  c.after_.push(...h.after_);
  h.boundaries_.forEach((b) => c.boundaries_.add(b));
  h.rows_gone_.forEach((b) => c.rows_gone_.add(b));
  c.owners_ran_ ||= h.owners_ran_;
  h.from_?.forEach((e) => (c.from_ ??= new Set()).add(e));
}
function put_in_world(n, v, c) {
  const r = own_in_world(n, c);
  r.v = v;
  r.x_ = null;
  mark(n, c, OLD);
}
function newest_world(n) {
  return [collecting, ...held].find((c) => c && !c.sees_no_guesses_ && in_world(n, c)) ?? null;
}
function newest_of(n) {
  return in_world(n, newest_world(n)) ?? n;
}
// WHY: where something is guessed, what it was told is somewhere else.
function written(n) {
  return n.written_ ?? n;
}
function give(n, v) {
  if (running) throw new Failure("A calculation can only read, and this one tried to change something");
  n = written(n);
  put_in_world(n, v, collect(n));
}
function newest_at(n) {
  return new P([newest_of(written(n)).v], 0);
}
function apart(f) {
  const c = new Change();
  f(c);
  waiting_changes.push(c);
  if (!is_settling) settle();
}
function old_in(n, c) {
  own_in_world(n, c).state_ = OLD;
  queue(n, c);
  mark(n, c, OLD);
}
function again(n) {
  if (n.is_gone_) return;
  for (const h of held) {
    if (!in_world(n, h)) continue;
    old_in(n, h);
    waiting_changes.push(h);
  }
  apart((c) => is_seen_in(n, c) && old_in(n, c));
}

function settle() {
  if (is_settling) return;
  is_settling = true;
  let rounds = 0;
  try {
    while (collecting || waiting_changes.length) {
      if (++rounds > 1e5) throw new Error("effects change what they ask for, without an end");
      const c = waiting_changes.shift() ?? collecting;
      if (c === collecting) collecting = null;
      if (!c.landed_ && !c.became_) go_on(c);
    }
  } finally {
    is_settling = false;
  }
  signs?.look_();
}
// WHY: whoever asked "is it this one?" only hears of a change from the one that chooses, so nothing may run before that one has.
function choose_first(c) {
  for (const n of c.choosers_) fresh(n);
  c.choosers_ = [];
}
function go_on(c) {
  world = c;
  while (choose_first(c), c.queue_.length) {
    const all = c.queue_.sort((a, b) => a.nth_ - b.nth_);
    c.queue_ = [];
    for (const n of all) {
      choose_first(c);
      if (will_be_gone(n, c)) continue;
      const r = own_in_world(n, c);
      if (r.state_ === FRESH && !(r.x_ === is_waiting)) continue;
      const had_ran = r.has_ran_;
      r.has_ran_ = false;
      fresh(n);
      if (r.has_ran_) settled(n, r, c);
      r.has_ran_ ||= had_ran;
    }
  }
  world = null;
  for (const n of c.held_by_) if (will_be_gone(n, c)) c.held_by_.delete(n);
  if (c.held_by_.size) held.add(c);
  else if (c.sees_no_guesses_) only_looked(c);
  else land(c);
  for (const n of c.touched_) n.extra_?.forEach((f) => f(n));
}
// WHY: what is there without guesses isn't what the page has while others still guess.
function only_looked(c) {
  held.delete(c);
  c.landed_ = true;
  for (const n of c.touched_) {
    const r = in_world(n, c);
    if (!r || r === n) continue;
    leave_world(n, r);
    if (r.own_) all_gone(r.own_);
  }
}
function land(c) {
  held.delete(c);
  c.landed_ = true;
  const acts = [], left = [], stood = new Set();
  for (const n of c.touched_) {
    const r = in_world(n, c);
    if (!r || r === n) continue;
    leave_world(n, r);
    if (n.is_gone_) continue;
    if (n.f_ && r.state_ === FRESH && (!r.has_ran_ || (n.kind_ === 0 && r.v === n.v && r.x_ === null && n.x_ === null))) stood.add(n);
    const before = n.v;
    n.v = r.v;
    n.x_ = r.x_;
    n.state_ = r.state_ === FRESH ? FRESH : OLD;
    n.flight_ = r.flight_;
    n.run_ = r.run_;
    if (!r.has_ran_) continue;
    if (!n.stays_) {
      if (n.own_) left.push(n.own_);
      n.own_ = r.own_;
    }
    if (!n.worlds_ && r.run_ === n.runs_) forget_old_reads(n);
    if ((n.kind_ === SHOWS || n.kind_ === ACTS) && r.x_ === null) acts.push([n, r.v, before]);
  }
  const others = new Set([...held, ...waiting_changes, collecting]);
  // WHY: what goes can change something, and that is a change of its own, after all of this.
  left.forEach(all_gone);
  for (const h of others) {
    if (!h || h.landed_ || h.became_) continue;
    // WHY: what was made in the one that lands didn't see what this one has.
    for (const n of [...h.touched_]) {
      if (in_world(n, h) === n || !in_world(n, h)) continue;
      for (let l = n.readers_; l; l = l.after_) if (is_in(l.by_.born_, c) && !in_world(l.by_, h)) old_in(l.by_, h);
    }
    const came_now = new Set();
    for (const n of c.touched_) {
      if (stood.has(n)) continue;
      const was_there = n.f_ && in_world(n, h) && !came_now.has(n);
      if (was_there) old_in(n, h);
      // WHY: all others see what just landed, and have already worked it out.
      else mark(n, h, OLD, MAYBE, came_now);
    }
    if (held.has(h) && (h.queue_.length || h.choosers_.length)) waiting_changes.push(h);
  }
  acts.sort((a, b) => a[0].kind_ - b[0].kind_ || a[0].nth_ - b[0].nth_);
  // WHY: what it looked at can land after it.
  for (const [n, v, before] of acts.filter(([n, , before]) => n.kind_ === SHOWS || is_news(n, before))) act(n, v, before);
  for (const b of c.boundaries_) b.look_();
  for (const f of c.after_) carefully(f);
}

function look_later(n, f) {
  (n.extra_ ??= []).push(f);
  if (waits_to_land(n)) what_became_of(n.born_).touched_.push(n);
}
// WHY: a value of ours can wait for an answer that depends on it. A newer one next to it would wait as well, and whichever landed last would stay.
function put_instead(n, v) {
  apart((c) => {
    const others = [];
    for (let o = n.worlds_; o; o = o.next_) if (!o.change_.sees_no_guesses_) others.push(o.change_);
    others.forEach((h) => join(h, c));
    put_in_world(n, v, c);
  });
}
function told_apart(v, x = null) {
  const n = signal(v);
  n.x_ = x;
  n.born_ = null;
  let told = x ?? v;
  return [n, (v) => {
    if (n.is_gone_ || Object.is(told, v)) return;
    told = v;
    put_instead(n, v);
  }];
}
function newest(n) {
  if (!n.newest_) {
    const look = () => {
      const before = world;
      world = newest_world(n);
      const r = fresh(n);
      world = before;
      return r;
    };
    const { v: v, x_: x } = look();
    const [m, tell] = told_apart(v, x);
    n.newest_ = m;
    look_later(n, () => {
      const r = look();
      if (r.x_ === null) tell(r.v);
    });
  }
  return n.newest_;
}
function is_changing(n) {
  if (!n.is_changing_) {
    const look = () => [...held].some((h) => !h.sees_no_guesses_ && in_world(n, h)?.x_ === is_waiting);
    const [m, tell] = told_apart(look());
    n.is_changing_ = m;
    look_later(n, () => tell(look()));
  }
  return n.is_changing_;
}

function ask(question, answer, same_question, same, shape) {
  const q = memo(question, same_question);
  const n = belongs_here(new Live((_, r) => {
    const v = see(q);
    let f = n.flights_.find((f) => (same_question ? same_question(f.q_, v) : f.q_ === v));
    if (!f) {
      n.flights_.push((f = { q_: v, v: undefined, x_: is_waiting, nth_: 0, own_: null }));
      take_off(n, f);
    }
    r.flight_ = f;
    if (f.x_) throw f.x_;
    return f.v;
  }));
  signs ??= new_signs();
  n.flights_ = [];
  n.answer_ = answer;
  n.shape_ = shape;
  n.same_ = same;
  n.kind_ = ASKS;
  n.when_gone_ = () => n.flights_.forEach(stop_flight);
  look_later(n, forget_flights);
  in_a_change(() => run(n, n));
  return n;
}
function answered() {}
function hear(question, begin, same_question, same) {
  return ask(question, (q, tell) => void begin(q, tell), same_question, same, null);
}
function stop_flight(f) {
  f.nth_++;
  const own = f.own_;
  f.own_ = null;
  if (own) all_gone(own);
}
function forget_flights(n) {
  n.flights_ = n.flights_.filter((f) => {
    let is_asked = n.flight_ === f;
    for (let o = n.worlds_; o; o = o.next_) is_asked ||= o.flight_ === f;
    if (!is_asked) stop_flight(f);
    return is_asked;
  });
}
function take_off(n, f) {
  stop_flight(f);
  const nth = f.nth_;
  const tell = (v, x) => {
    if (f.nth_ !== nth) return;
    f.v = v;
    f.x_ = x;
    answered(n, f);
    again(n);
  };
  const before = [running, owner, owner_now, world];
  running = world = null;
  owner = n;
  owner_now = f;
  try {
    return or_lets_go(() => n.answer_(f.q_, (v) => tell(v, null)))?.then((v) => tell(v, null), (e) => tell(undefined, failure_of(e, n)));
  } catch (e) {
    soon(() => tell(undefined, failure_of(e, n)));
  } finally {
    [running, owner, owner_now, world] = before;
  }
}
function failure_of(e, n) {
  return e instanceof Failure ? new Failure(e.why_, n) : new Failure(e, n);
}
function ask_again(n) {
  const f = !n.is_gone_ && newest_of(n).flight_;
  return f ? take_off(n, f) : Promise.resolve();
}

function is_the_one(n, key_of_value, key) {
  const s = (n.chooser_of_ ??= chooser(n, key_of_value));
  const known = s.by_key_.get(key);
  if (known) return known;
  const m = new Live(() => {
    // WHY: were there two for one key, two changes that wait could make each other's anew without an end.
    const first = s.by_key_.get(key) ?? m;
    if (first !== m) return see(first);
    try {
      return see(s) === key;
    } finally {
      s.by_key_.set(key, m);
    }
  });
  m.born_ = m.up_ = null;
  m.when_unread_ = () => {
    if (m.worlds_) return;
    if (s.by_key_.get(key) === m) s.by_key_.delete(key);
    forget_reads(m);
    m.state_ = OLD;
  };
  return m;
}
function chooser(n, key_of_value) {
  const s = new Live((had, r) => {
    // WHY: outside of a change, as in what someone clicks on, nobody is to be shown anything because of it.
    const tell = (m) => m && (world ? old_in(m, world) : (m.state_ = OLD));
    const tell_all = () => s.by_key_.forEach(tell);
    const had_none = r.x_ !== null || s.x_ !== null;
    try {
      const now = key_of_value(see(n));
      const those = new Set([had, now, s.v]);
      if (had_none) tell_all();
      else if (those.size > 1) those.forEach((k) => tell(s.by_key_.get(k)));
      return now;
    } catch (e) {
      tell_all();
      throw e;
    }
  });
  s.born_ = s.up_ = null;
  s.kind_ = CHOOSES;
  s.by_key_ = new Map();
  return s;
}
function field(n, name, part, same) {
  let m = n.fields_;
  while (m && m.name_of_field_ !== name) m = m.next_field_;
  if (!m) {
    m = new Live(() => at(part(get_at(n))));
    m.name_of_field_ = name;
    m.next_field_ = n.fields_;
    n.fields_ = m;
    m.born_ = m.up_ = null;
    m.same_ = same;
  }
  return m;
}

function at_part(n, name, part, same) {
  return running ? get_at(field(n, name, part, same)) : part(get_at(n));
}

function guess(n, g) {
  if (!n.guesses_) {
    if (!n.f_) {
      const m = (n.written_ = signal(n.v));
      m.born_ = n.born_;
      for (let o = n.worlds_; o; o = o.next_) {
        own_in_world(m, o.change_).v = o.v;
        o.state_ = OLD;
      }
      n.f_ = () => see(m);
      note_read(m, n);
    }
    n.guesses_ = signal([]);
    n.guesses_.born_ = n.born_;
    note_read(n.guesses_, n);
  }
  const m = n.guesses_;
  const turn = (f) => {
    const all = f(newest_of(m).v);
    for (const h of [...held, ...waiting_changes]) if (h.sees_no_guesses_ && !in_world(m, h)) put_in_world(m, [], h);
    put_instead(m, all);
    guessed.add(m);
  };
  turn((all) => [...all, g]);
  return () => turn((all) => all.filter((o) => o !== g));
}
function new_guesses() {
  const all = [];
  signs ??= new_signs();
  all.from_ = pressed;
  all.done_ = signs?.runs_(pressed);
  return all;
}
function add_guess(all, n, g) {
  all.push(guess(n, g));
}
function end_guesses(all) {
  all.done_?.();
  all.splice(0).forEach((f) => f());
}
function until(f) {
  return new Promise((done, fails) => {
    const c = new Change();
    c.sees_no_guesses_ = true;
    world = c;
    const n = new Live(f);
    world = null;
    n.kind_ = WAITS;
    n.up_ = null;
    c.held_by_.add(n);
    c.queue_.push(n);
    n.act_ = (r) => {
      if (r.x_ === is_waiting || (r.x_ === null && !r.v)) return c.held_by_.add(n);
      gone(n);
      if (r.x_) fails(r.x_);
      else done();
    };
    for (const m of guessed) {
      // WHY: an end may still wait to land, and until then the guess is there.
      if (m.v.length || newest_of(m).v.length) put_in_world(m, [], c);
      else guessed.delete(m);
    }
    waiting_changes.push(c);
    if (!is_settling) settle();
  });
}

function first_run(n) {
  in_a_change(() => {
    run(n, n);
    settled(n, n, world);
  });
}
function shown(make, more, at, choose) {
  at ??= new_nothing();
  const n = belongs_here(new Live(() => {
    const v = choose?.();
    made_from(v);
    return quietly(() => make(v));
  }));
  n.kind_ = SHOWS;
  n.sign_ = OF_A_PART;
  n.at_ = at;
  n.act_ = (node) => (n.at_ = replace(n.at_, node));
  if (more) n.around_ = { ...n.around_, ...more };
  first_run(n);
  return at;
}
function one_of(at, which, make) {
  const m = memo(which);
  shown(make, null, at, () => see(m));
}
function to_find_again(node) {
  return node;
}
function loading(instead, make) {
  const t = owner?.around_.together_;
  const first = new_nothing();
  let content, is_gone = false;
  instead = to_find_again(instead);
  const l = {
    waits_: new Set(),
    is_shown_: false,
    is_ready_() {
      l.waits_.forEach((n) => (n.is_gone_ || n.x_ !== is_waiting) && l.waits_.delete(n));
      return l.waits_.size === 0;
    },
    show_(is_ready) {
      l.is_shown_ ||= is_ready;
      const was = current(first);
      first.now_ = replace(first, is_ready ? content : instead);
      // WHY: what was shown instead can still change, and that isn't for what has taken its place.
      if (was !== first) was.now_ = null;
    },
    look_: () => is_gone || (t ? t.look_() : l.show_(l.is_ready_())),
  };
  t?.all_.add(l);
  on_gone(() => {
    is_gone = true;
    if (!t) return;
    t.all_.delete(l);
    t.look_();
  });
  in_a_change(() => {
    world.boundaries_.add(l);
    content = shown(make, { loading_: l, together_: null });
  });
  return first;
}
function together(in_order, make) {
  const t = {
    all_: new Set(),
    look_() {
      let before = in_order || [...t.all_].every((l) => l.is_shown_ || l.is_ready_());
      for (const l of t.all_) if (!l.is_shown_) l.show_((before &&= l.is_ready_()));
    },
  };
  return shown(make, { together_: t });
}
function with_failures(instead, make) {
  const why = signal(null);
  const outer = owner?.around_.failed_;
  const f = {
    fails_(x, c) {
      if ((in_world(why, c) ?? why).v === null) put_in_world(why, x, c);
    },
  };
  const try_again = (x) => {
    if (x.asked_) ask_again(x.asked_);
    give(why, null);
  };
  return shown((x) => {
    // WHY: what is shown instead can fail too, and that is for the next one around.
    owner.around_ = { ...owner.around_, failed_: x === null ? f : outer };
    return x === null ? make() : instead(x, () => try_again(x));
  }, { failed_: f }, null, () => see(why));
}
function around(key, v, make) {
  return shown(make, { has_: { key_: key, v: v, next_: owner?.around_.has_ } });
}
function from_around(key) {
  let h = owner?.around_.has_;
  while (h && h.key_ !== key) h = h.next_;
  return h ? new P(h, "v") : nowhere;
}

function rows(at, items, key, make, same) {
  const is_same = (a, b) => a === b || Boolean(same?.(a, b));
  const n = belongs_here(new Live((had, r) => {
    const all = items();
    const quick = (o, v) => (key ? o.key_ === key(v) : is_same(o.v, v));
    const landed = r === n ? had : n.v;
    const now = new Array(all.w);
    let i = 0, end = all.w, old = landed, old_end = old.length;
    const use = (i, o) => {
      now[i] = o;
      const m = written(o);
      if (key && !is_same((in_world(m, world) ?? m).v, all_at(i))) put_in_world(m, all_at(i), world);
    };
    const all_at = (i) => all.o[all.k + i];
    for (;;) {
      while (i < end && i < old_end && quick(old[i], all_at(i))) use(i, old[i++]);
      while (i < end && i < old_end && quick(old[old_end - 1], all_at(end - 1))) use(--end, old[--old_end]);
      if (Math.min(end, old_end) - i < 2 || !quick(old[i], all_at(end - 1)) || !quick(old[old_end - 1], all_at(i))) break;
      use(--end, old[i]);
      use(i++, old[--old_end]);
    }
    old = old.slice(i, old_end);
    if (had !== landed) old.push(...had.filter((o) => waits_to_land(o) && !o.is_gone_));
    const by_key = key && new Map(old.toReversed().map((o) => [o.key_, o]));
    const left = new Set(old);
    for (; i < end; i++) {
      const v = all_at(i);
      let found;
      if (key) found = by_key.get(key(v));
      else for (const o of left) if (quick(o, v)) { found = o; break; }
      if (found && left.delete(found)) use(i, found);
      else now[i] = row(n, v, key, make);
    }
    if (world?.rows_gone_.size) {
      // WHY: what is in a row that will be gone isn't worked out any more, and it can come back before that.
      if (now.filter((o) => world.rows_gone_.delete(o)).length) for (const m of world.touched_) if (in_world(m, world)?.state_) queue(m, world);
    }
    for (const o of left) {
      if (waits_to_land(o)) gone(o);
      else {
        world.rows_gone_.add(o);
        world.owners_ran_ = true;
      }
    }
    return now;
  }, []));
  n.kind_ = SHOWS;
  let placed = [];
  n.sign_ = OF_ROWS;
  n.at_ = at;
  n.act_ = (now) => {
    signs?.go_(n);
    place_rows(at, now, placed);
    placed = now;
  };
  n.when_gone_ = () => {
    n.v.forEach(gone);
    for (let o = n.worlds_; o; o = o.next_) o.v.forEach(gone);
  };
  first_run(n);
}
function row(n, v, key, make) {
  const o = new Live(null, v);
  const was_running = running, was_owner = owner, was_now = owner_now;
  o.up_ = n;
  o.stays_ = true;
  o.key_ = key?.(v);
  named(o);
  running = null;
  owner = owner_now = o;
  try {
    o.node_ = make(o);
  } finally {
    running = was_running;
    owner = was_owner;
    owner_now = was_now;
  }
  return o;
}
function begin_of_row(o) {
  const node = current(o.node_);
  return node.first_ ?? node;
}
function place_row(o, inside, next) {
  const node = current(o.node_);
  if (node.nextSibling !== next) place(node, inside, next);
}
// WHY: most changes leave nearly all rows where they are, and two that change places are seen from both ends.
function place_rows(at, now, had) {
  const inside = at.parentNode;
  let i = 0, end = now.length, old_end = had.length;
  const next_of_all = () => (end < now.length ? begin_of_row(now[end]) : at);
  for (;;) {
    while (i < end && i < old_end && now[i] === had[i]) i++;
    while (i < end && i < old_end && now[end - 1] === had[old_end - 1]) end--, old_end--;
    if (Math.min(end, old_end) - i < 2 || now[end - 1] !== had[i] || now[i] !== had[old_end - 1]) break;
    const next = next_of_all();
    place_row(now[i], inside, begin_of_row(had[i]));
    place_row(had[i++], inside, next);
    end--;
    old_end--;
  }
  if (i < end || i < old_end) place_other_rows(next_of_all(), inside, now.slice(i, end), had.slice(i, old_end));
}
function place_other_rows(at, inside, now, had) {
  const stay = new Set(had.length ? now : []);
  const nth = new Map();
  if (now.length === 0 && had.length > 0 && inside.childNodes.length === had.length + 1) inside.replaceChildren(at);
  for (const o of had) {
    if (stay.has(o)) nth.set(o, nth.size);
    else {
      take_out(current(o.node_));
      gone(o);
    }
  }
  const keep = longest_in_order(nth.size ? now.map((o) => nth.get(o) ?? -1) : []);
  // WHY: a `<select>` chooses what is put in it first, so that has to be the first one.
  if (!nth.size && now.length && current(now[0].node_).parentNode !== inside) {
    const all = new_many();
    for (const o of now) place(current(o.node_), all, null);
    return place(all, inside, at);
  }
  let next = at;
  for (let i = now.length - 1; i >= 0; i--) {
    const node = current(now[i].node_);
    if (!keep.has(i) && node.nextSibling !== next) place(node, inside, next);
    next = node.first_ ?? node;
  }
}
function longest_in_order(all) {
  const ends = [], before = [];
  all.forEach((v, i) => {
    if (v < 0) return;
    let a = 0, b = ends.length;
    while (a < b) {
      const m = (a + b) >> 1;
      if (all[ends[m]] < v) a = m + 1;
      else b = m;
    }
    before[i] = ends[a - 1];
    ends[a] = i;
  });
  const keep = new Set();
  for (let i = ends.at(-1); i !== undefined; i = before[i]) keep.add(i);
  return keep;
}
