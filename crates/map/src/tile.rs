//! Reading a tile: Mapbox's format, with OpenMapTiles' names for what is in it.
//! What isn't understood is left out, and what is damaged is refused as a whole.
use crate::view::long;
use alloc::{boxed::Box, string::String, vec::Vec};
use core::ops::Range;

/// How far it is across a tile, in the units of its points. They may be a little outside.
pub const SIDE: i32 = 8192;
/// No honest tile comes near these, and they bound what one can cost. The centre of Paris has 160 000 points.
const MOST_POINTS: usize = 600_000;
const MOST_FEATURES: usize = 200_000;
const MOST_LABELS: usize = 6000;
const LONGEST_NAME: usize = 80;
/// In bytes. Thousands of things can share a value, and each looks at it again.
const LONGEST_VALUE: usize = 256;

/// A tile that isn't one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damaged;

/// What covers the ground, in the order it's drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Area {
    Homes,
    Works,
    Care,
    Farm,
    Grass,
    Wood,
    Sand,
    Rock,
    Ice,
    Pitch,
    Water,
    Paved,
    Airfield,
    Building,
}

/// What goes along a line, in the order it's drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Way {
    Stream,
    River,
    Ferry,
    Taxiway,
    Runway,
    Path,
    Track,
    Service,
    Rail,
    Minor,
    Tertiary,
    Secondary,
    Primary,
    Trunk,
    Motorway,
    Region,
    Country,
}

/// What a name is for, the most important first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    Country,
    City,
    Region,
    Town,
    Ocean,
    Village,
    Airport,
    Lake,
    Pond,
    Suburb,
    Peak,
    Hamlet,
    Place,
    House,
}

/// Some lines or outlines of the same kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Part<K> {
    pub kind: K,
    /// Whether it's below the ground.
    pub below: bool,
    /// From left, top to right, bottom.
    pub reach: [i16; 4],
    lines: Range<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub mark: Mark,
    /// The lower, the more important among its kind.
    pub rank: u8,
    pub at: [i16; 2],
    pub name: Words,
}

/// A name in a tile. `Tile::text` says what it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Words {
    from: u32,
    len: u8,
}

/// The name of a street, to write along it where it's straight for longest.
#[derive(Clone, Debug, PartialEq)]
pub struct Street {
    pub kind: Way,
    pub name: Words,
    pub from: [i16; 2],
    pub to: [i16; 2],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tile {
    points: Vec<[i16; 2]>,
    /// Where each line ends in `points`.
    ends: Vec<u32>,
    /// All names, one after the other. Each by itself would be thousands of little pieces of memory.
    text: String,
    pub areas: Vec<Part<Area>>,
    pub ways: Vec<Part<Way>>,
    pub streets: Vec<Street>,
    pub labels: Vec<Label>,
}

impl Tile {
    pub fn read(data: &[u8]) -> Result<Tile, Damaged> {
        let mut tile = Tile::default();
        let mut fields = Fields(data);
        let mut features = 0;
        while let Some((n, value)) = fields.next()? {
            if let (3, Value::Bytes(layer)) = (n, value) {
                tile.layer(layer, &mut features)?;
            }
        }
        // Drawn in this order, and those of one kind together.
        tile.areas.sort_by_key(|a| a.kind);
        tile.ways.sort_by_key(|w| (w.kind, w.below));
        tile.labels.sort_by_key(|l| (l.mark, l.rank));
        tile.labels.truncate(MOST_LABELS);
        tile.streets.sort_by_key(|s| core::cmp::Reverse(s.kind));
        tile.streets.truncate(MOST_LABELS);
        let all = core::mem::take(&mut tile.text);
        for name in tile.labels.iter_mut().map(|l| &mut l.name).chain(tile.streets.iter_mut().map(|s| &mut s.name)) {
            *name = add(&mut tile.text, words(&all, *name));
        }
        // What was left out still has its place until then, and that can be most of it.
        tile.labels.shrink_to_fit();
        tile.streets.shrink_to_fit();
        tile.areas.shrink_to_fit();
        tile.ways.shrink_to_fit();
        tile.ends.shrink_to_fit();
        tile.points.shrink_to_fit();
        tile.text.shrink_to_fit();
        Ok(tile)
    }

    pub fn text(&self, name: Words) -> &str {
        words(&self.text, name)
    }

