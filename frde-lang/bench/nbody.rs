//! Five planets pull at each other: floating point and small arrays.
#[derive(Clone, Copy)]
struct Body { at: [f64; 3], speed: [f64; 3], mass: f64 }
const SUN: f64 = 39.47841760435743;
const DAYS: f64 = 365.24;
fn body(at: [f64; 3], s: [f64; 3], mass: f64) -> Body { Body { at, speed: [s[0] * DAYS, s[1] * DAYS, s[2] * DAYS], mass: mass * SUN } }
fn step(all: &mut [Body; 5], dt: f64) {
    for i in 0..5 {
        for j in i + 1..5 {
            let (a, b) = (all[i], all[j]);
            let d = [a.at[0] - b.at[0], a.at[1] - b.at[1], a.at[2] - b.at[2]];
            let far = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
            let pull = dt / (far * far.sqrt());
            for k in 0..3 {
                all[i].speed[k] -= d[k] * b.mass * pull;
                all[j].speed[k] += d[k] * a.mass * pull;
            }
        }
    }
    for b in all.iter_mut() { for k in 0..3 { b.at[k] += dt * b.speed[k]; } }
}
fn energy(all: &[Body; 5]) -> f64 {
    let mut e = 0.0;
    for i in 0..5 {
        let a = all[i];
        e += 0.5 * a.mass * (a.speed[0] * a.speed[0] + a.speed[1] * a.speed[1] + a.speed[2] * a.speed[2]);
        for b in &all[i + 1..] {
            let d = [a.at[0] - b.at[0], a.at[1] - b.at[1], a.at[2] - b.at[2]];
            e -= a.mass * b.mass / (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        }
    }
    e
}
fn main() {
    let mut all = [
        body([0.0; 3], [0.0; 3], 1.0),
        body([4.84143144246472090, -1.16032004402742839, -0.103622044471123109], [0.00166007664274403694, 0.00769901118419740425, -0.0000690460016972063023], 0.000954791938424326609),
        body([8.34336671824457987, 4.12479856412430479, -0.403523417114320381], [-0.00276742510726411831, 0.00499852801234917238, 0.0000230417297573763929], 0.000285885980666130812),
        body([12.8943695621391310, -15.1111514016986312, -0.223307578892655734], [0.00296460137564761618, 0.00237847173959480950, -0.0000296589568540237556], 0.0000436624404335156298),
        body([15.3796971148509165, -25.9193146099879641, 0.179258772950371181], [0.00268067772490389322, 0.00162824170038242295, -0.0000951592254519715870], 0.0000515138902046611451),
    ];
    for k in 0..3 { let p: f64 = all.iter().map(|b| b.speed[k] * b.mass).sum(); all[0].speed[k] = -p / SUN; }
    println!("{:.9}", energy(&all));
    for _ in 0..25_000_000 { step(&mut all, 0.01); }
    println!("{:.9}", energy(&all));
}
