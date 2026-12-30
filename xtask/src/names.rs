//! Finds names that don't exist in the scripts of the web page. JavaScript only
//! says so once it gets there, and then a click does nothing.
use crate::{check::nice, vm::root};
use std::{fs, path::Path};

/// Exactly this version, as the website uses.
const TYPESCRIPT: &str = "--package=typescript@7.1.2";
/// Not there either. If it isn't found missing, then nothing was checked.
const PROBE: &str = "frde_os_probe";

/// The scripts in this page, on the same lines as they are there.
fn scripts(html: &str) -> String {
    let mut inside = false;
    let line = |l: &str| {
        if l.starts_with("</script") {
            inside = false;
        }
        let own = if inside { l } else { "" };
        if l.starts_with("<script") {
            inside = true;
        }
        format!("{own}\n")
    };
    html.lines().map(line).collect()
}

/// What is wrong with the names in this file, which is `text`. `folder` is ours to write in.
fn problems(folder: &Path, name: &str, text: &str) -> Vec<String> {
    let page = name.ends_with(".html");
    let (code, lib) = if page { (scripts(text), "esnext,dom,dom.iterable") } else { (text.into(), "esnext,webworker") };
    // One in another place would be left out without a word.
    if page && text.matches("<script").count() != text.lines().filter(|l| l.starts_with("<script") && l.ends_with('>') && !l.contains("</script")).count() {
        return vec![format!("{name}: put each <script> on a line of its own, so that its names can be checked")];
    }
    fs::create_dir_all(folder).unwrap();
    let file = folder.join(format!("{name}.js"));
    fs::write(&file, format!("{code}\n{PROBE};\n")).unwrap();
    let out = nice("bunx")
        .current_dir(folder)
        .args([TYPESCRIPT, "tsc", "--noEmit", "--allowJs", "--checkJs", "--strict", "false", "--skipLibCheck", "--pretty", "false", "--target", "esnext", "--lib", lib])
        .arg(file.file_name().unwrap())
        .output();
    let said = match out {
        Ok(out) => String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned(),
        Err(e) => return vec![format!("bunx: {e}")],
    };
    if !said.lines().any(|l| l.contains(PROBE)) {
        return vec![format!("{name} couldn't be checked:\n{said}")];
    }
    // It also has opinions about types, which plain JavaScript doesn't state.
    let missing = |l: &&str| ["Cannot find name", "No value exists in scope"].iter().any(|what| l.contains(what)) && !l.contains(PROBE);
    said.lines().filter(missing).map(String::from).collect()
}

/// The same for all that a browser runs.
pub fn check() -> Vec<String> {
    let page = root().join("crates/web/page");
    let mut names: Vec<_> = fs::read_dir(&page).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.retain(|n| n.ends_with(".html") || n.ends_with(".js"));
    let ours = ["pairing.html", "approvals.html"].map(|n| (root().join("xtask/src").join(n), n.to_string()));
    let all = names.into_iter().map(|n| (page.join(&n), n)).chain(ours);
    all.flat_map(|(file, n)| problems(&root().join("target/names"), &n, &fs::read_to_string(file).unwrap())).collect()
}

#[cfg(test)]
#[test]
fn a_name_that_is_gone_is_found() {
    let dir = std::env::temp_dir().join(format!("fos-names-{}", std::process::id()));
    let found = |name: &str, text: &str| problems(&dir, name, text);
    let page = |code: &str| format!("<p>gone</p>\n<script type=\"module\">\n{code}\n</script>\n");
    let good = "let here = 1;\naddEventListener(\"blur\", () => here = document.title.length);";
    assert_eq!(found("a.html", &page(good)), [""; 0]);
    for code in ["addEventListener(\"blur\", () => gone = false);", "const all = { gone };", "function f() { return typeof gone; }"] {
        let all = found("a.html", &page(code));
        assert!(all.len() == 1 && all[0].starts_with("a.html.js(3,") && all[0].contains("gone"), "{code}: {all:?}");
    }
    // A worker has no page.
    assert!(found("b.js", "document.title;")[0].contains("document"));
    assert_eq!(found("b.js", "postMessage(1);"), [""; 0]);
    // What can't be read, or asks to be left alone, doesn't pass.
    for text in ["const = 1; gone;", "// @ts-nocheck\ngone;"] {
        assert!(found("b.js", text)[0].contains("couldn't be checked"), "{text}");
    }
    assert!(found("a.html", "<p></p><script>gone;</script>")[0].contains("line of its own"));
    fs::remove_dir_all(&dir).unwrap();
}
