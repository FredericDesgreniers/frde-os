use crate::{ast::*, lex::*, mac::*, parse::*, util::*};
use std::fmt::Write;

struct Tag {
    name: String,
    fixed: String,
    given: Vec<Given>,
    inside: Vec<Inside>,
}
struct Given {
    name: String,
    value: L<Expr>,
    is_live: bool,
    takes_the_event: bool,
}
enum Inside {
    Text(String),
    Tag(Tag),
    Value { value: L<Expr>, is_live: bool, makes_tags: bool },
    OneOf(L<Expr>),
    Each(L<Pat>, L<Expr>, L<Block>),
}
const MEAN_SOMETHING: [&str; 3] = ["on", "class", "style"];
const ARE_ADDRESSES: [&str; 6] = ["href", "src", "action", "formaction", "data", "xlink:href"];
pub const HAVE_NO_INSIDE: [&str; 9] = ["area", "br", "col", "hr", "img", "input", "link", "meta", "source"];

// WHY: in these an attribute gets a value that names one of the others, or says where the program of the page is from.
fn runs_what_it_is_given(tag: &str, name: &str) -> bool {
    match tag {
        "script" => true,
        "base" => name == "href",
        "set" | "animate" => matches!(name, "attributename" | "to" | "from" | "by" | "values"),
        _ => false,
    }
}
// WHY: a browser takes capitals in the name of an attribute for small letters.
fn is_an_address(name: &str) -> bool {
    ARE_ADDRESSES.iter().any(|a| a.eq_ignore_ascii_case(name))
}
fn has_another_way(name: &str) -> Option<&'static str> {
    match name.to_ascii_lowercase().as_str() {
        "srcdoc" => Some("make the page in there with tags of its own"),
        "style" => Some("write `style:` and the name of one style"),
        n if n.starts_with("on") && !n.contains(':') => Some("write `on:` and what happens"),
        _ => None,
    }
}
fn escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}
fn is_component(name: &str) -> bool {
    name.rsplit("::").next().unwrap().starts_with(|c: char| c.is_ascii_uppercase())
}
// WHY: what calls nothing can't ask a signal, so it stays what it is.
fn calls_something(toks: &[Token]) -> bool {
    toks.windows(2).any(|t| t[1].t == T::P(P::LParen) && match t[0].t { T::Ident => !is_keyword(t[0].sym), T::P(P::Gt | P::RParen | P::RBrack) => true, _ => false })
}
struct Lines {
    looks: String,
    does: String,
    w: SourceWithNodes,
    count: usize,
    at: Span,
}
impl Lines {
    fn new(at: Span) -> Self {
        Lines { looks: String::new(), does: String::new(), w: SourceWithNodes { text: String::new(), nodes: vec![] }, count: 0, at }
    }
    fn name(&mut self) -> (String, String) {
        self.count += 1;
        let name = Name { sym: sym(&format!("node{}'", self.count)), expansion: ONLY_THE_COMPILER_WROTE_IT, span: self.at };
        let pat = self.w.node(ParsedNode::Pat(keep(Pat { kind: PatKind::Bind { by_ref: None, mutable: false, name, sub: None }, span: self.at })));
        let path = keep(Path { segs: keep_all(vec![Seg { name, args: None }]), of: None, global: false, span: self.at });
        (pat, self.w.node(ParsedNode::Path(path)))
    }
    fn expr(&mut self, e: L<Expr>) -> String {
        self.w.node(ParsedNode::Expr(e))
    }
    fn block(&mut self, b: L<Block>) -> String {
        self.w.node(ParsedNode::Block(b))
    }
    // WHY: everything is looked for before anything is filled in, because that changes how many there are.
    fn tag(&mut self, t: &Tag, me: &str, html: &mut String) {
        write!(html, "<{}{}>", t.name, t.fixed).unwrap();
        // WHY: a browser only takes the value of a `<select>` that one of its options has, so they have to be there first.
        let mut when_filled = String::new();
        for g in &t.given {
            let e = self.expr(g.value);
            let (what, name) = g.name.split_once(':').filter(|(w, _)| MEAN_SOMETHING.contains(w)).unwrap_or(("set", &g.name));
            let what = if what == "set" && is_an_address(name) { "address" } else if (&*t.name, what, name) == ("select", "set", "value") { "choice" } else { what };
            let named = format!("::web::literal({name:?})");
            let line = match what {
                "on" if g.takes_the_event => format!("::web::on_event({me}, {named}, {e});"),
                "on" => format!("::web::on({me}, {named}, {e});"),
                "set" if name == "with_node" => format!("::web::with_node({me}, {e});"),
                _ if g.is_live => format!("::web::live_{what}({me}, {named}, || {e});"),
                _ => format!("::web::{what}({me}, {named}, &{e});"),
            };
            if what == "choice" { &mut when_filled } else { &mut self.does }.push_str(&line);
        }
        let is_alone = matches!(t.inside[..], [Inside::Value { .. } | Inside::OneOf(_) | Inside::Each(..)]);
        self.inside_of(&t.inside, me, html, is_alone);
        self.does.push_str(&when_filled);
        if !HAVE_NO_INSIDE.contains(&t.name.as_str()) {
            write!(html, "</{}>", t.name).unwrap();
        }
    }
    fn inside_of(&mut self, all: &[Inside], me: &str, html: &mut String, is_alone: bool) {
        let mut n = 0;
        let mut last_was_text = false;
        for i in all {
            if let Inside::Text(s) = i {
                n += !last_was_text as usize;
                last_was_text = true;
                html.push_str(&escaped(s));
                continue;
            }
            last_was_text = false;
            let has_to_be_found = !matches!(i, Inside::Tag(t) if t.never_changes());
            let mut it = String::new();
            if has_to_be_found {
                let (pat, name) = self.name();
                self.looks.push_str(&if is_alone { format!("let {pat} = ::web::alone_inside({me});") } else { format!("let {pat} = ::web::inside({me}, {n});") });
                it = name;
            }
            n += 1;
            if let Inside::Tag(t) = i {
                self.tag(t, &it, html);
                continue;
            }
            // WHY: most values are text, and then nothing has to be made for them. Next to other text it would become a part of that.
            html.push_str(if is_alone && matches!(i, Inside::Value { .. }) { " " } else { "<!>" });
            let line = self.fill(i, &it);
            self.does.push_str(&line);
        }
    }
    fn fill(&mut self, i: &Inside, it: &str) -> String {
        match i {
            Inside::Value { value, is_live, makes_tags } => {
                let e = self.expr(value);
                if *is_live { format!("::web::{}({it}, || {e});", if *makes_tags { "put_made" } else { "put_live" }) } else { format!("::web::put({it}, &{e});") }
            }
            Inside::OneOf(e) => self.one_of(e, it),
            Inside::Each(p, of, b) => {
                let (p, of, b) = (self.w.node(ParsedNode::Pat(p)), self.expr(of), self.block(b));
                format!("::web::each({it}, || {of}, |{p}| ::web::made({b}));")
            }
            Inside::Text(_) | Inside::Tag(_) => unreachable!(),
        }
    }
    // WHY: which one it is and what is in there are apart, so that it's only made again when it's another one.
    fn one_of(&mut self, e: L<Expr>, it: &str) -> String {
        let (mut which, mut makes) = (String::new(), String::new());
        if let ExprKind::Match(of, ways) = e.kind {
            for (n, a) in ways.iter().enumerate() {
                let (pat, guard) = (self.w.node(ParsedNode::Pat(a.pat)), a.guard.map_or(String::new(), |g| format!("if {}", self.expr(g))));
                write!(which, "{pat} {guard} => {n},").unwrap();
                let b = self.expr(a.body);
                write!(makes, "{} => ::web::way(|| {b}),", if n + 1 == ways.len() { "_".to_string() } else { n.to_string() }).unwrap();
            }
            let of = self.expr(of);
            let (pat, way) = self.name();
            return format!("::web::one_of({it}, || match {of} {{ {which} }}, |{pat}: usize| match {way} {{ {makes} }});");
        }
        let mut n = 0;
        let mut next = Some(e);
        while let Some(e) = next {
            next = None;
            let b = if let ExprKind::If(c, then, els) = e.kind {
                let c = self.expr(c);
                write!(which, "if {c} {{ {n} }} else ").unwrap();
                next = els;
                self.block(then)
            } else {
                write!(which, "{{ {n} }}").unwrap();
                self.expr(e)
            };
            let is_last = next.is_none() && !matches!(e.kind, ExprKind::If(..));
            write!(makes, "{} => ::web::way(|| {b}),", if is_last { "_".to_string() } else { n.to_string() }).unwrap();
            n += 1;
        }
        if which.ends_with("else ") {
            write!(which, "{{ {n} }}").unwrap();
            makes.push_str("_ => ::web::made(()),");
        }
        let (pat, way) = self.name();
        format!("::web::one_of({it}, || {which}, |{pat}: usize| match {way} {{ {makes} }});")
    }
}
const END_A_PARAGRAPH: &str = " address article aside blockquote center dd details dialog dir div dl dt fieldset figcaption figure footer form h1 h2 h3 h4 h5 h6 header hgroup hr li main menu nav ol p pre search section summary table ul ";
// WHY: `<a>`, `<style>`, `<title>` and `<script>` are in both, so these are only drawn with one of the others in them.
const ARE_DRAWN: &str = " animate animatemotion animatetransform circle clippath defs desc ellipse filter foreignobject g image line lineargradient marker mask metadata mpath path pattern polygon polyline radialgradient rect set stop switch symbol text textpath tspan use view ";
fn part(what: &str, html: &str, is_drawn: bool) -> String {
    if is_drawn { format!("::web::drawn_{what}({:?})", format!("<svg>{html}</svg>")) } else { format!("::web::page_{what}({html:?})") }
}
impl Tag {
    fn is_drawn(&self) -> bool {
        let is_in_both = matches!(self.name.as_str(), "a" | "style" | "title" | "script");
        self.name.starts_with("fe") && !self.name.contains('-') || ARE_DRAWN.contains(&format!(" {} ", self.name)) || is_in_both && self.inside.iter().any(|i| matches!(i, Inside::Tag(t) if t.is_drawn()))
    }
    fn what_ends_a_paragraph(&self) -> Option<&str> {
        self.inside.iter().find_map(|i| match i {
            Inside::Tag(t) if END_A_PARAGRAPH.contains(&format!(" {} ", t.name)) => Some(&*t.name),
            Inside::Tag(t) if !matches!(t.name.as_str(), "button" | "object" | "foreignobject") => t.what_ends_a_paragraph(),
            _ => None,
        })
    }
    fn never_changes(&self) -> bool {
        self.given.is_empty() && self.inside.iter().all(|i| match i {
            Inside::Text(_) => true,
            Inside::Tag(t) => t.never_changes(),
            _ => false,
        })
    }
}
fn gives_a_name(p: &Pat) -> bool {
    match p.kind {
        PatKind::Bind { name, .. } => !name.sym.str().starts_with(|c: char| c.is_ascii_uppercase()),
        PatKind::Wild | PatKind::Rest | PatKind::Lit(_) | PatKind::Range(..) | PatKind::Path(_) => false,
        PatKind::Ref(p, _) => gives_a_name(p),
        PatKind::Tuple(l) | PatKind::TupleStruct(_, l) | PatKind::Slice(l) | PatKind::Or(l) => l.iter().any(gives_a_name),
        PatKind::Struct(_, l, _) => l.iter().any(|f| gives_a_name(&f.1)),
    }
}
fn has_a_pattern(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::If(c, _, els) if has_let(c) || els.is_some_and(has_a_pattern))
}
// WHY: what the ways of an `if` or a `match` make can be different, as a tag and a text, but it needs one type.
fn each_way_makes_html(e: &Expr, w: &mut dyn FnMut(ParsedNode) -> L<Block>) -> Expr {
    match e.kind {
        ExprKind::If(c, then, els) => {
            let nothing = keep(Block { stmts: &[], value: None, items: &[], span: e.span, end: e.span });
            let els = match els {
                Some(e) => each_way_makes_html(e, w),
                None => Expr { kind: ExprKind::Block(w(ParsedNode::Block(nothing)), None), span: e.span },
            };
            Expr { kind: ExprKind::If(c, w(ParsedNode::Block(then)), Some(keep(els))), span: e.span }
        }
        ExprKind::Block(b, None) => Expr { kind: ExprKind::Block(w(ParsedNode::Block(b)), None), span: e.span },
        ExprKind::Match(of, ways) => {
            let ways: Vec<Arm> = ways.iter().map(|a| Arm { body: keep(Expr { kind: ExprKind::Block(w(ParsedNode::Expr(a.body)), None), span: a.body.span }), ..*a }).collect();
            Expr { kind: ExprKind::Match(of, keep_all(ways)), span: e.span }
        }
        _ => *e,
    }
}

