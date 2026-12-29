// Names of files, their parts, and what is in a folder.
use std::{fs, path::{Path, PathBuf}};
fn main() {
    for p in ["a/b.c", "/a/b", "/", "", ".", "..", "a/", "a//b/", "./a", "a/./b", "/a", "a", ".hidden", "x.tar.gz", "a/..", "a.", "//x//y.z//", "a/b/.", "./."] {
        let p = Path::new(p);
        println!("{p:?} {} {:?} {:?} {:?} {:?} {:?} {:?} {}", p.display(), p.parent(), p.file_name(), p.file_stem(), p.extension(), p.with_extension("q"), p.join("n/m"), p.is_absolute());
        println!("{:?} {:?} {}", p.with_file_name("new"), p.join("/abs"), p.starts_with("a"));
    }
    println!("{} {} {}", Path::new("a//b/") == Path::new("a/b"), Path::new("a/b").ends_with("b"), Path::new("a/bc").starts_with("a/b"));
    let d: PathBuf = ["/tmp".to_string(), format!("frde-paths-{}", std::process::id())].iter().collect();
    fs::create_dir_all(d.join("one/two")).unwrap();
    for i in 0..700 { fs::write(d.join(format!("{i}.txt")), "x".repeat(i)).unwrap(); }
    let mut all: Vec<PathBuf> = fs::read_dir(&d).unwrap().map(|f| f.unwrap().path()).collect();
    all.sort();
    println!("{} {:?} {:?}", all.len(), all[3].file_name(), all.last().unwrap().file_name());
    println!("{} {}", fs::metadata(d.join("99.txt")).unwrap().len(), d.join("one").is_dir());
    fs::rename(d.join("1.txt"), d.join("one/moved")).unwrap();
    println!("{} {} {:?}", d.join("1.txt").exists(), d.join("one/moved").is_file(), fs::read_dir(d.join("none")).map(|_| ()).map_err(|e| e.kind()));
    for p in ["/a/./b//../c", "./a/", "..", "", "/"] {
        println!("{:?}", Path::new(p).components().map(|c| format!("{c:?}")).collect::<Vec<_>>());
    }
}
