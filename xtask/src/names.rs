use crate::{check::nice, vm::root};
use std::{fs, path::Path};

const TYPESCRIPT_AS_THE_WEBSITE_USES: &str = "--package=typescript@7.1.2";
const NEVER_DEFINED: &str = "frde_os_probe";

fn scripts_on_their_own_lines(html: &str) -> String {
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

fn names_that_do_not_exist(folder_for_us: &Path, name: &str, text: &str) -> Vec<String> {
    let page = name.ends_with(".html");
    let (code, lib) = if page { (scripts_on_their_own_lines(text), "esnext,dom,dom.iterable") } else { (text.into(), "esnext,webworker") };
    let scripts_we_can_read = text.lines().filter(|l| l.starts_with("<script") && l.ends_with('>') && !l.contains("</script")).count();
    if page && text.matches("<script").count() != scripts_we_can_read {
        return vec![format!("{name}: put each <script> on a line of its own, so that its names can be checked")];
    }
    fs::create_dir_all(folder_for_us).unwrap();
    let file = folder_for_us.join(format!("{name}.js"));
    fs::write(&file, format!("{code}\n{NEVER_DEFINED};\n")).unwrap();
    let out = nice("bunx")
        .current_dir(folder_for_us)
        .args([TYPESCRIPT_AS_THE_WEBSITE_USES, "tsc", "--noEmit", "--allowJs", "--checkJs", "--strict", "false", "--skipLibCheck", "--pretty", "false", "--target", "esnext", "--lib", lib])
        .arg(file.file_name().unwrap())
        .output();
    let said = match out {
        Ok(out) => String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned(),
        Err(e) => return vec![format!("bunx: {e}")],
    };
    let was_checked = said.lines().any(|l| l.contains(NEVER_DEFINED));
    if !was_checked {
        return vec![format!("{name} couldn't be checked:\n{said}")];
    }
    let is_about_a_name_and_not_a_type = |l: &&str| ["Cannot find name", "No value exists in scope"].iter().any(|what| l.contains(what)) && !l.contains(NEVER_DEFINED);
    said.lines().filter(is_about_a_name_and_not_a_type).map(String::from).collect()
}

pub fn missing_in_what_browsers_run() -> Vec<String> {
    let page = root().join("crates/web/page");
    let mut names: Vec<_> = fs::read_dir(&page).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.retain(|n| n.ends_with(".html") || n == "worker.js");
    let ours = ["pairing.html", "approvals.html"].map(|n| (root().join("xtask/src").join(n), n.to_string()));
    let all = names.into_iter().map(|n| (page.join(&n), n)).chain(ours);
    let read = |file: &Path| fs::read_to_string(file).unwrap();
    let as_a_browser_has_it = |file: &Path| match file.file_name().unwrap().to_str().unwrap() {
        "worker.js" => read(file) + &read(&page.join("look.js")),
        _ => read(file).replace("/* OPENS */", &read(&page.join("opens.js"))),
    };
    all.flat_map(|(file, n)| names_that_do_not_exist(&root().join("target/names"), &n, &as_a_browser_has_it(&file))).collect()
}

#[cfg(test)]
#[test]
fn a_name_that_does_not_exist_is_found() {
    let dir = std::env::temp_dir().join(format!("fos-names-{}", std::process::id()));
    let found = |name: &str, text: &str| names_that_do_not_exist(&dir, name, text);
    let page = |code: &str| format!("<p>gone</p>\n<script type=\"module\">\n{code}\n</script>\n");
    let good = "let here = 1;\naddEventListener(\"blur\", () => here = document.title.length);";
    assert_eq!(found("a.html", &page(good)), [""; 0]);
    for code in ["addEventListener(\"blur\", () => gone = false);", "const all = { gone };", "function f() { return typeof gone; }"] {
        let all = found("a.html", &page(code));
        assert!(all.len() == 1 && all[0].starts_with("a.html.js(3,") && all[0].contains("gone"), "{code}: {all:?}");
    }
    assert!(found("b.js", "document.title;")[0].contains("document"), "a worker has no page");
    assert_eq!(found("b.js", "postMessage(1);"), [""; 0]);
    for text in ["const = 1; gone;", "// @ts-nocheck\ngone;"] {
        assert!(found("b.js", text)[0].contains("couldn't be checked"), "{text}");
    }
    assert!(found("a.html", "<p></p><script>gone;</script>")[0].contains("line of its own"));
    fs::remove_dir_all(&dir).unwrap();
}
