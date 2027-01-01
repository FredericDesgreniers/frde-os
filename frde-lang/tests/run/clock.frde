// When something was, whose a file is, and where a link leads.
use std::os::unix::fs::MetadataExt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
fn main() {
    let now = SystemTime::now();
    let since = now.duration_since(UNIX_EPOCH).unwrap();
    println!("{}", since > Duration::from_secs(1_790_000_000) && since < Duration::from_secs(10_000_000_000));
    println!("{:?} {:?}", (now + Duration::new(5, 7)).duration_since(now), now.duration_since(now + Duration::new(5, 7)).map_err(|e| (e.duration(), e.to_string())));
    let before = UNIX_EPOCH - Duration::from_millis(1500);
    println!("{:?} {}", UNIX_EPOCH.duration_since(before), before < UNIX_EPOCH && before + Duration::from_millis(1500) == UNIX_EPOCH);
    println!("{:?} {:?}", UNIX_EPOCH.checked_add(Duration::MAX), UNIX_EPOCH.checked_sub(Duration::MAX));
    println!("{}", now.elapsed().is_ok_and(|d| d < Duration::from_secs(60)));

    let p = format!("/tmp/frde-clock-{}", std::process::id());
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(format!("{p}/a"), "a").unwrap();
    let (a, folder) = (std::fs::metadata(format!("{p}/a")).unwrap(), std::fs::metadata(&p).unwrap());
    println!("{} {} {} {:o}", a.uid() == folder.uid(), a.dev() == folder.dev(), a.ino() != folder.ino() && a.ino() != 0, a.mode() & 0o170000);
    println!("{}", a.modified().unwrap() > now - Duration::from_secs(60) && a.modified().unwrap() < now + Duration::from_secs(60));
    println!("{} {}", std::fs::metadata("/").unwrap().uid(), std::fs::metadata("/").unwrap().modified().is_ok());
    let link = |to: &str, name: &str| {
        let at = format!("{p}/{name}");
        std::process::Command::new("ln").args(["-s", to, &at]).status().unwrap();
        std::fs::read_link(&at)
    };
    let here = std::env::current_dir().unwrap();
    println!("{:?}", link(&here.to_string_lossy(), "here").unwrap() == here);
    let long = format!("{p}/{}/{}/{}", "b".repeat(200), "c".repeat(200), "d".repeat(200));
    println!("{:?}", link(&long, "far").ok().map(|l| l.to_string_lossy() == long));
    println!("{:?} {:?}", std::fs::read_link(format!("{p}/a")).unwrap_err().kind(), std::fs::read_link(format!("{p}/b")).unwrap_err().kind());
    std::process::Command::new("rm").args(["-r", &p]).status().unwrap();
}
