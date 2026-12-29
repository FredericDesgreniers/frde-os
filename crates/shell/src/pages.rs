//! The system's own pages, made of the same components as generated ones.
use crate::{demo::Demo, Page};
use alloc::{
    boxed::Box,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_harness::{Effect, EffectKind, EffectState, Live, State, Tour, View, FILES_LISTED};
use fos_ui::{amount, clock, roomy, Align, Data, FileRow, FACES, Fill, Flow, Frame, Gap, Icon, Node, Pad, Place, Pos, Size, Text, Tone, Tracks};
use fos_json::{json, Value};

pub fn text(s: impl Into<String>, tone: Tone) -> Node {
    Node::text(s, tone)
}
pub fn small(s: impl Into<String>, tone: Tone) -> Node {
    Node::Text(Box::new(Text { text: s.into(), size: 13, tone, lines: 1, ..Default::default() }))
}
pub fn strong(s: impl Into<String>) -> Node {
    Node::Text(Box::new(Text { text: s.into(), bold: Some(true), lines: 1, ..Default::default() }))
}
pub fn button(label: impl Into<String>, action: Value) -> Node {
    Node::Button { label: label.into(), primary: false, action }
}
pub fn card(title: &str, children: Vec<Node>) -> Node {
    Node::Card { title: title.into(), children }
}
pub fn boxed(f: Frame) -> Node {
    Node::Frame(Box::new(f))
}
fn icon(name: &str, size: i32, color: &str) -> Node {
    Node::Icon(Icon { name: name.into(), size, color: color.into(), ..Default::default() })
}
/// As wide as there is room for.
fn wide() -> Place {
    Place { width: Some(Size::Fill(1)), ..Default::default() }
}
fn line() -> Node {
    boxed(Frame { fill: Fill(vec!["edge".into()]), place: Place { height: Some(Size::Px(1)), ..wide() }, ..Default::default() })
}

/// A small picture for a screen, a file or an idea.
fn face(name: &str, color: usize, size: i32) -> Node {
    let (from, to) = FACES[color % FACES.len()];
    let place = Place { width: Some(Size::Px(size)), height: Some(Size::Px(size)), ..Default::default() };
    let mut sign = Icon { name: name.into(), size: size * 9 / 16, color: "white".into(), ..Default::default() };
    (sign.place.x, sign.place.y) = (Some(Pos::Center), Some(Pos::Center));
    boxed(Frame { flow: Flow::Layers, fill: Fill(vec![from.into(), to.into()]), radius: size / 4, place, children: vec![Node::Icon(sign)], ..Default::default() })
}

/// What a word in the name of a screen looks like.
const SIGNS: &[(&str, &str)] = &[
    ("budget money spend expense saving finance", "wallet"),
    ("trip travel holiday flight", "plane"),
    ("read book library", "book-open"),
    ("grocer shop basket", "shopping-cart"),
    ("habit streak routine", "circle-check"),
    ("day plan schedule week month calendar agenda", "calendar"),
    ("todo task list check", "square-check"),
    ("mail inbox", "mail"),
    ("weather forecast", "cloud-sun"),
    ("music song playlist", "music"),
    ("recipe cook dinner meal food", "utensils"),
    ("game snake catch memory tetris pong", "gamepad-2"),
    ("timer focus pomodoro clock", "timer"),
    ("note journal diary write", "pencil"),
    ("run workout gym training fitness", "dumbbell"),
    ("health sleep", "heart-pulse"),
    ("chart metric dashboard stat", "chart-column"),
    ("map route metro", "map"),
    ("code program thread", "code"),
    ("calcul math", "hash"),
    ("news paper", "file-text"),
    ("chat message", "message-circle"),
    ("photo camera", "camera"),
    ("home house garden", "house"),
    ("setting option", "settings"),
];

/// The icon of a screen: what its name is about.
fn sign(name: &str, app: bool) -> &'static str {
    let name = name.to_lowercase();
    let about = |words: &str| words.split(' ').any(|w| name.split(|c: char| !c.is_alphanumeric()).any(|n| n.starts_with(w)));
    let known = SIGNS.iter().find(|(words, _)| about(words)).map(|(_, icon)| *icon);
    known.unwrap_or(if app { "sparkles" } else { "layout-dashboard" })
}

