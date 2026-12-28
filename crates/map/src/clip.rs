//! Leaving out what is far outside. Close up, a route across a country would be
//! millions of pixels long.
use alloc::{vec, vec::Vec};

type Point = (f64, f64);

/// The parts of this line that come within this distance of a map of this size.
pub fn clip_line(points: &[Point], (w, h): (f64, f64), beyond: f64) -> Vec<Vec<Point>> {
    let (low, high) = (-beyond, (w + beyond, h + beyond));
    let mut out: Vec<Vec<Point>> = vec![];
    let mut going = false;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        // Liang and Barsky's: from where to where on it is it inside of each side.
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for (step, room) in [(-dx, a.0 - low), (dx, high.0 - a.0), (-dy, a.1 - low), (dy, high.1 - a.1)] {
            if step == 0.0 {
                if room < 0.0 {
                    to = -1.0;
                }
            } else if step < 0.0 {
                from = from.max(room / step);
            } else {
                to = to.min(room / step);
            }
        }
        if from > to {
            going = false;
            continue;
        }
        let at = |t: f64| (a.0 + dx * t, a.1 + dy * t);
        if !going || from > 0.0 {
            out.push(vec![at(from)]);
        }
        if let Some(line) = out.last_mut() {
            line.push(at(to));
        }
        going = to == 1.0;
    }
    out
}

/// The part of this outline that does.
pub fn clip_area(points: &[Point], (w, h): (f64, f64), beyond: f64) -> Vec<Point> {
    let mut out = points.to_vec();
    // Sutherland and Hodgman's: one side after the other. How far inside of it is a point?
    let sides: [&dyn Fn(Point) -> f64; 4] = [&|p| p.0 + beyond, &|p| w + beyond - p.0, &|p| p.1 + beyond, &|p| h + beyond - p.1];
    for inside in sides {
        let all = core::mem::take(&mut out);
        for (i, b) in all.iter().enumerate() {
            let a = all[if i == 0 { all.len() - 1 } else { i - 1 }];
            let (from, to) = (inside(a), inside(*b));
            if (from < 0.0) != (to < 0.0) {
                let t = from / (from - to);
                out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            }
            if to >= 0.0 {
                out.push(*b);
            }
        }
    }
    out
}

/// Without the points that are so close to the one before that nobody can see them.
pub fn thin(points: &[Point], least: f64) -> Vec<Point> {
    let mut out: Vec<Point> = vec![];
    for (i, p) in points.iter().enumerate() {
        let far = out.last().is_none_or(|l| (l.0 - p.0).abs().max((l.1 - p.1).abs()) >= least);
        if far || i + 1 == points.len() {
            out.push(*p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_near_is_left() {
        let line = [(-1000.0, 50.0), (50.0, 50.0), (50.0, 1e9), (60.0, 1e9), (60.0, 50.0)];
        let parts = clip_line(&line, (100.0, 100.0), 10.0);
        assert_eq!(parts, [vec![(-10.0, 50.0), (50.0, 50.0), (50.0, 110.0)], vec![(60.0, 110.0), (60.0, 50.0)]]);
        assert!(clip_line(&[(200.0, 0.0), (300.0, 50.0)], (100.0, 100.0), 10.0).is_empty());
        // One that is larger than the map covers all of it.
        let all = clip_area(&[(-1e7, -1e7), (1e7, -1e7), (1e7, 1e7), (-1e7, 1e7)], (100.0, 100.0), 10.0);
        assert!(all.len() == 4 && all.iter().all(|p| (p.0 + 10.0) * (p.0 - 110.0) == 0.0 && (p.1 + 10.0) * (p.1 - 110.0) == 0.0), "{all:?}");
        assert!(clip_area(&[(200.0, 0.0), (300.0, 0.0), (300.0, 50.0)], (100.0, 100.0), 10.0).is_empty());
        assert_eq!(thin(&[(0.0, 0.0), (0.1, 0.0), (2.0, 0.0), (2.1, 0.0)], 1.0), [(0.0, 0.0), (2.0, 0.0), (2.1, 0.0)]);
    }
}
