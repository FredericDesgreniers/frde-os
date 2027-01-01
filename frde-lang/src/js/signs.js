const how_signs_look = `@layer signs{
is-coming{display:inline-block;width:4em;height:.8em;border-radius:.3em;background:currentColor;animation:is-coming .2s .15s both,is-coming-still 1.2s .35s infinite alternate}
is-coming[part]{display:block;margin-block:.6em;width:100%;height:4.4em;background:linear-gradient(currentColor 0 0) 0 .2em/60% .8em no-repeat,linear-gradient(currentColor 0 0) 0 1.8em/90% .8em no-repeat,linear-gradient(currentColor 0 0) 0 3.4em/75% .8em no-repeat}
:is(p,span,b,i,em,strong,small,button,a,label,h1,h2,h3,h4,h5,h6,td,th,dt)>is-coming[part]{display:inline-block;width:4em;height:.8em;margin:0;background:currentColor}
is-coming[part]~is-coming[part]{display:none}
[aria-busy=true]:not(input,textarea,select){opacity:.55;transition:opacity .2s .15s;cursor:progress}
[aria-busy=true] [aria-busy=true]{opacity:1}
is-lost{position:fixed;z-index:9;left:50%;bottom:1em;translate:-50%;padding:.5em 1em;border-radius:.6em;background:CanvasText;color:Canvas}
@keyframes is-coming{from{opacity:0}to{opacity:.16}}
@keyframes is-coming-still{from{opacity:.16}to{opacity:.07}}
@media(prefers-reduced-motion:reduce){is-coming{animation:is-coming .01s .15s both}}}`;
function new_signs() {
  let is_begun = false;
  const busy = new Set(), running = new Set();
  const made = (name, inside) => {
    if (!is_begun) {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(how_signs_look);
      document.adoptedStyleSheets.push(sheet);
      is_begun = true;
    }
    const e = document.createElement(name);
    e.append(...inside);
    return e;
  };
  const put = (n, e) => {
    if (n.sign_ !== OF_ROWS) return void (n.at_ = replace(n.at_, e));
    n.aside_?.remove();
    n.aside_ = e;
    n.at_.before(e);
  };
  return {
    go_(n) {
      n.aside_?.remove();
      n.aside_ = null;
    },
    comes_(n) {
      if (n.is_gone_ || n.x_ !== is_waiting || n.is_coming_ || n.sign_ === OF_AN_ATTRIBUTE) return;
      n.is_coming_ = true;
      const e = made("is-coming", []);
      e.setAttribute("aria-hidden", "true");
      if (n.sign_ >= OF_A_PART) e.setAttribute("part", "");
      put(n, e);
    },
    failed_(n, x) {
      if (n.is_gone_ || n.x_ !== x || !n.sign_ || n.sign_ === OF_AN_ATTRIBUTE) return;
      n.is_coming_ = false;
      const of = x.asked_, why = said(why_it_failed(x));
      const is_said = of?.said_by_ && of.said_by_ !== n && !of.said_by_.is_gone_ && of.said_by_.x_ === x;
      if (is_said) return void put(n, made("went-wrong", ["–"]));
      const again = document.createElement("button");
      again.type = "button";
      again.append("Try again");
      again.onclick = async () => {
        const done = this.runs_(again);
        this.look_();
        await ask_again(of);
        done();
        this.look_();
      };
      if (of) of.said_by_ = n;
      const e = made("went-wrong", of ? [why, " ", again] : [why]);
      e.setAttribute("role", "alert");
      put(n, e);
    },
    refused_(from, why) {
      const e = made("went-wrong", [why]);
      e.setAttribute("role", "alert");
      from?.isConnected ? from.after(e) : document.body.append(e);
      return e;
    },
    is_lost_(is) {
      const now = document.querySelector("is-lost");
      if (!is) return now?.remove();
      if (now) return;
      const e = made("is-lost", ["Not connected. Trying again…"]);
      e.setAttribute("role", "status");
      document.body.append(e);
    },
    runs_(e) {
      const one = { e_: e };
      if (e) running.add(one);
      return () => running.delete(one);
    },
    look_() {
      const now = new Set();
      running.forEach((one) => now.add(one.e_));
      for (const c of held) {
        if (c.sees_no_guesses_) continue;
        c.from_?.forEach((e) => now.add(e));
        for (const n of c.held_by_) {
          if (!n.sign_) continue;
          const e = current(n.at_), all = e.nodeType === 1 ? e : e.parentNode;
          const is_only_around = n.sign_ === OF_AN_ATTRIBUTE && e.firstChild;
          if (all?.nodeType === 1 && !is_only_around) now.add(all);
        }
      }
      busy.forEach((e) => {
        if (now.has(e)) return;
        busy.delete(e);
        e.removeAttribute("aria-busy");
      });
      now.forEach((e) => {
        if (busy.has(e) || e.hasAttribute("aria-busy")) return;
        if (!is_begun) made("is-coming", []);
        busy.add(e);
        e.setAttribute("aria-busy", "true");
      });
    },
  };
}