// WHY: what a function was given is there until it's done, and the function that waits is another one than the one that was called.
fn owned_until_it_is_done(pats: impl Iterator<Item = L<Pat>>, w: &mut SourceWithNodes) -> Vec<L<Pat>> {
    pats.enumerate().map(|(i, p)| {
        let own = |name| keep(Pat { kind: PatKind::Bind { by_ref: None, mutable: false, name, sub: None }, ..*p });
        let (name, given) = match p.kind {
            PatKind::Bind { by_ref: None, name, sub: None, .. } => (name, own(name)),
            _ => {
                let name = Name { sym: sym(&format!("given_{i}")), expansion: ONLY_THE_COMPILER_WROTE_IT, span: p.span };
                (name, own(name))
            }
        };
        let path = keep(Path { segs: keep_all(vec![Seg { name, args: None }]), of: None, global: false, span: name.span });
        let (all, n, to) = (w.node(ParsedNode::Pat(given)), w.node(ParsedNode::Path(path)), w.node(ParsedNode::Pat(p)));
        write!(w.text, "let {all} = {n}; let {to} = {n}; ").unwrap();
        given
    }).collect()
}
fn promised(how: &str, pats: impl Iterator<Item = L<Pat>>, ret: Option<L<Ty>>, body: L<Expr>, at: Span, rust: bool) -> R<(Expr, Vec<L<Pat>>)> {
    let mut w = SourceWithNodes { text: String::new(), nodes: vec![] };
    let pats = owned_until_it_is_done(pats, &mut w);
    let e = w.node(ParsedNode::Expr(body));
    let own = std::mem::take(&mut w.text);
    w.text = match ret {
        Some(t) => { let t = w.node(ParsedNode::Ty(t)); format!("::web::promise({how} || -> {t} {{ {own}{e} }})") }
        None if own.is_empty() => format!("::web::promise({how} || {e})"),
        None => format!("::web::promise({how} || {{ {own}{e} }})"),
    };
    Ok((w.parser(at, rust).expr()?, pats))
}
// WHY: a browser only has the name of what a server does, so nothing of it can be read there.
fn asks_the_server(f: L<Fn>, ret: L<Ty>, b: &Body) -> R<L<Fn>> {
    let mut w = SourceWithNodes { text: format!("::web::ask_the_server(::web::literal({:?}), [::web::nothing_given()", name_from_outside(f)), nodes: vec![] };
    for p in f.params {
        let PatKind::Bind { name, .. } = p.pat.kind else {
            error(p.pat.span, "what a browser gives to a server needs a name");
            return Err(Fail);
        };
        let path = keep(Path { segs: keep_all(vec![Seg { name, args: None }]), of: None, global: false, span: name.span });
        let given = w.node(ParsedNode::Path(path));
        write!(w.text, ", ::web::given({given})").unwrap();
    }
    w.text.push_str("])");
    let expr = keep(w.parser(ret.span, false).expr()?);
    Ok(keep(Fn { ret: Some(promise_of(ret)?), body: Some(keep(Body { words: ParsedOrNot::Parsed(expr), blocks: &b.blocks[..0], names_in_calls_of_macros: &b.names_in_calls_of_macros[..0] })), ..*f }))
}
// WHY: the same name in two modules has to be two things, and where it's written is all that a parser knows of that.
pub fn name_from_outside(f: &Fn) -> String { crate::shared::name_from_outside(f).unwrap_or_else(|| name_in_its_file(f.name.span, f.name.sym)) }
pub fn name_in_its_file(at: Span, name: Sym) -> String {
    let file = std::path::Path::new(at.place().0).file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
    format!("{file}.{name}")
}
fn promise_of(ret: L<Ty>) -> R<L<Ty>> {
    let mut w = SourceWithNodes { text: "::web::Promise<$0>".into(), nodes: vec![] };
    w.node(ParsedNode::Ty(ret));
    w.parser(ret.span, false).ty()
}
pub fn async_fn(f: L<Fn>) -> R<L<Fn>> {
    let Some(b) = f.body else { return Ok(f) };
    let nothing = keep(Ty { kind: TyKind::Tuple(&[]), span: f.name.span });
    let ret = f.ret.unwrap_or(nothing);
    if attr(f.attrs, sym("server")).is_some() && !is_configured("server") {
        return asks_the_server(f, ret, b);
    }
    let promise = promise_of(ret)?;
    let expr = b.expr()?;
    let (promise_of_body, pats) = promised("move", f.params.iter().map(|p| p.pat), Some(ret), expr, expr.span, false)?;
    let params = keep_all(f.params.iter().zip(pats).map(|(p, pat)| Param { pat, ..*p }).collect());
    let body = keep(Body { words: ParsedOrNot::Parsed(keep(promise_of_body)), blocks: b.blocks, names_in_calls_of_macros: b.names_in_calls_of_macros });
    Ok(keep(Fn { params, ret: Some(promise), body: Some(body), ..*f }))
}