    /// The lines or outlines of a part.
    pub fn lines<K>(&self, part: &Part<K>) -> impl Iterator<Item = &[[i16; 2]]> {
        part.lines.clone().map(|i| self.line(i))
    }

    fn line(&self, i: u32) -> &[[i16; 2]] {
        let start = if i == 0 { 0 } else { self.ends[i as usize - 1] };
        &self.points[start as usize..self.ends[i as usize] as usize]
    }

    /// About how many bytes it takes to keep.
    pub fn weight(&self) -> usize {
        fn room<T>(list: &Vec<T>) -> usize {
            list.capacity() * size_of::<T>()
        }
        room(&self.points) + room(&self.ends) + room(&self.areas) + room(&self.ways) + room(&self.streets) + room(&self.labels) + self.text.capacity() + size_of::<Tile>()
    }

    fn layer(&mut self, data: &[u8], count: &mut usize) -> Result<(), Damaged> {
        let (mut name, mut extent) = (&b""[..], 4096);
        let (mut features, mut keys, mut values) = (Vec::new(), Vec::new(), Vec::new());
        let mut fields = Fields(data);
        while let Some(field) = fields.next()? {
            match field {
                (1, Value::Bytes(b)) => name = b,
                (2, Value::Bytes(b)) => features.push(b),
                (3, Value::Bytes(b)) => keys.push(b),
                (4, Value::Bytes(b)) => values.push(b),
                (5, Value::Number(n)) => extent = n,
                _ => {}
            }
        }
        let Some(layer) = Layer::named(name) else { return Ok(()) };
        *count += features.len();
        if !(1..=65_536).contains(&extent) || *count > MOST_FEATURES {
            return Err(Damaged);
        }
        let key = |k: &str| keys.iter().position(|have| *have == k.as_bytes()).unwrap_or(usize::MAX);
        let known = KEYS.map(key);
        for data in features {
            let (mut tags, mut kind, mut geometry) = (&b""[..], 0, &b""[..]);
            let mut fields = Fields(data);
            while let Some(field) = fields.next()? {
                match field {
                    (2, Value::Bytes(b)) => tags = b,
                    (3, Value::Number(n)) => kind = n,
                    (4, Value::Bytes(b)) => geometry = b,
                    _ => {}
                }
            }
            let mut says = Says([None; KEYS.len()]);
            while !tags.is_empty() {
                let (k, v) = (varint(&mut tags)? as usize, varint(&mut tags)? as usize);
                if let Some(i) = known.iter().position(|have| *have == k) {
                    says.0[i] = values.get(v).copied().filter(|v| v.len() <= LONGEST_VALUE);
                }
            }
            self.feature(layer, &says, kind, geometry, extent as i64)?;
        }
        Ok(())
    }

