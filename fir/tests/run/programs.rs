// Other programs: what they get, what they say, and how they end.
use std::{io::{Read, Write}, process::{Command, Stdio}};
fn main() {
    let o = Command::new("sh").args(["-c", "echo $A-$B; echo bad >&2; pwd; exit 3"]).env("A", "a").env("B", "b c").current_dir("/usr").output().unwrap();
    println!("{:?} {:?} {:?} {}", String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap(), o.status.code(), o.status.success());
    let mut c = Command::new("cat").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    c.stdin.as_mut().unwrap().write_all(b"through").unwrap();
    let mut b = [0; 7];
    c.stdout.as_mut().unwrap().read_exact(&mut b).unwrap();
    println!("{:?} {:?}", std::str::from_utf8(&b), c.try_wait().unwrap());
    println!("{:?}", c.wait().unwrap().code());
    let mut c = Command::new("sleep").arg("100").spawn().unwrap();
    c.kill().unwrap();
    println!("{:?} {}", c.wait().unwrap().code(), c.wait().unwrap());
    println!("{:?}", Command::new("no-such-program").output().unwrap_err().kind());
    println!("{:?}", Command::new("/etc/passwd").status().unwrap_err().kind());
    println!("{:?}", Command::new("true").current_dir("/nowhere").status().unwrap_err().kind());
    // More than either pipe holds, on both at once.
    let o = Command::new("sh").args(["-c", "yes a | head -c 300000; yes b | head -c 300000 >&2"]).output().unwrap();
    println!("{} {}", o.stdout.len(), o.stderr.len());
    println!("{}", Command::new("sh").args(["-c", "exec 1>&2; true"]).stderr(Stdio::null()).status().unwrap().success());
}
