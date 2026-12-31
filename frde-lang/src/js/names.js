// WHY: a server and a browser run the same program, so what is made as the same nth thing by the same one is the same on both.
let top_of_all = null;
function next_name() {
  const n = owner, r = owner_now;
  if (r.named_in_ !== n.runs_) {
    r.named_in_ = n.runs_;
    r.names_ = 0;
  }
  // WHY: a part that fails is there first, and what is shown instead of it is another thing.
  return `${n.name_}${n.is_instead_ ? "!" : ""}.${(r.names_++).toString(36)}`;
}
function named(n) {
  if (owner_now && typeof n !== "function" && owner.name_ !== undefined) n.name_ = next_name();
  return n;
}
function under_a_top(top, f) {
  const before = [running, owner, owner_now, world];
  running = world = null;
  top.name_ = "";
  owner = owner_now = top;
  try {
    return f();
  } finally {
    [running, owner, owner_now, world] = before;
  }
}