    fn feature(&mut self, layer: Layer, says: &Says, kind: u64, geometry: &[u8], extent: i64) -> Result<(), Damaged> {
        let below = says.is("brunnel", "tunnel");
        let class = says.text("class");
        match (layer, kind) {
            (Layer::Water | Layer::Ground | Layer::Building | Layer::Airfield | Layer::Road, 3) => {
                let area = match (layer, class) {
                    _ if below => return Ok(()),
                    (Layer::Water, _) => Area::Water,
                    (Layer::Building, _) => Area::Building,
                    (Layer::Airfield, "runway" | "taxiway" | "apron" | "helipad") => Area::Paved,
                    (Layer::Airfield, _) => Area::Airfield,
                    (Layer::Road, _) => Area::Paved,
                    (_, "wood" | "forest") => Area::Wood,
                    (_, "grass" | "wetland" | "park" | "cemetery" | "zoo" | "national_park" | "nature_reserve" | "protected_area") => Area::Grass,
                    (_, "farmland") => Area::Farm,
                    (_, "sand") => Area::Sand,
                    (_, "rock") => Area::Rock,
                    (_, "ice") => Area::Ice,
                    (_, "residential" | "suburb" | "neighbourhood" | "quarter") => Area::Homes,
                    (_, "industrial" | "commercial" | "retail" | "railway" | "quarry" | "military") => Area::Works,
                    (_, "hospital" | "school" | "university" | "college" | "kindergarten" | "library") => Area::Care,
                    (_, "pitch" | "track" | "stadium" | "playground") => Area::Pitch,
                    _ => return Ok(()),
                };
                if let Some((lines, reach)) = self.shape(geometry, 3, extent)? {
                    self.areas.push(Part { kind: area, below, reach, lines });
                }
            }
            (Layer::Stream | Layer::Road | Layer::Airfield | Layer::Border, 2) => {
                let way = match (layer, class) {
                    (Layer::Stream, _) if below => return Ok(()),
                    (Layer::Stream, "river" | "canal") => Way::River,
                    (Layer::Stream, _) => Way::Stream,
                    (Layer::Airfield, "runway") => Way::Runway,
                    (Layer::Airfield, _) => Way::Taxiway,
                    (Layer::Border, _) if says.number("maritime") == Some(1) => return Ok(()),
                    (Layer::Border, _) => match says.number("admin_level") {
                        Some(2) => Way::Country,
                        Some(3 | 4) => Way::Region,
                        _ => return Ok(()),
                    },
                    _ => match Way::road(class) {
                        Some(w) => w,
                        None => return Ok(()),
                    },
                };
                if let Some((lines, reach)) = self.shape(geometry, 2, extent)? {
                    self.ways.push(Part { kind: way, below, reach, lines });
                }
            }
            (Layer::RoadName, 2) => {
                let (Some(kind), Some(name)) = (Way::road(class), says.name(false)) else { return Ok(()) };
                let from = (self.points.len(), self.ends.len());
                let lines = self.shape(geometry, 2, extent)?.map_or(0..0, |s| s.0);
                let far = |(a, b): &([i16; 2], [i16; 2])| long(b[0] as f64 - a[0] as f64, b[1] as f64 - a[1] as f64);
                let longest = lines.map(|i| straight(self.line(i))).max_by(|a, b| far(a).total_cmp(&far(b)));
                self.points.truncate(from.0);
                self.ends.truncate(from.1);
                if let Some((from, to)) = longest {
                    let name = add(&mut self.text, &name);
                    self.streets.push(Street { kind, name, from, to });
                }
            }
            (Layer::Place | Layer::WaterName | Layer::Poi | Layer::Peak | Layer::Airport | Layer::House, 1 | 2) => {
                let mark = match (layer, class) {
                    (Layer::Place, "country") => Mark::Country,
                    (Layer::Place, "state" | "province") => Mark::Region,
                    (Layer::Place, "city") => Mark::City,
                    (Layer::Place, "town") => Mark::Town,
                    (Layer::Place, "village" | "island") => Mark::Village,
                    (Layer::Place, "suburb" | "borough" | "quarter" | "neighbourhood") => Mark::Suburb,
                    (Layer::Place, "hamlet" | "isolated_dwelling") => Mark::Hamlet,
                    (Layer::Place, _) => return Ok(()),
                    (Layer::WaterName, "ocean" | "sea" | "bay" | "strait") => Mark::Ocean,
                    (Layer::WaterName, "lake" | "river") => Mark::Lake,
                    (Layer::WaterName, _) => Mark::Pond,
                    (Layer::Peak, _) => Mark::Peak,
                    (Layer::Airport, _) => Mark::Airport,
                    (Layer::House, _) => Mark::House,
                    _ => Mark::Place,
                };
                let name = if layer == Layer::House { clean(says.text("housenumber")) } else { says.name(true) };
                let Some(name) = name else { return Ok(()) };
                let from = (self.points.len(), self.ends.len());
                let at = match self.shape(geometry, kind as u8, extent)? {
                    Some((lines, _)) => {
                        let line = self.line(lines.start);
                        line.get(line.len() / 2).copied()
                    }
                    None => None,
                };
                self.points.truncate(from.0);
                self.ends.truncate(from.1);
                let rank = says.number("rank").unwrap_or(200).min(255) as u8;
                if let Some(at) = at.filter(|p| p.iter().all(|v| (0..SIDE as i16).contains(v))) {
                    let name = add(&mut self.text, &name);
                    self.labels.push(Label { mark, rank, at, name });
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Read the lines of something. Points have one each, lines need two, and outlines three.
    fn shape(&mut self, mut data: &[u8], kind: u8, extent: i64) -> Result<Option<Lines>, Damaged> {
        let first = self.ends.len() as u32;
        let mut reach = [i16::MAX, i16::MAX, i16::MIN, i16::MIN];
        let (mut x, mut y) = (0i64, 0i64);
        let mut start = self.points.len();
        let place = |v: i64| (v * SIDE as i64 / extent).clamp(-SIDE as i64, 2 * SIDE as i64) as i16;
        while !data.is_empty() {
            let command = varint(&mut data)?;
            let (what, times) = (command & 7, command >> 3);
            match what {
                1 | 2 => {
                    for _ in 0..times {
                        if what == 1 {
                            self.end(&mut start, kind);
                        }
                        let (dx, dy) = (signed(varint(&mut data)?), signed(varint(&mut data)?));
                        (x, y) = (x.saturating_add(dx).clamp(-1 << 40, 1 << 40), y.saturating_add(dy).clamp(-1 << 40, 1 << 40));
                        let p = [place(x), place(y)];
                        // Small tiles have many points in the same place.
                        if self.points.len() > start && self.points.last() == Some(&p) {
                            continue;
                        }
                        self.points.push(p);
                        reach = [reach[0].min(p[0]), reach[1].min(p[1]), reach[2].max(p[0]), reach[3].max(p[1])];
                    }
                    if self.points.len() > MOST_POINTS {
                        return Err(Damaged);
                    }
                }
                // An outline goes back to its start anyway.
                7 => {}
                _ => return Err(Damaged),
            }
        }
        self.end(&mut start, kind);
        let last = self.ends.len() as u32;
        Ok((last > first).then_some((first..last, reach)))
    }

    /// Keep the line since `start`, if there is enough of it.
    fn end(&mut self, start: &mut usize, needs: u8) {
        if self.points.len() - *start >= needs as usize {
            self.ends.push(self.points.len() as u32);
        } else {
            self.points.truncate(*start);
        }
        *start = self.points.len();
    }
}

impl Way {
    fn road(class: &str) -> Option<Way> {
        Some(match class.trim_end_matches("_construction") {
            "motorway" => Way::Motorway,
            "trunk" => Way::Trunk,
            "primary" => Way::Primary,
            "secondary" => Way::Secondary,
            "tertiary" => Way::Tertiary,
            "minor" | "raceway" | "busway" => Way::Minor,
            "service" => Way::Service,
            "track" => Way::Track,
            "path" => Way::Path,
            "rail" | "transit" => Way::Rail,
            "ferry" => Way::Ferry,
            _ => return None,
        })
    }

    /// Whether cars drive on it, so that it's drawn with an edge.
    pub fn is_road(self) -> bool {
        (Way::Service..=Way::Motorway).contains(&self) && self != Way::Rail
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    Water,
    Stream,
    Ground,
    Building,
    Airfield,
    Road,
    RoadName,
    Border,
    Place,
    WaterName,
    Poi,
    Peak,
    Airport,
    House,
}

impl Layer {
    fn named(name: &[u8]) -> Option<Layer> {
        Some(match name {
            b"water" => Layer::Water,
            b"waterway" => Layer::Stream,
            b"landcover" | b"landuse" | b"park" => Layer::Ground,
            b"building" => Layer::Building,
            b"aeroway" => Layer::Airfield,
            b"transportation" => Layer::Road,
            b"transportation_name" => Layer::RoadName,
            b"boundary" => Layer::Border,
            b"place" => Layer::Place,
            b"water_name" => Layer::WaterName,
            b"poi" => Layer::Poi,
            b"mountain_peak" => Layer::Peak,
            b"aerodrome_label" => Layer::Airport,
            b"housenumber" => Layer::House,
            _ => return None,
        })
    }
}

/// Which lines something is made of, and how far those reach: to the left, up, right and down.
type Lines = (Range<u32>, [i16; 4]);

/// All that is ever asked about a thing.
const KEYS: [&str; 10] = ["class", "brunnel", "maritime", "admin_level", "name_en", "name:latin", "name", "rank", "housenumber", "name:en"];

/// What a tile says about one thing, by `KEYS`.
struct Says<'a>([Option<&'a [u8]>; KEYS.len()]);

impl<'a> Says<'a> {
    fn of(&self, key: &str) -> Option<&'a [u8]> {
        self.0[KEYS.iter().position(|k| *k == key)?]
    }

    fn text(&self, key: &str) -> &'a str {
        match self.of(key).map(|v| Fields(v).next()) {
            Some(Ok(Some((1, Value::Bytes(b))))) => core::str::from_utf8(b).unwrap_or(""),
            _ => "",
        }
    }

    fn is(&self, key: &str, value: &str) -> bool {
        self.text(key) == value
    }

    fn number(&self, key: &str) -> Option<u64> {
        match Fields(self.of(key)?).next() {
            Ok(Some((4 | 5, Value::Number(n)))) => Some(n),
            Ok(Some((6, Value::Number(n)))) => Some(signed(n).max(0) as u64),
            _ => None,
        }
    }

    /// Places are called what we call them, and streets what their signs say.
    fn name(&self, ours: bool) -> Option<Box<str>> {
        let first: &[&str] = if ours { &["name_en", "name:en", "name:latin", "name"] } else { &["name:latin", "name"] };
        first.iter().find_map(|k| clean(self.text(k)))
    }
}

/// From where to where this line is straight for longest.
fn straight(line: &[[i16; 2]]) -> ([i16; 2], [i16; 2]) {
    let way = |a: [i16; 2], b: [i16; 2]| (b[0] as f64 - a[0] as f64, b[1] as f64 - a[1] as f64);
    let (mut best, mut most) = ((line[0], line[0]), 0.0);
    let mut start = line[0];
    for pair in line.windows(2) {
        let (so_far, next) = (way(start, pair[0]), way(pair[0], pair[1]));
        let (a, b) = (long(so_far.0, so_far.1), long(next.0, next.1));
        // Within about ten degrees, or too short to matter.
        if a > 0.0 && b > a / 20.0 && so_far.0 * next.0 + so_far.1 * next.1 < 0.985 * a * b {
            start = pair[0];
        }
        let all = way(start, pair[1]);
        if long(all.0, all.1) > most {
            (best, most) = ((start, pair[1]), long(all.0, all.1));
        }
    }
    best
}

fn words(all: &str, name: Words) -> &str {
    all.get(name.from as usize..name.from as usize + name.len as usize).unwrap_or("")
}

/// Names are never longer than `LONGEST_NAME`.
fn add(all: &mut String, name: &str) -> Words {
    let from = all.len() as u32;
    all.push_str(name);
    Words { from, len: name.len() as u8 }
}

/// A name that is safe to draw: one line, and not too long.
fn clean(name: &str) -> Option<Box<str>> {
    let mut out = String::new();
    for word in name.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()) {
        if out.len() + word.len() > LONGEST_NAME {
            break;
        }
        out.push_str(if out.is_empty() { "" } else { " " });
        out.push_str(word);
    }
    (!out.is_empty()).then(|| out.into())
}

fn signed(n: u64) -> i64 {
    (n >> 1) as i64 ^ -((n & 1) as i64)
}

fn varint(data: &mut &[u8]) -> Result<u64, Damaged> {
    let mut out = 0;
    for shift in (0..64).step_by(7) {
        let (first, rest) = data.split_first().ok_or(Damaged)?;
        *data = rest;
        out |= ((first & 127) as u64) << shift;
        if first & 128 == 0 {
            return Ok(out);
        }
    }
    Err(Damaged)
}

enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    Other,
}

