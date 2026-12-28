//! What a terminal shows, from what the programs in it write: enough of a
//! terminal for shells, builds, test runners, and programs that fill the screen.
use alloc::{
    collections::VecDeque,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use fos_json::{json, Value};

/// Lines to keep that have gone out at the top.
const KEPT: usize = 300;
/// Largest screen. T3 Code allows larger ones, that nobody could read here.
const MAX_COLS: usize = 400;
const MAX_ROWS: usize = 150;
/// Longest command to a terminal. A longer one isn't one that we know.
const MAX_COMMAND: usize = 100;
/// Most of what programs can make us say back at once.
const MAX_REPLY: usize = 200;

/// Colours by what they mean here, so that they fit the theme. The first is that of normal text.
const COLORS: [&str; 9] = ["", "muted", "bad", "good", "warn", "blue", "purple", "cyan", "accent"];
const MUTED: u8 = 1;
const ACCENT: u8 = 8;
/// The eight of every terminal: black, red, green, yellow, blue, magenta, cyan and white.
const EIGHT: [u8; 8] = [MUTED, 2, 3, 4, 5, 6, 7, 0];

#[derive(Clone, Copy, Default, PartialEq)]
struct Look {
    color: u8,
    bold: bool,
    faint: bool,
    /// Text and background trade places. Here it's a colour that stands out.
    turned: bool,
}

/// One place on the screen. `'\0'` is the second half of a wide letter.
type Cell = (char, Look);
const EMPTY: Cell = (' ', Look { color: 0, bold: false, faint: false, turned: false });

#[derive(Clone, Default)]
struct Line {
    cells: Vec<Cell>,
    /// The version in which it last changed.
    version: u64,
}

enum Reads {
    Text,
    /// What comes after an escape.
    Escape,
    /// The set of letters that is meant comes next: for which of the two.
    Letters(Option<usize>),
    Command(String),
    /// A title and the like, up to its end. True after an escape in it.
    Words(bool),
}

/// Where the next letter goes, and how it looks.
#[derive(Clone, Copy, Default)]
struct Pen {
    row: usize,
    col: usize,
    look: Look,
    /// The line is full. The next letter begins a new one, if there is a next.
    full: bool,
}

pub struct Screen {
    pub cols: usize,
    pub rows: usize,
    /// What went out at the top, and then the screen.
    lines: VecDeque<Line>,
    /// The number of the first line that is kept, counted from the beginning.
    first: u64,
    /// What was there before a program took the whole screen, and the pen.
    before: Option<(VecDeque<Line>, u64, Pen)>,
    pen: Pen,
    saved: Pen,
    /// The rows that move when a line is added at the end, from and up to.
    moves: (usize, usize),
    reads: Reads,
    /// Which of the two sets of letters are lines and corners, and which is used.
    drawing: [bool; 2],
    set: usize,
    /// Programs asked for other codes from the arrows.
    arrows: bool,
    /// Programs asked to be told what is pasted.
    pastes: bool,
    /// Since this version, the lines have the numbers that they have.
    pub whole: u64,
    pub version: u64,
    /// What programs asked the terminal, answered.
    reply: String,
}

fn wide(c: char) -> usize {
    match c as u32 {
        0x300..=0x36f | 0x200b..=0x200f | 0x20d0..=0x20ff | 0xfe00..=0xfe0f | 0xfeff | 0xe0000..=0xe0fff => 0,
        0x1100..=0x115f | 0x2e80..=0x303e | 0x3041..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0xffe0..=0xffe6 => 2,
        0x1f300..=0x1f64f | 0x1f680..=0x1f6ff | 0x1f900..=0x1f9ff | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

/// The nearest of our colours.
fn nearest(r: u32, g: u32, b: u32) -> u8 {
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    if most - least < 40 {
        return if most < 160 { MUTED } else { 0 };
    }
    let half = (most + least) / 2;
    match (r > half, g > half, b > half) {
        (true, true, _) => 4,
        (true, _, true) => 6,
        (_, true, true) => 7,
        (true, ..) => 2,
        (_, true, _) => 3,
        _ => 5,
    }
}

/// One of the 256 colours: the eight, the eight again but brighter, a cube, and greys.
fn numbered(n: u32) -> u8 {
    match n {
        0..=15 => if n == 8 { MUTED } else { EIGHT[n as usize % 8] },
        16..=231 => {
            let part = |by: u32| (n - 16) / by % 6 * 51;
            nearest(part(36), part(6), part(1))
        }
        _ => if n < 246 { MUTED } else { 0 },
    }
}

/// The lines and corners that some programs ask for with letters.
fn drawn(c: char) -> char {
    match c {
        'j' => '┘', 'k' => '┐', 'l' => '┌', 'm' => '└', 'n' => '┼', 'q' => '─', 't' => '├', 'u' => '┤', 'v' => '┴', 'w' => '┬', 'x' => '│', 'a' => '▒', '`' => '◆', '~' => '·',
        c => c,
    }
}

impl Screen {
    pub fn new(cols: u64, rows: u64, version: u64) -> Screen {
        let (cols, rows) = Screen::fits(cols, rows);
        Screen {
            cols, rows, lines: vec![Line { version, ..Default::default() }; rows].into(), first: 0, before: None, pen: Pen::default(), saved: Pen::default(), moves: (0, rows),
            reads: Reads::Text, drawing: [false; 2], set: 0, arrows: false, pastes: false, whole: version, version, reply: String::new(),
        }
    }

    fn fits(cols: u64, rows: u64) -> (usize, usize) {
        (cols.clamp(2, MAX_COLS as u64) as usize, rows.clamp(2, MAX_ROWS as u64) as usize)
    }

    /// Someone made it larger or smaller. What is on it stays where it is.
    pub fn resize(&mut self, cols: u64, rows: u64, version: u64) {
        let (cols, rows) = Screen::fits(cols, rows);
        if (cols, rows) == (self.cols, self.rows) {
            return;
        }
        (self.version, self.whole, self.cols) = (version, version, cols);
        let fit = |lines: &mut VecDeque<Line>, pen: &mut Pen, was: usize| {
            let at = lines.len() - was + pen.row;
            // What is empty under the pen can go.
            while lines.len() > rows && lines.len() > at + 1 && lines.back().is_some_and(|l| l.cells.is_empty()) {
                lines.pop_back();
            }
            while lines.len() < rows {
                lines.push_back(Line { version, ..Default::default() });
            }
            (pen.row, pen.col, pen.full) = ((at + rows).saturating_sub(lines.len()).min(rows - 1), pen.col.min(cols - 1), false);
        };
        fit(&mut self.lines, &mut self.pen, self.rows);
        if let Some((lines, _, pen)) = &mut self.before {
            fit(lines, pen, self.rows);
        }
        (self.rows, self.moves, self.saved) = (rows, (0, rows), Pen::default());
    }

    /// Take in what programs wrote.
    pub fn write(&mut self, s: &str, version: u64) {
        self.version = version;
        for c in s.chars() {
            self.take(c);
        }
        self.trim();
    }

    /// What to send back to programs that asked something.
    pub fn reply(&mut self) -> String {
        core::mem::take(&mut self.reply)
    }

    fn trim(&mut self) {
        while self.lines.len() > self.rows + KEPT {
            self.lines.pop_front();
            self.first += 1;
        }
    }

    fn line(&mut self, row: usize) -> &mut Line {
        let at = self.lines.len() - self.rows + row.min(self.rows - 1);
        self.lines[at].version = self.version;
        &mut self.lines[at]
    }

    fn take(&mut self, c: char) {
        match (&mut self.reads, c) {
            (Reads::Words(after), _) => match c {
                '\u{7}' | '\u{9c}' | '\u{18}' | '\u{1a}' => self.reads = Reads::Text,
                '\\' if *after => self.reads = Reads::Text,
                // Whatever began it wasn't finished, and this is something else.
                _ if *after => {
                    self.reads = Reads::Escape;
                    self.take(c);
                }
                c => *after = c == '\u{1b}',
            },
            (_, '\u{1b}') => self.reads = Reads::Escape,
            (_, '\u{18}' | '\u{1a}') => self.reads = Reads::Text,
            (_, c) if c.is_control() => self.control(c),
            (Reads::Text, c) => self.put(if self.drawing[self.set] { drawn(c) } else { c }),
            (Reads::Letters(which), c) => {
                if let Some(n) = *which {
                    self.drawing[n] = c == '0';
                }
                self.reads = Reads::Text;
            }
            (Reads::Escape, c) => {
                self.reads = match c {
                    '[' => Reads::Command(String::new()),
                    ']' | 'P' | 'X' | '^' | '_' => Reads::Words(false),
                    '(' => Reads::Letters(Some(0)),
                    ')' => Reads::Letters(Some(1)),
                    ' '..='/' => Reads::Letters(None),
                    _ => Reads::Text,
                };
                match c {
                    '7' => self.saved = self.pen,
                    '8' => self.back(),
                    'D' => self.down(),
                    'E' => {
                        self.go(None, Some(0));
                        self.down();
                    }
                    'M' => {
                        if self.pen.row == self.moves.0 { self.shift(self.moves.0, 1, false) } else { self.go(Some(self.pen.row.saturating_sub(1)), None) }
                    }
                    'c' => self.wipe(),
                    _ => {}
                }
            }
            (Reads::Command(so_far), c) => {
                if !('@'..='~').contains(&c) {
                    if so_far.len() < MAX_COMMAND {
                        so_far.push(c);
                    }
                    return;
                }
                let command = core::mem::take(so_far);
                self.reads = Reads::Text;
                if command.len() < MAX_COMMAND {
                    self.command(&command, c);
                }
            }
        }
    }

    /// Begin again with nothing, not even what went out at the top.
    pub fn wipe(&mut self) {
        let (cols, rows, version, reply) = (self.cols, self.rows, self.version, core::mem::take(&mut self.reply));
        *self = Screen { reply, ..Screen::new(cols as u64, rows as u64, version) };
    }

    fn control(&mut self, c: char) {
        match c {
            '\n' | '\u{b}' | '\u{c}' => self.down(),
            '\r' => self.go(None, Some(0)),
            '\u{8}' => self.go(None, Some(self.pen.col.saturating_sub(1))),
            '\t' => self.go(None, Some((self.pen.col / 8 + 1) * 8)),
            '\u{e}' => self.set = 1,
            '\u{f}' => self.set = 0,
            _ => {}
        }
    }

    fn go(&mut self, row: Option<usize>, col: Option<usize>) {
        self.pen.row = row.unwrap_or(self.pen.row).min(self.rows - 1);
        self.pen.col = col.unwrap_or(self.pen.col).min(self.cols - 1);
        self.pen.full = false;
    }

    fn back(&mut self) {
        self.pen = self.saved;
        self.go(None, None);
    }

    fn down(&mut self) {
        self.pen.full = false;
        if self.pen.row + 1 != self.moves.1 {
            return self.go(Some(self.pen.row + 1), None);
        }
        if self.moves.0 > 0 || self.before.is_some() || self.moves.1 < self.rows {
            return self.shift(self.moves.0, 1, true);
        }
        // What goes out at the top of the whole screen is kept.
        self.lines.push_back(Line { version: self.version, ..Default::default() });
        // Not only at the end: one long text could take all memory before it.
        if self.lines.len() > 2 * (self.rows + KEPT) {
            self.trim();
        }
    }

    /// Move the rows from this one to the last that moves, and leave empty ones behind.
    fn shift(&mut self, from: usize, by: usize, up: bool) {
        let (to, base) = (self.moves.1, self.lines.len() - self.rows);
        if from >= to {
            return;
        }
        let by = by.min(to - from);
        for row in from..to {
            let of = if up { row } else { from + to - 1 - row };
            let source = if up { of.checked_add(by).filter(|s| *s < to) } else { of.checked_sub(by).filter(|s| *s >= from) };
            let cells = source.map(|s| core::mem::take(&mut self.lines[base + s].cells)).unwrap_or_default();
            *self.line(of) = Line { cells, version: self.version };
        }
    }

    fn put(&mut self, c: char) {
        let wide = wide(c);
        if wide == 0 {
            return;
        }
        if self.pen.full || self.pen.col + wide > self.cols {
            self.go(None, Some(0));
            self.down();
        }
        let Pen { row, col, look, .. } = self.pen;
        let cells = &mut self.line(row).cells;
        if cells.len() < col + wide {
            cells.resize(col + wide, EMPTY);
        }
        cells[col] = (c, look);
        if wide == 2 {
            cells[col + 1] = ('\0', look);
        }
        self.pen.full = col + wide >= self.cols;
        self.pen.col = (col + wide).min(self.cols - 1);
    }

    /// Empty a part of a row.
    fn clear(&mut self, row: usize, from: usize, to: usize) {
        let cells = &mut self.line(row).cells;
        if to >= cells.len() {
            return cells.truncate(from);
        }
        cells[from.min(to)..to].fill(EMPTY);
    }

    fn command(&mut self, all: &str, end: char) {
        let private = all.starts_with(['?', '>', '=', '<']);
        let asked = all.trim_start_matches(['?', '>', '=', '<']);
        let numbers: Vec<usize> = asked.split(';').map(|p| p.split(':').next().unwrap_or("").parse().unwrap_or(0).min(9999)).collect();
        // Without a number, most take 1.
        let n = numbers[0].max(1);
        let Pen { row, col, .. } = self.pen;
        match end {
            'h' | 'l' if all.starts_with('?') => numbers.iter().for_each(|n| self.mode(*n, end == 'h')),
            'c' if all.starts_with('>') => self.say("\u{1b}[>0;0;0c"),
            _ if private || asked.contains(|c: char| !matches!(c, '0'..='9' | ';' | ':')) => {}
            'c' => self.say("\u{1b}[?1;2c"),
            'n' if numbers[0] == 5 => self.say("\u{1b}[0n"),
            'n' if numbers[0] == 6 => self.say(&format!("\u{1b}[{};{}R", row + 1, col + 1)),
            'A' => self.go(Some(row.saturating_sub(n).max(if row >= self.moves.0 { self.moves.0 } else { 0 })), None),
            'B' | 'e' => self.go(Some((row + n).min(if row < self.moves.1 { self.moves.1 - 1 } else { self.rows })), None),
            'C' | 'a' => self.go(None, Some(col + n)),
            'D' => self.go(None, Some(col.saturating_sub(n))),
            'E' => self.go(Some(row + n), Some(0)),
            'F' => self.go(Some(row.saturating_sub(n)), Some(0)),
            'G' | '`' => self.go(None, Some(n - 1)),
            'd' => self.go(Some(n - 1), None),
            'H' | 'f' => self.go(Some(n - 1), Some(numbers.get(1).map_or(0, |n| n.saturating_sub(1)))),
            'J' => {
                match numbers[0] {
                    0 => {
                        self.clear(row, col, usize::MAX);
                        (row + 1..self.rows).for_each(|r| self.clear(r, 0, usize::MAX));
                    }
                    1 => {
                        (0..row).for_each(|r| self.clear(r, 0, usize::MAX));
                        self.clear(row, 0, col + 1);
                    }
                    2 => (0..self.rows).for_each(|r| self.clear(r, 0, usize::MAX)),
                    // What went out at the top.
                    3 if self.lines.len() > self.rows => {
                        let over = self.lines.len() - self.rows;
                        self.lines.drain(..over);
                        self.first += over as u64;
                    }
                    _ => {}
                }
            }
            'K' => match numbers[0] {
                0 => self.clear(row, col, usize::MAX),
                1 => self.clear(row, 0, col + 1),
                _ => self.clear(row, 0, usize::MAX),
            },
            'L' | 'M' if (self.moves.0..self.moves.1).contains(&row) => {
                self.shift(row, n, end == 'M');
                self.go(None, Some(0));
            }
            'S' | 'T' => self.shift(self.moves.0, n, end == 'S'),
            'P' => {
                let cells = &mut self.line(row).cells;
                let to = (col + n).min(cells.len());
                cells.drain(col.min(to)..to);
            }
            '@' => {
                let cols = self.cols;
                let cells = &mut self.line(row).cells;
                if col < cells.len() {
                    cells.splice(col..col, core::iter::repeat_n(EMPTY, n.min(cols)));
                    cells.truncate(cols);
                }
            }
            'X' => {
                let to = col + n;
                self.clear(row, col, to);
            }
            'r' => {
                let to = numbers.get(1).copied().filter(|n| *n > 0).unwrap_or(self.rows).min(self.rows);
                if n < to {
                    self.moves = (n - 1, to);
                    self.go(Some(0), Some(0));
                }
            }
            's' => self.saved = self.pen,
            'u' => self.back(),
            'm' => self.look(asked),
            _ => {}
        }
    }

    fn say(&mut self, s: &str) {
        if self.reply.len() + s.len() <= MAX_REPLY {
            self.reply += s;
        }
    }

    fn mode(&mut self, n: usize, on: bool) {
        match n {
            1 => self.arrows = on,
            2004 => self.pastes = on,
            47 | 1047 | 1049 if on && self.before.is_none() => {
                let empty = vec![Line { version: self.version, ..Default::default() }; self.rows].into();
                self.before = Some((core::mem::replace(&mut self.lines, empty), core::mem::take(&mut self.first), self.pen));
                (self.whole, self.moves) = (self.version, (0, self.rows));
            }
            47 | 1047 | 1049 if !on => {
                if let Some((lines, first, pen)) = self.before.take() {
                    (self.lines, self.first, self.pen) = (lines, first, pen);
                    (self.whole, self.moves) = (self.version, (0, self.rows));
                }
            }
            _ => {}
        }
    }

    fn look(&mut self, all: &str) {
        // `38:2::1:2:3` and `38;2;1;2;3` are the same colour. The first can have a place more.
        let mut parts = all.split(';');
        let look = &mut self.pen.look;
        while let Some(part) = parts.next() {
            let mut own = part.split(':').map(|p| p.parse::<u32>().unwrap_or(0));
            match own.next().unwrap_or(0) {
                0 => *look = Look::default(),
                1 => look.bold = true,
                2 => look.faint = true,
                7 => look.turned = true,
                22 => (look.bold, look.faint) = (false, false),
                27 => look.turned = false,
                n @ 30..=37 => look.color = EIGHT[n as usize - 30],
                39 => look.color = 0,
                n @ 90..=97 => look.color = numbered(n - 82),
                n @ (38 | 48 | 58) => {
                    let mut more: Vec<u32> = own.collect();
                    if more.is_empty() {
                        let mut next = || parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
                        let kind = next();
                        more = [kind].into_iter().chain((0..match kind { 5 => 1, 2 => 3, _ => 0 }).map(|_| next())).collect();
                    }
                    // What is behind the text stays as it is here.
                    look.color = match (n, more[..].first(), &more[1.min(more.len())..]) {
                        (38, Some(5), [n, ..]) => numbered(*n),
                        (38, Some(2), [.., r, g, b]) => nearest(*r.min(&255), *g.min(&255), *b.min(&255)),
                        _ => look.color,
                    };
                }
                _ => {}
            }
        }
    }

    /// The codes of a key, or nothing if there is no such key.
    pub fn key(&self, name: &str) -> Option<String> {
        let arrow = |c: char| format!("\u{1b}{}{c}", if self.arrows { 'O' } else { '[' });
        Some(match name {
            "enter" => "\r".into(),
            "tab" => "\t".into(),
            "back-tab" => "\u{1b}[Z".into(),
            "escape" => "\u{1b}".into(),
            "backspace" => "\u{7f}".into(),
            "delete" => "\u{1b}[3~".into(),
            "up" => arrow('A'),
            "down" => arrow('B'),
            "right" => arrow('C'),
            "left" => arrow('D'),
            "home" => arrow('H'),
            "end" => arrow('F'),
            "page-up" => "\u{1b}[5~".into(),
            "page-down" => "\u{1b}[6~".into(),
            _ => {
                let letter = name.strip_prefix("ctrl-").filter(|l| l.len() == 1)?.bytes().next().filter(u8::is_ascii_lowercase)?;
                char::from(letter - b'a' + 1).to_string()
            }
        })
    }

    /// The codes of a text that someone wrote. Nothing in it is a key, except for the ends of lines.
    pub fn text(&self, s: &str) -> String {
        let plain: String = s.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).map(|c| if c == '\n' { '\r' } else { c }).collect();
        // A shell that knows it's pasted doesn't run each line of it on the way.
        if self.pastes && plain.contains('\r') { format!("\u{1b}[200~{plain}\u{1b}[201~") } else { plain }
    }

    /// What changed since a version, and how it is now: the number of the first line there is, and of
    /// the one after the last, where the pen is, and the lines that are new, with parts that look different.
    pub fn since(&self, version: u64, most: usize) -> Value {
        let pen = self.lines.len() - self.rows + self.pen.row;
        let last = self.lines.iter().rposition(|l| !l.cells.is_empty()).map_or(0, |n| n + 1).max(pen + 1);
        let mut from = 0;
        let mut lines: Vec<Value> = Vec::new();
        let mut size = 0;
        for (n, l) in self.lines.iter().enumerate().take(last).rev().filter(|(_, l)| l.version > version) {
            let v = shown(self.first + n as u64, l);
            size += v.to_string().len() + 1;
            if size > most && !lines.is_empty() {
                from = n + 1;
                break;
            }
            lines.push(v);
        }
        lines.reverse();
        json!({
            // Of what doesn't fit, the end matters.
            "first": self.first + from as u64, "end": self.first + last as u64, "pen": [self.first + pen as u64, self.pen.col],
            "full": self.before.is_some(), "lines": lines,
        })
    }

    /// The last lines as plain text.
    pub fn words(&self, most: usize) -> String {
        let pen = self.lines.len() - self.rows + self.pen.row;
        let mut out: Vec<String> = self.lines.iter().take(pen + 1).map(plain).collect();
        if self.before.is_some() {
            out = self.lines.iter().map(plain).collect();
        }
        let all = out.join("\n");
        let all = all.trim_end();
        let from = all.ceil_char_boundary(all.len().saturating_sub(most));
        all[from..].into()
    }
}

fn plain(l: &Line) -> String {
    let all: String = l.cells.iter().map(|c| c.0).filter(|c| *c != '\0').collect();
    all.trim_end().into()
}

/// A line as an app gets it: its number, and a text or parts of one.
fn shown(n: u64, l: &Line) -> Value {
    let color = |look: Look| if look.turned { ACCENT } else if look.faint && look.color == 0 { MUTED } else { look.color };
    let text = plain(l);
    if l.cells.iter().all(|(c, look)| *c == ' ' || (color(*look), look.bold) == (0, false)) {
        return json!({"n": n, "text": text});
    }
    let mut parts: Vec<(String, u8, bool)> = Vec::new();
    let mut left = text.chars().count();
    for (c, look) in l.cells.iter().filter(|c| c.0 != '\0') {
        if left == 0 {
            break;
        }
        left -= 1;
        match parts.last_mut() {
            // Nobody sees the colour of a space.
            Some((s, color_of, bold)) if *c == ' ' || (*color_of, *bold) == (color(*look), look.bold) => s.push(*c),
            _ => parts.push((c.to_string(), color(*look), look.bold)),
        }
    }
    let spans: Vec<Value> = parts.into_iter().map(|(text, color, bold)| {
        let mut v = json!({"text": text});
        if color > 0 {
            v["color"] = json!(COLORS[color as usize]);
        }
        if bold {
            v["bold"] = json!(true);
        }
        v
    }).collect();
    json!({"n": n, "spans": spans})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(s: &str) -> Screen {
        let mut t = Screen::new(10, 4, 1);
        t.write(s, 2);
        t
    }
    fn rows(t: &Screen) -> Vec<String> {
        t.lines.iter().skip(t.lines.len() - t.rows).map(plain).collect()
    }

    #[test]
    fn what_programs_write() {
        for (written, shows) in [
            ("one\r\ntwo", ["one", "two", "", ""]),
            // Progress writes over itself.
            ("10%\r100%\r\x1b[Kdone", ["done", "", "", ""]),
            ("abc\x08\x08X", ["aXc", "", "", ""]),
            // A full line only goes on when there is more.
            ("0123456789", ["0123456789", "", "", ""]),
            ("0123456789\r\nx", ["0123456789", "x", "", ""]),
            ("0123456789x", ["0123456789", "x", "", ""]),
            ("a\tb", ["a       b", "", "", ""]),
            // Out at the top.
            ("1\r\n2\r\n3\r\n4\r\n5", ["2", "3", "4", "5"]),
            ("a\r\nb\r\nc\x1b[2;1Hnew\x1b[1;1H\x1b[J", ["", "", "", ""]),
            ("a\r\nb\r\nc\x1b[1A\x1b[2K", ["a", "", "c", ""]),
            ("a\r\nb\r\nc\x1b[2;1H\x1b[L", ["a", "", "b", "c"]),
            ("a\r\nb\r\nc\x1b[1;1H\x1b[M", ["b", "c", "", ""]),
            ("a\r\nb\r\nc\r\nd\x1b[2;3r\x1b[3;1H\nx", ["a", "c", "x", "d"]),
            ("a\x1b[1;1H\x1bMtop", ["top", "a", "", ""]),
            ("abcdef\x1b[1;3H\x1b[2P", ["abef", "", "", ""]),
            ("abc\x1b[1;2H\x1b[2@", ["a  bc", "", "", ""]),
            ("abcdef\x1b[1;2H\x1b[3X", ["a   ef", "", "", ""]),
            // Titles, links, and what nobody knows, also cut off in the middle.
            ("\x1b]0;a title\x07ok\x1b]8;;https://a.test\x1b\\!", ["ok!", "", "", ""]),
            ("\x1b[?25l\x1b[>4;1m\x1b[?2026h\x1b[1 q\x1b=ok\x1b[12", ["ok", "", "", ""]),
            ("\x1bPq#0;2\x1b\\ok\x1b]0;x\x1b[31mred", ["okred", "", "", ""]),
            ("\x1b(0lqk\x1b(B lqk", ["┌─┐ lqk", "", "", ""]),
            ("日本x\r\n12345678é日", ["日本x", "12345678é", "日", ""]),
            ("shell\x1b[?1049h\x1b[Hvim\x1b[?1049l$", ["shell$", "", "", ""]),
        ] {
            assert_eq!(rows(&after(written)), shows, "{written:?}");
        }
        assert!(after("a\x1b[?1049hvim").words(99).ends_with("vim"));
    }

    #[test]
    fn colors_become_ours() {
        let t = after("\x1b[1;31mno\x1b[0m \x1b[38;5;2mok\x1b[38;2;250;200;0m!\x1b[39m\x1b[7mx");
        let line = t.since(1, 9999)["lines"][0].clone();
        assert_eq!(line, json!({"n": 0, "spans": [{"text": "no ", "color": "bad", "bold": true}, {"text": "ok", "color": "good"}, {"text": "!", "color": "warn"}, {"text": "x", "color": "accent"}]}));
        assert_eq!(after("\x1b[38:2::250:0:0mx\x1b[48;5;1my").pen.look.color, 2);
    }

    #[test]
    fn only_what_is_new() {
        let mut t = after("one\r\ntwo\r\n");
        t.write("three", 3);
        let new = t.since(2, 9999);
        assert_eq!((&new["lines"], &new["end"], &new["pen"]), (&json!([{"n": 2, "text": "three"}]), &json!(3), &json!([2, 5])));
        for n in 0..1000 {
            t.write(&format!("\r\nline {n}"), 4 + n);
        }
        assert_eq!((t.first, t.lines.len()), (1003 - KEPT as u64 - 4, KEPT + 4));
        let some = t.since(0, 200);
        assert_eq!((&some["end"], some["lines"].as_array().unwrap().last().unwrap()), (&json!(1003), &json!({"n": 1002, "text": "line 999"})));
        assert_eq!(some["first"], some["lines"][0]["n"]);
        // One long text can't take more than many short ones.
        t.write(&"x\n".repeat(100_000), 2000);
        assert!(t.lines.len() == KEPT + 4 && t.lines.capacity() < 4 * KEPT);
    }

    #[test]
    fn what_is_said_back() {
        let mut t = after("ab\x1b[6n\x1b[c\x1b[5n");
        assert_eq!(t.reply(), "\x1b[1;3R\x1b[?1;2c\x1b[0n");
        t.write(&"\x1b[c".repeat(1000), 3);
        assert!(t.reply().len() <= MAX_REPLY && t.reply().is_empty());
        assert_eq!((t.key("up"), t.key("ctrl-c"), t.key("ctrl-"), t.key("x")), (Some("\x1b[A".into()), Some("\x03".into()), None, None));
        assert_eq!(t.text("a\x1b[201~\nb\u{3}"), "a[201~\rb");
        t.write("\x1b[?1h\x1b[?2004h", 4);
        assert_eq!((t.key("up").unwrap().as_str(), t.text("a\nb").as_str(), t.text("ls").as_str()), ("\x1bOA", "\x1b[200~a\rb\x1b[201~", "ls"));
    }

    /// Whatever comes, in whatever pieces, it goes on and stays small.
    #[test]
    fn nonsense() {
        let bits = ["\x1b[", "\x1b", "[", "?", ";", "9999", "1", "4", "0", "H", "r", "J", "K", "L", "M", "P", "@", "X", "S", "T", "m", "h", "l", "1049", "日", "x", "\r", "\n", "\t", "\x08", "\x1b]", "\x07", "\\", "\x1b(0", "38;5;", "38:2:", "u", "s", "\x1b7", "\x1b8", "\x1bM", "\x1bc", "\u{9b}", "A", "B"];
        let mut n = 7_u64;
        let mut next = |most: usize| {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (n >> 33) as usize % most
        };
        for round in 0..3000 {
            let mut t = Screen::new(next(30) as u64, next(12) as u64, 1);
            for v in 2..60 {
                let s: String = (0..next(12)).map(|_| bits[next(bits.len())]).collect();
                t.write(&s, v);
                if next(10) == 0 {
                    t.resize(next(40) as u64, next(20) as u64, v);
                }
                let seen = t.since(0, 5000);
                assert!(t.pen.row < t.rows && t.pen.col < t.cols && t.lines.len() >= t.rows, "round {round}: {s:?}");
                assert!(t.lines.iter().all(|l| l.cells.len() <= MAX_COLS) && seen["end"].as_u64() > seen["pen"][0].as_u64(), "round {round}: {s:?} {seen}");
            }
        }
    }
}
