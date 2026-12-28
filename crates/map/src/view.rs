use alloc::vec::Vec;
use core::f64::consts::PI;

/// The projection has no poles: this far north and south, the world is a square.
pub const MOST_LAT: f64 = 85.05;
pub const MOST_ZOOM: f64 = 20.0;
/// The most detailed tiles there are. Closer up, these are drawn larger.
pub const DEEPEST: u8 = 14;
/// How large the world is at zoom 0, as on every other map on the web.
const WORLD: f64 = 256.0;
/// No screen needs more tiles than this at once.
const MOST_TILES: usize = 60;

/// Where a map looks: the place in its middle, in degrees, and how close.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub lat: f64,
    pub lon: f64,
    pub zoom: f64,
}

impl Spot {
    /// The same, within the world and without digits that nobody can see. What
    /// isn't a number becomes 0.
    pub fn tidy(self) -> Spot {
        let sane = |v: f64| if v.is_finite() { v } else { 0.0 };
        let round = |v: f64, n: f64| libm::round(v * n) / n;
        Spot {
            lat: round(sane(self.lat).clamp(-MOST_LAT, MOST_LAT), 1e6),
            lon: round(around(sane(self.lon)), 1e6),
            zoom: round(sane(self.zoom).clamp(0.0, MOST_ZOOM), 100.0),
        }
    }
}

/// The same longitude, from -180 to 180.
fn around(lon: f64) -> f64 {
    if (-180.0..=180.0).contains(&lon) { lon } else { lon - 360.0 * libm::floor((lon + 180.0) / 360.0) }
}

/// How many kilometres it is from one place to another, straight over the round earth.
pub fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    let half = |a: f64, b: f64| libm::sin((b - a) * PI / 360.0);
    let (up, aside) = (half(a.0, b.0), half(a.1, b.1));
    let part = up * up + aside * aside * libm::cos(a.0 * PI / 180.0) * libm::cos(b.0 * PI / 180.0);
    2.0 * 6371.0 * libm::asin(libm::sqrt(part.min(1.0)))
}

/// How long a line is that goes this far across and down.
pub fn long(dx: f64, dy: f64) -> f64 {
    libm::sqrt(dx * dx + dy * dy)
}

/// How many degrees it goes down for someone who reads along it, from -90 to 90.
pub fn slant(dx: f64, dy: f64) -> i32 {
    let (dx, dy) = if dx < 0.0 { (-dx, -dy) } else { (dx, dy) };
    libm::round(libm::atan2(dy, dx) * 180.0 / PI) as i32
}

/// Where a place is on the square world, from 0 to 1 to the east and to the south.
pub fn project(lat: f64, lon: f64) -> (f64, f64) {
    let lat = lat.clamp(-MOST_LAT, MOST_LAT) * PI / 180.0;
    ((lon + 180.0) / 360.0, 0.5 - libm::log(libm::tan(PI / 4.0 + lat / 2.0)) / (2.0 * PI))
}

/// And back: its latitude and longitude.
pub fn unproject((x, y): (f64, f64)) -> (f64, f64) {
    let lat = (2.0 * libm::atan(libm::exp((0.5 - y) * 2.0 * PI)) - PI / 2.0) * 180.0 / PI;
    (lat.clamp(-MOST_LAT, MOST_LAT), around(x * 360.0 - 180.0))
}

/// One piece of the map: how many times the world was halved, and which piece that is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TileId {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

impl TileId {
    pub const WORLD: TileId = TileId { z: 0, x: 0, y: 0 };

    /// The one that this is a quarter of.
    pub fn above(self) -> Option<TileId> {
        (self.z > 0).then(|| TileId { z: self.z - 1, x: self.x / 2, y: self.y / 2 })
    }

    pub fn exists(self) -> bool {
        self.z <= DEEPEST && self.x >> self.z == 0 && self.y >> self.z == 0
    }
}

/// A map of some size, and what it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// What is in its middle, as `project` says it.
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
    pub w: i32,
    pub h: i32,
}