/// The same for a name on every start.
fn color_of(name: &str) -> usize {
    name.bytes().fold(7, |n: usize, b| (n * 31 + b as usize) % 9973)
}

fn panel(flow: Flow, pad: i32, children: Vec<Node>) -> Frame {
    Frame { flow, gap: Gap(12, 12), pad: Pad([pad; 4]), children, ..fos_ui::card(false) }
}

/// A title and what it is about, below each other.
fn named(title: &str, about: &str) -> Node {
    let mut words = vec![strong(title)];
    if !about.is_empty() {
        words.push(Node::Text(Box::new(Text { text: about.into(), size: 13, tone: Tone::Muted, ..Default::default() })));
    }
    boxed(Frame { gap: Gap(2, 2), place: wide(), children: words, ..Default::default() })
}

/// A screen, as a large face with its name.
fn app(face: Node, name: &str, action: Value) -> Node {
    boxed(Frame { action, ..panel(Flow::Column, 16, vec![face, named(name, "")]) })
}

/// Something with a face to press, that opens what it's called.
fn tile(face: Node, title: &str, about: &str, action: Value) -> Node {
    boxed(Frame { action, align: Some(Align::Center), ..panel(Flow::Row, 16, vec![face, named(title, about)]) })
}

/// As many beside each other as fit, and as wide as if there were enough to fill a line.
fn grid(columns: i32, children: Vec<Node>) -> Node {
    boxed(Frame { flow: Flow::Grid, columns: Some(Tracks::Same(columns, Size::Fill(1))), gap: Gap(16, 16), children, ..Default::default() })
}
/// The least width of a screen on Home. What says more is twice as wide, so their edges line up.
const APP: i32 = 150;

/// Timers on Home. Of more, those that go off first.
const TIMERS_LISTED: usize = 40;

/// The timers as they count down.
fn timers(live: &Live, columns: i32) -> Node {
    let one = |t: fos_ui::TimerRow| {
        let left = Text { text: clock(t.secs_left), size: 28, lines: 1, ..Default::default() };
        let label = Text { text: t.label, lines: 1, place: wide(), ..Default::default() };
        boxed(Frame { align: Some(Align::Center), ..panel(Flow::Row, 16, vec![icon("timer", 20, "muted"), Node::Text(Box::new(label)), Node::Text(Box::new(left))]) })
    };
    let mut all = live.timers();
    let more = all.len().saturating_sub(TIMERS_LISTED);
    all.truncate(TIMERS_LISTED);
    let mut shown: Vec<Node> = all.into_iter().map(one).collect();
    if more > 0 {
        shown.push(small(format!("And {more} that go off later. Ask for one by its name."), Tone::Muted));
    }
    grid(columns, shown)
}

/// Rows go almost to the edge of their card, so that what lights up has air around its words.
const ROW_EDGE: i32 = 8;

/// So that words in them begin where those in other cards do.
fn row_pad(roomy: bool) -> i32 {
    if roomy { 12 } else { 8 }
}

/// Rows with a line between them, in one card.
fn rows(all: Vec<Node>, roomy: bool) -> Node {
    let mut children = vec![];
    for row in all {
        if !children.is_empty() {
            children.push(boxed(Frame { pad: Pad([0, row_pad(roomy), 0, row_pad(roomy)]), children: vec![line()], ..Default::default() }));
        }
        children.push(row);
    }
    boxed(Frame { pad: Pad([4, ROW_EDGE, 4, ROW_EDGE]), children, ..fos_ui::card(roomy) })
}

fn heading(text: &str) -> Node {
    Node::Heading { text: text.into() }
}

/// What a new machine suggests to make: a title, what it is, how to ask for it, and its icon.
const IDEAS: [(&str, &str, &str, &str, usize); 3] = [
    ("Grocery list", "Tick things off as you shop.", "Make a grocery list I can tick off, with milk, eggs and bread", "shopping-cart", 5),
    ("Habits", "Small things to do every day.", "Make a habit tracker I can tick off, with reading and a walk", "circle-check", 2),
    ("Your day", "A plan, and a timer to focus.", "Plan my day", "calendar", 0),
];