impl Parser<'_> {
    // WHY: `<T as A>::f` and `<T>::f` begin like a tag too.
    pub fn is_a_tag(&self) -> bool {
        let rest = self.rest();
        let is = |n: usize, p: P| rest.get(n).is_some_and(|t| t.t == T::P(p));
        let ident = |n: usize| rest.get(n).filter(|t| t.t == T::Ident).map(|t| t.sym);
        if !is(0, P::Lt) || ident(1).is_none_or(|n| matches!(n.str(), "dyn" | "impl")) {
            return false;
        }
        let mut n = 2;
        while is(n, P::PathSep) && ident(n + 1).is_some() {
            n += 2;
        }
        if is(n, P::Gt) { !is(n + 1, P::PathSep) } else { is(n, P::Slash) || is(n, P::Minus) || ident(n).is_some_and(|s| s != kw::as_) }
    }
    // WHY: a browser takes capitals for small letters here, also in what SVG writes with capitals. So nothing after this ever sees one.
    fn name_of_a_tag(&mut self) -> R<String> {
        let name = self.name_in_a_tag()?;
        Ok(if is_component(&name) { name } else { name.to_ascii_lowercase() })
    }
    fn name_in_a_tag(&mut self) -> R<String> {
        let mut out = String::new();
        loop {
            let t = self.tok();
            if !matches!(t.t, T::Ident | T::Int) {
                return self.fail("a name");
            }
            self.bump();
            out.push_str(t.sym.str().trim_start_matches("r#"));
            let more = [(P::Minus, "-"), (P::PathSep, "::"), (P::Colon, ":")].into_iter().find(|(p, _)| self.is(*p));
            let Some((_, s)) = more else { return Ok(out) };
            self.bump();
            out.push_str(s);
            while s == ":" && self.is(P::Minus) {
                self.bump();
                out.push('-');
            }
        }
    }
    fn value_in_braces(&mut self, is_for_a_component: bool) -> R<(Expr, bool)> {
        self.expect(P::LBrace)?;
        let toks = self.rest();
        let e = self.free(|p| p.expr())?;
        let is_live = calls_something(&toks[..toks.len() - self.rest().len()]);
        let e = if is_for_a_component { e } else { self.as_told(e)? };
        self.expect(P::RBrace)?;
        Ok((e, is_live))
    }
    // WHY: the page only needs what it says, and not a `String` of its own.
    fn as_told(&mut self, e: Expr) -> R<Expr> {
        let ExprKind::Macro(Path { segs: [s], .. }, toks) = e.kind else { return Ok(e) };
        if s.name.sym.str() != "format" {
            return Ok(e);
        }
        let segs = keep_all(vec![Seg { name: Name { sym: sym("format_args"), ..s.name }, args: None }]);
        let path = keep(Path { segs, of: None, global: false, span: e.span });
        self.around("::web::told($0)", Expr { kind: ExprKind::Macro(path, toks), span: e.span }, e.span)
    }
    pub fn tag(&mut self) -> R<Expr> {
        self.tags_so_far += 1;
        let at = self.span();
        let path = self.rest()[1];
        let (mut t, mut fields) = self.tag_and_fields()?;
        if !is_component(&t.name) {
            return self.made(&t, at);
        }
        if !t.inside.is_empty() {
            let html = self.children(std::mem::take(&mut t.inside), at)?;
            fields.push((Name { sym: sym("children"), expansion: path.expansion, span: at }, keep(self.around("::web::children(|| $0)", html, at)?)));
        }
        let segs: Vec<Seg> = t.name.split("::").map(|n| Seg { name: Name { sym: sym(n), expansion: path.expansion, span: path.span }, args: None }).collect();
        let path = keep(Path { segs: keep_all(segs), of: None, global: false, span: path.span });
        self.around("::web::component(|| $0)", Expr { kind: ExprKind::CallByName(path, keep_all(fields)), span: at }, at)
    }
    fn around(&mut self, text: &str, e: Expr, at: Span) -> R<Expr> {
        SourceWithNodes { text: text.into(), nodes: vec![ParsedNode::Expr(keep(e))] }.parser(at, self.rust).expr()
    }
    fn children(&mut self, all: Vec<Inside>, at: Span) -> R<Expr> {
        match &all[..] {
            [Inside::Tag(t)] => return self.made(t, at),
            [i @ (Inside::OneOf(_) | Inside::Value { .. })] => {
                let mut l = Lines::new(at);
                let (pat, me) = l.name();
                let line = l.fill(i, &me);
                l.w.text = format!("{{ let {pat} = ::web::nothing(); {line} ::web::Html({me}) }}");
                return Ok(Expr { kind: ExprKind::Block(l.w.parser(at, self.rust).block()?, None), span: at });
            }
            _ => {}
        }
        let mut l = Lines::new(at);
        let (pat, me) = l.name();
        let mut html = String::new();
        l.inside_of(&all, &me, &mut html, false);
        let is_drawn = all.iter().any(|i| matches!(i, Inside::Tag(t) if t.is_drawn()));
        l.w.text = format!("{{ let {pat} = unsafe {{ {} }}; {} {} ::web::Html(unsafe {{ ::web::as_one({me}) }}) }}", part("parts", &html, is_drawn), l.looks, l.does);
        Ok(Expr { kind: ExprKind::Block(l.w.parser(at, self.rust).block()?, None), span: at })
    }
    pub fn async_expr(&mut self) -> R<Expr> {
        let at = self.span();
        self.bump();
        let mut e = if self.is(P::LBrace) { Expr { kind: ExprKind::Block(self.block()?, None), span: at } } else { self.expr()? };
        let ExprKind::Closure(c) = e.kind else { return self.around("::web::promise(|| $0)", e, at) };
        let (body, pats) = promised("", c.params.iter().map(|p| p.0), c.ret, c.body, at, self.rust)?;
        let params = keep_all(c.params.iter().zip(pats).map(|(p, pat)| (pat, p.1)).collect());
        e.kind = ExprKind::Closure(keep(Closure { ret: None, params, body: keep(body), ..*c }));
        Ok(e)
    }
    fn tag_and_fields(&mut self) -> R<(Tag, Vec<(Name, L<Expr>)>)> {
        let from = self.tok();
        self.expect(P::Lt)?;
        let name = self.name_of_a_tag()?;
        let mut t = Tag { name, fixed: String::new(), given: vec![], inside: vec![] };
        let is_component = is_component(&t.name);
        let mut fields: Vec<(Name, L<Expr>)> = vec![];
        while !self.is(P::Gt) && !self.is(P::Slash) {
            let first = self.tok();
            let name = self.name_in_a_tag()?;
            let field = Name { sym: sym(&name), expansion: first.expansion, span: first.span };
            if !self.eat(P::Eq) {
                if is_component {
                    fields.push((field, keep(Expr { kind: ExprKind::Lit(Lit::Bool(true)), span: first.span })));
                }
                write!(t.fixed, " {name}").unwrap();
                continue;
            }
            let is_ours = name.split_once(':').is_some_and(|(w, _)| MEAN_SOMETHING.contains(&w));
            // WHY: HTML knows no `value` of these two, so only a script can give them one.
            let is_only_of_the_node = matches!(t.name.as_str(), "select" | "textarea") && name == "value";
            if let (T::Str, false) = (self.tok().t, is_component || is_ours || is_only_of_the_node) {
                write!(t.fixed, " {name}=\"{}\"", escaped(self.bump().sym.str())).unwrap();
                continue;
            }
            let takes_the_event = matches!(self.rest(), [_, a, b, ..] if a.t == T::P(P::Or) || a.sym == kw::move_ && b.t == T::P(P::Or));
            let (value, is_live) = if let T::Str = self.tok().t {
                let t = self.bump();
                (Expr { kind: ExprKind::Lit(Lit::Str(t.sym)), span: t.span }, false)
            } else {
                self.value_in_braces(is_component)?
            };
            let value = keep(value);
            if is_component { fields.push((field, value)) } else {
                if let Some(instead) = has_another_way(&name) {
                    error(first.span, format!("`{name}` can't be a value, because it could be a program or anything else: {instead}"));
                } else if runs_what_it_is_given(&t.name, &name.to_ascii_lowercase()) {
                    error(first.span, format!("`{name}` of a `<{}>` can't be a value, because it could be a program", t.name));
                } else if name.contains(':') && !is_ours && !is_an_address(&name) {
                    error(first.span, "only `on:`, `class:` and `style:` mean something here");
                }
                t.given.push(Given { name, value, is_live, takes_the_event })
            }
        }
        if self.eat(P::Slash) {
            self.expect(P::Gt)?;
        } else {
            self.expect(P::Gt)?;
            t.inside = self.inside_of(&t.name, from)?;
            if matches!(t.name.as_str(), "script" | "style") && !t.inside.iter().all(|i| matches!(i, Inside::Text(_))) {
                error(from.span, format!("what is in a `<{}>` is a program, so nothing that is worked out can be in there", t.name));
            }
            if let Some(what) = (t.name == "p").then(|| t.what_ends_a_paragraph()).flatten() {
                error(from.span, format!("a `<{what}>` can't be in a `<p>`: a browser ends the paragraph where it begins"));
            }
            if t.name == "textarea" && !t.inside.iter().all(|i| matches!(i, Inside::Text(_))) {
                error(from.span, "what changes in a `<textarea>` is its `value`");
            }
        }
        Ok((t, fields))
    }
    fn inside_of(&mut self, name: &str, from: Token) -> R<Vec<Inside>> {
        let mut all = vec![];
        loop {
            if self.is(P::Lt) && self.rest().get(1).is_some_and(|t| t.t == T::P(P::Slash)) {
                self.bump();
                self.bump();
                let at = self.span();
                let end = self.name_of_a_tag()?;
                if end != name {
                    error(at, format!("`<{name}>` ends here, and not `<{end}>`"));
                    return Err(Fail);
                }
                self.expect(P::Gt)?;
                return Ok(all);
            }
            match self.tok().t {
                T::Str => {
                    let s = self.bump().sym.str();
                    if !s.is_empty() {
                        all.push(Inside::Text(s.into()));
                    }
                }
                T::P(P::LBrace) => {
                    let before = self.tags_so_far;
                    let (e, is_live) = self.value_in_braces(false)?;
                    let makes_tags = self.tags_so_far > before;
                    all.push(match e.kind {
                        ExprKind::For(p, of, b, None) => Inside::Each(p, of, b),
                        ExprKind::If(..) if is_live && !has_a_pattern(&e) => Inside::OneOf(keep(e)),
                        ExprKind::Match(_, ways) if is_live && makes_tags && !ways.is_empty() && ways.iter().all(|a| !gives_a_name(a.pat) && !a.guard.is_some_and(has_let)) => Inside::OneOf(keep(e)),
                        ExprKind::If(..) | ExprKind::Match(..) if makes_tags || matches!(e.kind, ExprKind::If(..)) => {
                            let rust = self.rust;
                            let mut made = |b: ParsedNode| {
                                let mut w = SourceWithNodes { text: String::new(), nodes: vec![] };
                                let b = w.node(b);
                                w.text = format!("{{ ::web::made({b}) }}");
                                w.parser(e.span, rust).block().unwrap_or_else(|_| unreachable!("it was written here"))
                            };
                            Inside::Value { value: keep(each_way_makes_html(&e, &mut made)), is_live, makes_tags }
                        }
                        _ => Inside::Value { value: keep(e), is_live, makes_tags },
                    });
                }
                T::P(P::Lt) => {
                    let next = self.rest();
                    let is_a_component = matches!(next, [_, a, b, ..] if is_component(a.sym.str()) || b.t == T::P(P::PathSep));
                    if is_a_component {
                        all.push(Inside::Value { value: keep(self.tag()?), is_live: false, makes_tags: true });
                    } else {
                        all.push(Inside::Tag(self.tag_and_fields()?.0));
                    }
                }
                T::Eof => {
                    error(from.span, format!("`<{name}>` never ends"));
                    return Err(Fail);
                }
                _ => return self.fail("a tag, a text in quotes, or `{`"),
            }
        }
    }
    fn made(&mut self, t: &Tag, at: Span) -> R<Expr> {
        let mut l = Lines::new(at);
        let (pat, me) = l.name();
        let mut html = String::new();
        l.tag(t, &me, &mut html);
        l.w.text = format!("{{ let {pat} = unsafe {{ {} }}; {} {} ::web::Html({me}) }}", part("part", &html, t.is_drawn()), l.looks, l.does);
        let block = l.w.parser(at, self.rust).block()?;
        Ok(Expr { kind: ExprKind::Block(block, None), span: at })
    }
}