impl View {
    /// It never shows anything above or below the world, so a large map can't be far away.
    pub fn new(spot: Spot, w: i32, h: i32) -> View {
        let spot = spot.tidy();
        let (x, y) = project(spot.lat, spot.lon);
        View { x, y, zoom: spot.zoom, w: w.max(1), h: h.max(1) }.within()
    }

    fn within(mut self) -> View {
        self.zoom = self.zoom.clamp(libm::log2(self.h as f64 / WORLD).clamp(0.0, MOST_ZOOM), MOST_ZOOM);
        let half = (self.h as f64 / 2.0 / self.world()).min(0.5);
        self.y = self.y.clamp(half, 1.0 - half);
        self.x -= libm::floor(self.x);
        self
    }

    /// How large the whole world would be.
    pub fn world(&self) -> f64 {
        WORLD * libm::exp2(self.zoom)
    }

    pub fn spot(&self) -> Spot {
        let (lat, lon) = unproject((self.x, self.y));
        Spot { lat, lon, zoom: self.zoom }.tidy()
    }

    /// Where a place is, from the top left corner. Of all the times that the world
    /// goes around, it's the one closest to the middle.
    pub fn find(&self, lat: f64, lon: f64) -> (f64, f64) {
        let (x, y) = project(lat, lon);
        let dx = x - self.x;
        ((dx - libm::round(dx)) * self.world() + self.w as f64 / 2.0, (y - self.y) * self.world() + self.h as f64 / 2.0)
    }

    /// The same for places that belong together, such as those along a route:
    /// each is next to the one before it, also where the world starts again.
    pub fn follow(&self, places: impl Iterator<Item = (f64, f64)>) -> Vec<(f64, f64)> {
        let world = self.world();
        let mut before: Option<f64> = None;
        places
            .map(|(lat, lon)| {
                let (mut x, y) = self.find(lat, lon);
                if let Some(b) = before {
                    x -= libm::round((x - b) / world) * world;
                }
                before = Some(x);
                (x, y)
            })
            .collect()
    }

    /// The latitude and longitude at this point.
    pub fn place(&self, x: f64, y: f64) -> (f64, f64) {
        let world = self.world();
        let (lat, lon) = unproject((self.x + (x - self.w as f64 / 2.0) / world, self.y + (y - self.h as f64 / 2.0) / world));
        let round = |v: f64| libm::round(v * 1e6) / 1e6;
        (round(lat), round(lon))
    }

    /// Pulled along by this much.
    pub fn moved(&self, dx: f64, dy: f64) -> View {
        View { x: self.x - dx / self.world(), y: self.y - dy / self.world(), ..*self }.within()
    }

    /// Closer by this much, while what is at `x, y` stays there.
    pub fn zoomed(&self, by: f64, x: f64, y: f64) -> View {
        let near = View { zoom: self.zoom + by, ..*self }.within();
        let part = 1.0 / self.world() - 1.0 / near.world();
        let (dx, dy) = (x - self.w as f64 / 2.0, y - self.h as f64 / 2.0);
        View { x: self.x + dx * part, y: self.y + dy * part, ..near }.within()
    }

    /// All of these places, with some room around them, and no closer than `most`.
    pub fn around(places: &[(f64, f64)], w: i32, h: i32, most: f64) -> Option<Spot> {
        let mut at: Vec<(f64, f64)> = places.iter().map(|(lat, lon)| project(*lat, *lon)).collect();
        let first = at.first()?;
        let (mut top, mut bottom) = (first.1, first.1);
        for p in &at {
            (top, bottom) = (top.min(p.1), bottom.max(p.1));
        }
        // The world is round: it starts after the widest gap between them.
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (last, mut left) = (at.last()?.0, at[0].0);
        let mut gap = left + 1.0 - last;
        for pair in at.windows(2) {
            if pair[1].0 - pair[0].0 > gap {
                (gap, left) = (pair[1].0 - pair[0].0, pair[1].0);
            }
        }
        let wide = 1.0 - gap;
        let room = |side: i32| (side - 96).max(side / 2).max(1) as f64;
        let fits = |long: f64, side: i32| if long > 0.0 { libm::log2(room(side) / long / WORLD) } else { MOST_ZOOM };
        let zoom = fits(wide, w).min(fits(bottom - top, h)).min(most).max(0.0);
        let (lat, lon) = unproject((left + wide / 2.0, (top + bottom) / 2.0));
        Some(Spot { lat, lon, zoom }.tidy())
    }