fn files(live: &Live, roomy: bool) -> Vec<Node> {
    let all = Data::files(live);
    let row = |FileRow { path, bytes }: FileRow| {
        let mut name = Text { text: path.clone(), lines: 1, ..Default::default() };
        name.place = wide();
        let both = vec![Node::Text(Box::new(name)), small(amount(bytes), Tone::Muted)];
        let both = boxed(Frame { flow: Flow::Row, gap: Gap(12, 12), align: Some(Align::Baseline), pad: Pad([0, 0, 0, 6]), place: wide(), children: both, ..Default::default() });
        boxed(Frame {
            flow: Flow::Row,
            gap: Gap(6, 6),
            // The arrow has air of its own.
            pad: Pad([11, row_pad(roomy) - 5, 11, row_pad(roomy)]),
            radius: 10,
            align: Some(Align::Center),
            action: json!({"show": path}),
            children: vec![icon("file-text", 18, "muted"), both, icon("chevron-right", 16, "muted/60")],
            ..Default::default()
        })
    };
    if all.is_empty() {
        return vec![text("No files yet. What you or the agent write is listed here.", Tone::Muted)];
    }
    vec![rows(all.into_iter().map(row).collect(), roomy)]
}

/// Two columns that read as one line: what to type or press, and what it does.
fn keys(all: &[(&str, &str)], roomy: bool) -> Node {
    let row = |(what, does): &(&str, &str)| {
        let key = Text { text: (*what).into(), size: 13, lines: 1, ..Default::default() };
        let key = boxed(Frame { fill: Fill(vec!["control".into()]), radius: 7, pad: Pad([3, 8, 3, 8]), place: Place { width: Some(Size::Fit), ..Default::default() }, children: vec![Node::Text(Box::new(key))], ..Default::default() });
        boxed(Frame {
            flow: Flow::Grid,
            columns: Some(if roomy { Tracks::Each(vec![Size::Px(230), Size::Fill(1)]) } else { Tracks::Min(230) }),
            gap: Gap(6, 16),
            pad: Pad([10, row_pad(roomy), 10, row_pad(roomy)]),
            align: Some(Align::Center),
            children: vec![key, text(*does, Tone::Normal)],
            ..Default::default()
        })
    };
    rows(all.iter().map(row).collect(), roomy)
}

/// What someone who is stuck can ask for.
const ASKS: [(&str, &str); 3] = [("Plan my day", "calendar"), ("Set a timer for 10 minutes", "timer"), ("Undo what you just did", "undo-2")];

fn asks(light: bool, roomy: bool) -> Node {
    let other = if light { ("Use the dark theme", "moon") } else { ("Use the light theme", "sun") };
    let row = |(ask, sign): (&str, &str)| {
        let mut words = Text { text: ask.into(), ..Default::default() };
        words.place = wide();
        boxed(Frame {
            flow: Flow::Row,
            gap: Gap(12, 12),
            // The arrow has air of its own.
            pad: Pad([11, row_pad(roomy) - 5, 11, row_pad(roomy)]),
            radius: 10,
            align: Some(Align::Center),
            action: json!({"suggest": ask}),
            children: vec![icon(sign, 18, "muted"), Node::Text(Box::new(words)), icon("chevron-right", 16, "muted/60")],
            ..Default::default()
        })
    };
    rows(ASKS.into_iter().chain([other]).map(row).collect(), roomy)
}