/// The fields of a message, one after the other.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn next(&mut self) -> Result<Option<(u64, Value<'a>)>, Damaged> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let tag = varint(&mut self.0)?;
        let value = match tag & 7 {
            0 => Value::Number(varint(&mut self.0)?),
            1 => self.take(8).map(|_| Value::Other)?,
            2 => {
                let n = varint(&mut self.0)?;
                Value::Bytes(self.take(n)?)
            }
            5 => self.take(4).map(|_| Value::Other)?,
            _ => return Err(Damaged),
        };
        Ok(Some((tag >> 3, value)))
    }

    fn take(&mut self, n: u64) -> Result<&'a [u8], Damaged> {
        let n = usize::try_from(n).map_err(|_| Damaged)?;
        let (part, rest) = self.0.split_at_checked(n).ok_or(Damaged)?;
        self.0 = rest;
        Ok(part)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    /// It's built in, so it has to be good.
    #[test]
    fn the_world_is_there() {
        let world = Tile::read(crate::WORLD).unwrap();
        assert!(world.areas.iter().all(|a| a.kind == Area::Water) && world.ways.iter().all(|w| w.kind == Way::Country));
        let names = |mark| world.labels.iter().filter(move |l| l.mark == mark).map(|l| world.text(l.name));
        assert!(names(Mark::Country).count() > 150 && names(Mark::City).any(|n| n == "Paris"));
        // A place that is on land is in none of the outlines that fill in the sea.
        assert!(world.weight() < 200_000);
    }

    #[test]
    fn half_a_tile_is_refused() {
        for n in [1, 100, crate::WORLD.len() / 2, crate::WORLD.len() - 1] {
            assert_eq!(Tile::read(&crate::WORLD[..n]), Err(Damaged));
        }
        assert_eq!(Tile::read(b"<html>Too many requests</html>"), Err(Damaged));
        assert_eq!(Tile::read(b""), Ok(Tile::default()));
    }

    /// A tile with one area that zigzags this often, in two bytes each time.
    fn zigzag(times: u32) -> Vec<u8> {
        let number = |mut n: u32, out: &mut Vec<u8>| {
            while n > 127 {
                out.push(n as u8 | 128);
                n >>= 7;
            }
            out.push(n as u8);
        };
        let field = |n: u8, value: &[u8], out: &mut Vec<u8>| {
            out.push(n << 3 | 2);
            number(value.len() as u32, out);
            out.extend(value);
        };
        let (mut line, mut feature, mut layer, mut tile) = (vec![9, 0, 0], vec![3 << 3, 3], vec![], vec![]);
        number(times << 3 | 2, &mut line);
        (0..times).for_each(|i| line.extend([i as u8 % 2 + 1, 2]));
        field(4, &line, &mut feature);
        field(1, b"water", &mut layer);
        field(2, &feature, &mut layer);
        field(3, &layer, &mut tile);
        tile
    }

    #[test]
    fn a_tile_can_only_cost_so_much() {
        assert_eq!(Tile::read(&zigzag(1000)).unwrap().points.len(), 1001);
        assert_eq!(Tile::read(&zigzag(MOST_POINTS as u32 + 1)), Err(Damaged));
    }

    /// What it takes to keep is what it says, also after most of its names were left out.
    #[test]
    fn a_tile_weighs_what_it_keeps() {
        let field = |n: u8, value: &[u8]| {
            let mut out = vec![n << 3 | 2];
            let mut long = value.len();
            while long > 127 {
                out.push(long as u8 | 128);
                long >>= 7;
            }
            out.push(long as u8);
            out.extend(value);
            out
        };
        let place = field(2, &[field(2, &[0, 0, 1, 0]), vec![3 << 3, 1], field(4, &[9, 2, 2])].concat());
        let layer = [field(1, b"place"), place.repeat(100_000), field(3, b"class"), field(3, b"name"), field(4, &field(1, b"city"))].concat();
        let tile = Tile::read(&field(3, &layer)).unwrap();
        assert_eq!((tile.labels.len(), tile.labels.capacity()), (MOST_LABELS, MOST_LABELS));
        assert!(tile.weight() < MOST_LABELS * 100);
    }

    /// Everything in a tile can share one value, which is read again for each.
    #[test]
    fn what_many_things_share_is_short() {
        let named = |name: &str| {
            let field = |n: u8, value: &[u8]| {
                let mut out = vec![n << 3 | 2, value.len() as u8 & 127 | 128, (value.len() >> 7) as u8];
                out.extend(value);
                out
            };
            let place = [field(2, &[0, 0, 1, 1]), vec![3 << 3, 1], field(4, &[9, 2, 2])].concat();
            let says = |text: &str| field(4, &field(1, text.as_bytes()));
            let layer = [field(1, b"place"), field(2, &place), field(3, b"class"), field(3, b"name"), says("city"), says(name)].concat();
            Tile::read(&field(3, &layer)).unwrap().labels.len()
        };
        assert_eq!((named("Paris"), named(&"a ".repeat(120)), named(&"a ".repeat(LONGEST_VALUE / 2))), (1, 1, 0));
    }

    #[test]
    fn a_name_goes_where_the_street_is_straight() {
        let bent = [[0, 0], [100, 0], [100, 300], [102, 301], [110, 900], [500, 900]];
        assert_eq!(straight(&bent), ([100, 0], [110, 900]));
        assert_eq!(straight(&[[-8192, -8192], [16384, 16384]]), ([-8192, -8192], [16384, 16384]));
    }

    #[test]
    fn names_are_one_short_line() {
        assert_eq!(clean(" New\n\u{0}York  "), Some("New York".into()));
        assert_eq!(clean("\n"), None);
        assert!(clean(&"very ".repeat(100)).unwrap().len() <= LONGEST_NAME);
    }
}