    /// How many times the tiles for it have been halved. Each is from 512 to 1024 wide.
    pub fn depth(&self) -> u8 {
        (libm::floor(self.zoom) - 1.0).clamp(0.0, DEEPEST as f64) as u8
    }

    /// The tiles in it, those closest to the middle first, and in which round of the world each is.
    pub fn tiles(&self) -> Vec<(TileId, i32)> {
        let z = self.depth();
        let n = 1i64 << z;
        let side = self.world() / n as f64;
        let range = |middle: f64, long: i32| {
            let middle = middle * n as f64;
            let half = long as f64 / 2.0 / side;
            (libm::floor(middle - half) as i64, libm::floor(middle + half) as i64)
        };
        let ((left, right), (top, bottom)) = (range(self.x, self.w), range(self.y, self.h));
        let mut out = Vec::new();
        for y in top.max(0)..=bottom.min(n - 1) {
            for x in left..=right.min(left + MOST_TILES as i64) {
                let (dx, dy) = (x as f64 + 0.5 - self.x * n as f64, y as f64 + 0.5 - self.y * n as f64);
                let id = TileId { z, x: x.rem_euclid(n) as u32, y: y as u32 };
                out.push((dx * dx + dy * dy, id, x.div_euclid(n) as i32));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.truncate(MOST_TILES);
        out.into_iter().map(|(_, id, round)| (id, round)).collect()
    }

    /// How long so many metres are at this latitude.
    pub fn long(&self, metres: f64, lat: f64) -> f64 {
        const AROUND: f64 = 40_075_016.7;
        metres / AROUND * self.world() / libm::cos(lat.clamp(-MOST_LAT, MOST_LAT) * PI / 180.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_this_far_apart() {
        let (paris, sydney) = ((48.8566, 2.3522), (-33.8688, 151.2093));
        assert!((apart(paris, sydney) - 16_960.0).abs() < 20.0);
        // Also where one day ends and the next begins, and to the other side of the world.
        assert!((apart((0.0, 179.5), (0.0, -179.5)) - 111.2).abs() < 0.1);
        assert!((apart((90.0, 0.0), (-90.0, 0.0)) - 20_015.0).abs() < 1.0 && apart(paris, paris) == 0.0);
    }
    extern crate std;

    fn close(a: (f64, f64), b: (f64, f64), by: f64) {
        assert!((a.0 - b.0).abs() < by && (a.1 - b.1).abs() < by, "{a:?} and {b:?}");
    }

    const PARIS: Spot = Spot { lat: 48.8584, lon: 2.2945, zoom: 15.0 };

    #[test]
    fn places_are_where_other_maps_have_them() {
        let (x, y) = project(PARIS.lat, PARIS.lon);
        assert_eq!(((x * 16384.0) as u32, (y * 16384.0) as u32), (8296, 5636));
        for (lat, lon) in [(0.0, 0.0), (48.8584, 2.2945), (-33.86, 151.21), (85.0, -179.9), (-85.0, 180.0)] {
            close(unproject(project(lat, lon)), (lat, lon), 1e-6);
        }
        // On the equator, a map at zoom 0 shows it 156 km to a pixel.
        assert!((View::new(Spot { lat: 0.0, lon: 0.0, zoom: 0.0 }, 200, 200).long(156_543.0, 0.0) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn what_is_under_a_finger_stays_there() {
        let v = View::new(PARIS, 600, 400);
        close(v.find(PARIS.lat, PARIS.lon), (300.0, 200.0), 0.01);
        let at = v.place(100.0, 50.0);
        close(v.find(at.0, at.1), (100.0, 50.0), 0.05);
        let near = v.zoomed(1.5, 100.0, 50.0);
        close(near.find(at.0, at.1), (100.0, 50.0), 0.1);
        let pulled = v.moved(30.0, -20.0);
        close(pulled.find(at.0, at.1), (130.0, 30.0), 0.05);
        assert_eq!(v.spot(), PARIS);
    }

    #[test]
    fn a_map_never_leaves_the_world() {
        for spot in [Spot { lat: 90.0, lon: 200.0, zoom: -3.0 }, Spot { lat: f64::NAN, lon: f64::INFINITY, zoom: 99.0 }, Spot { lat: -1e300, lon: 1e300, zoom: 0.3 }] {
            for (w, h) in [(1, 1), (600, 400), (300, 2000)] {
                for v in [View::new(spot, w, h), View::new(spot, w, h).moved(1e9, -1e9), View::new(spot, w, h).zoomed(-50.0, 0.0, 0.0), View::new(spot, w, h).zoomed(50.0, 5.0, 5.0)] {
                    assert!((0.0..1.0).contains(&v.x) && (0.0..=1.0).contains(&v.y) && (0.0..=MOST_ZOOM).contains(&v.zoom), "{v:?}");
                    assert!(v.world() >= h as f64 - 1e-6 && (v.y * v.world() + 1e-3 >= h as f64 / 2.0), "{v:?}");
                    let tiles = v.tiles();
                    assert!(!tiles.is_empty() && tiles.len() <= MOST_TILES && tiles.iter().all(|t| t.0.exists()), "{v:?}: {tiles:?}");
                    let s = v.spot();
                    assert_eq!(s, s.tidy());
                }
            }
        }
    }

    #[test]
    fn all_of_it_fits() {
        // Tokyo and San Francisco are closer to each other over the ocean.
        for (places, middle) in [(std::vec![(48.85, 2.35), (52.52, 13.4), (41.9, 12.5)], 7.9), (std::vec![(35.68, 139.69), (37.77, -122.42)], -171.4)] {
            let spot = View::around(&places, 600, 400, 15.0).unwrap();
            let v = View::new(spot, 600, 400);
            assert!((spot.lon - middle).abs() < 0.1, "{spot:?}");
            for p in &places {
                let (x, y) = v.find(p.0, p.1);
                assert!((30.0..=570.0).contains(&x) && (30.0..=370.0).contains(&y), "{p:?} at {x}, {y}");
            }
        }
        assert_eq!(View::around(&[(48.0, 2.0)], 600, 400, 15.0).unwrap().zoom, 15.0);
        assert_eq!(View::around(&[], 600, 400, 15.0), None);
    }

    #[test]
    fn a_route_goes_on_where_the_world_starts_again() {
        let v = View::new(Spot { lat: 0.0, lon: 0.0, zoom: 2.0 }, 600, 400);
        let line = v.follow([(0.0, 170.0), (0.0, 179.0), (0.0, -179.0), (0.0, -170.0)].into_iter());
        assert!(line.windows(2).all(|p| p[1].0 > p[0].0 && p[1].0 - p[0].0 < 40.0), "{line:?}");
    }

    #[test]
    fn the_middle_comes_first() {
        let tiles = View::new(PARIS, 1200, 700).tiles();
        assert_eq!(tiles[0].0, TileId { z: 14, x: 8296, y: 5636 });
        // Zoomed out, the same world is there more than once.
        let far = View::new(Spot { lat: 0.0, lon: 0.0, zoom: 1.0 }, 1200, 400).tiles();
        assert_eq!(far.iter().map(|t| t.1).collect::<std::collections::BTreeSet<_>>().len(), 3);
    }
}