fn help(light: bool, roomy: bool) -> Vec<Node> {
    vec![
        heading("Help"),
        text("Ask for anything in your own words, such as one of these.", Tone::Muted),
        asks(light, roomy),
        heading("Getting around"),
        rows([
            ("Home", "All your screens. Go back there with the arrow at the top left."),
            ("The conversation", "Press the button at the right of the field at the bottom."),
            ("Light and dark", "Press the sun or the moon at the top left."),
            ("Undo", "Press it next to what the agent said, or in the conversation."),
            ("History", "See how everything was at any moment, and bring it back."),
        ].map(|(title, about)| boxed(Frame { pad: Pad([10, row_pad(roomy), 10, row_pad(roomy)]), children: vec![named(title, about)], ..Default::default() })).into(), roomy),
        heading("Keyboard"),
        keys(&[
            ("Ctrl+K", "Talk to the agent. Again shows the conversation"),
            ("Tab", "Go to the next thing to press, and with Shift back"),
            ("Esc", "Close what is open, or go Home"),
            ("F1 to F4", "Home, Files, History, Help"),
            ("Up, Down, Page Up, Page Down", "Scroll"),
            ("Left, Right", "In History, go through time"),
            ("Shift+Left, Shift+Right", "Select what you typed. With Ctrl, by word"),
            ("Ctrl+A, C, X, V", "Select all, copy, cut, paste"),
        ], roomy),
        heading("Commands"),
        text("For when you'd rather type exactly what to do. These also work without a model.", Tone::Muted),
        keys(&[
            ("/split screen", "Show another screen beside this one. The button beside the clock does too"),
            ("F6", "Go to the next pane, when there is more than one"),
            ("/open screen", "Open a screen. Its name alone works too"),
            ("/show name", "Read a file"),
            ("/write name text", "Save a file"),
            ("/mv name newname", "Rename a file"),
            ("/rm name", "Delete a file"),
            ("/erase name", "Delete a file, also from History"),
            ("/get address [name]", "Download a web page into a file"),
            ("/timer seconds label", "Start a timer"),
            ("/undo", "Undo what the agent did last"),
            ("/back seconds", "Put everything back as it was then"),
            ("/stop", "Stop what the agent is doing"),
            ("/install name", "Add an app that comes with the system"),
            ("/send person text", "Send a message"),
            ("/theme dark, /theme light", "Change the theme"),
            ("/budget dollars", "Set what one request may cost"),
            ("/tour", "Be shown around again"),
            ("/reboot, /off", "Restart or shut down"),
            ("/update", "Move to the newest version of the system"),
        ], roomy),
    ]
}

/// What there is to say about a newer version of the system.
fn update(s: &State) -> Option<Node> {
    if s.updating {
        let about = "The system restarts once the newest version is there and tested. That can take from a few seconds to several minutes. Everything stays.";
        return Some(card("Updating", vec![text(about, Tone::Muted)]));
    }
    let ready = s.versions.as_ref()?.ready.as_ref()?;
    let shown = ready.news.len().min(6);
    let rest = ready.more.saturating_add((ready.news.len() - shown) as u64);
    let mut inside: Vec<Node> = ready.news[..shown].iter().map(|n| text(format!("• {n}"), Tone::Normal)).collect();
    if rest > 0 {
        inside.push(text(format!("And {rest} more. Ask for the rest."), Tone::Muted));
    }
    inside.push(text("It's tested. The system restarts, which takes under a minute, and everything stays.", Tone::Muted));
    inside.push(Node::Row { children: vec![button("Update", json!({"do": "system.update"}))] });
    Some(card("An update is ready", inside))
}

/// `width` is how much room there is.
pub fn built_in_page(page: &Page, live: &Live, demo: Option<&Demo>, width: i32) -> Node {
    let s = live.0;
    let mut children = Vec::new();
    match page {
        Page::About => children.extend(demo.into_iter().flat_map(Demo::page)),
        Page::Files => {
            children.push(heading("Files"));
            if s.files.len() > FILES_LISTED {
                let note = format!("The {FILES_LISTED} that changed last, of {}. Ask for others, or type /show name.", s.files.len());
                children.push(text(note, Tone::Muted));
            }
            children.extend(files(live, roomy(width)));
        }
        Page::Help => children.extend(help(s.theme == "light", roomy(width))),
        Page::Show(path) => {
            children.push(Node::Heading { text: path.clone() });
            let coming = |e: &Effect| matches!(&e.kind, EffectKind::Web(w) if w.save.as_ref() == Some(path));
            children.push(if s.files.contains_key(path) {
                card("", vec![Node::File { path: path.clone() }])
            } else if s.effects.values().any(coming) {
                text(if s.network.is_some() { "Loading…" } else { "Waiting for the network…" }, Tone::Muted)
            } else {
                text("There's no file with this name.", Tone::Muted)
            });
        }
        Page::Home | Page::History | Page::View(_) => {
            let new = s.views.is_empty();
            let tiles = ((width + 16) / (2 * APP + 32)).max(1);
            children.push(heading(if new { "What should we make first?" } else { "Home" }));
            for (id, e) in &s.effects {
                if e.state != EffectState::Unknown {
                    continue;
                }
                let (title, body) = match &e.kind {
                    EffectKind::Send { to, body } => (format!("Was this message to {to} sent?"), body),
                    EffectKind::Web(w) => (format!("Did your request to {} go through?", w.host()), &w.body),
                    _ => continue,
                };
                let shown = body.chars().take(500).collect::<String>();
                children.push(card(
                    &title,
                    vec![
                        text(shown, Tone::Normal),
                        text("It was interrupted partway, so I can't tell.", Tone::Muted),
                        Node::Row {
                            children: vec![
                                button("Send it again", json!({"do": "effect.resolve", "id": id, "again": true})),
                                button("Leave it", json!({"do": "effect.resolve", "id": id, "again": false})),
                            ],
                        },
                    ],
                ));
            }
            children.extend(update(s));
            for (name, _) in s.views.iter().filter(|(_, v)| v.newer) {
                children.push(card(
                    &format!("There's a new version of {name}"),
                    vec![
                        text("What you have in it stays. If you had its code changed, that's replaced.", Tone::Muted),
                        Node::Row { children: vec![button("Update", json!({"do": "app.install", "name": name}))] },
                    ],
                ));
            }
            if !new {
                let one = |(name, view): (&String, &alloc::rc::Rc<View>)| app(face(sign(name, view.is_app()), color_of(name), 56), name, json!({"do": "view.open", "name": name}));
                children.push(grid(2 * tiles, s.views.iter().map(one).collect()));
            }
            if new || s.tour == Some(Tour::Ask) {
                let idea = |(title, what, ask, icon, color): (&str, &str, &str, &str, usize)| tile(face(icon, color, 48), title, what, json!({"suggest": ask}));
                children.push(grid(tiles, IDEAS.map(idea).into()));
            }
            if !s.timers.is_empty() {
                children.extend([heading("Timers"), timers(live, tiles)]);
            }
            let count = match s.files.len() {
                0 => "What you and the agent write".to_string(),
                1 => "1 file".to_string(),
                n => format!("{n} files"),
            };
            children.push(heading("System"));
            children.push(grid(tiles, vec![
                tile(face("folder", 6, 40), "Files", &count, json!({"go": "files"})),
                tile(face("clock", 6, 40), "History", "Go back in time", json!({"go": "history"})),
                tile(face("circle-help", 6, 40), "Help", "What you can ask", json!({"go": "help"})),
            ]));
            children.extend(demo.into_iter().flat_map(Demo::section));
        }
    }
    Node::Column { children }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sign_is_an_icon() {
        for icon in SIGNS.iter().map(|s| s.1).chain(IDEAS.iter().map(|i| i.3)).chain(ASKS.iter().map(|a| a.1)).chain(["sparkles", "layout-dashboard", "folder", "clock", "circle-help", "chevron-left", "timer"]) {
            assert!(fos_ui::icon_names().any(|n| n == icon), "{icon}");
        }
    }

    /// A picture on a colour it can't be read on turns black, unlike the others.
    #[test]
    fn every_face_has_a_white_sign() {
        use fos_ui::Theme;
        for (from, to) in FACES {
            let [from, to] = [from, to].map(|c| Theme::DARK.color(c).unwrap());
            let middle = (0..3).map(|i| ((((from >> (8 * i)) & 255) + ((to >> (8 * i)) & 255)) / 2) << (8 * i)).sum();
            assert_eq!(Theme::DARK.readable(0xffffff, middle), 0xffffff, "{middle:06x}");
        }
    }

    /// The first letters of a word are enough, so that one word stands for several.
    #[test]
    fn a_screen_looks_like_what_its_name_is_about() {
        for (name, icon) in [("Kyoto trip", "plane"), ("Grocery list", "shopping-cart"), ("BUDGET 2027", "wallet"), ("Abc", "layout-dashboard")] {
            assert_eq!(sign(name, false), icon, "{name}");
        }
    }
}
