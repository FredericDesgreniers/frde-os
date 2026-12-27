//! Checks that every layer is where it belongs, and then that everything works.
use crate::{
    e2e, rules, site,
    vm::{root, TARGET},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    process::Command,
    thread,
};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    #[serde(default)]
    pure: bool,
    uses: BTreeSet<String>,
    /// Tests that attack it: a file and a test, or "e2e" and a case.
    #[serde(default)]
    attacks: Vec<String>,
}
type Layers = BTreeMap<String, Layer>;

/// One of our crates, as it really is.
pub struct Crate {
    pub name: String,
    /// Its folder, from the root of the repo.
    pub folder: String,
    uses: BTreeSet<String>,
    /// The file that starts with its contract, and what is in it.
    pub file: String,
    text: String,
}

/// The part of a contract that is a rule: everything from what the layer owns.
pub fn rules(contract: &str) -> &str {
    contract.find("Owns:").map_or("", |at| &contract[at..])
}

/// What a file says about itself at the top.
pub fn contract(text: &str) -> String {
    text.lines().map_while(|l| l.strip_prefix("//!")).map(|l| l.strip_prefix(' ').unwrap_or(l)).collect::<Vec<_>>().join("\n")
}

impl Crate {
    pub fn contract(&self) -> String {
        contract(&self.text)
    }
}

fn cargo() -> Command {
    let mut c = Command::new(std::env::var("CARGO").unwrap_or("cargo".into()));
    c.current_dir(root());
    c
}

pub fn crates() -> Vec<Crate> {
    let out = cargo().args(["metadata", "--no-deps", "--format-version=1"]).output().expect("run cargo");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let all: Value = serde_json::from_slice(&out.stdout).unwrap();
    read(&all, root().to_str().unwrap(), |file| fs::read_to_string(root().join(file)).unwrap())
}

fn read(all: &Value, root: &str, text: impl Fn(&str) -> String) -> Vec<Crate> {
    let local = |path: &Value| path.as_str().unwrap().strip_prefix(root).unwrap()[1..].to_string();
    let list = |v: &Value| v.as_array().unwrap().clone();
    list(&all["packages"])
        .iter()
        .map(|p| {
            let mut uses = BTreeSet::new();
            for d in list(&p["dependencies"]) {
                let name = d["name"].as_str().unwrap();
                uses.insert(name.to_string());
                if d["path"].is_string() {
                    uses.extend(list(&d["features"]).iter().map(|f| format!("{name}/{}", f.as_str().unwrap())));
                }
            }
            // A feature can also be turned on from a list of features, or by default.
            for (feature, on) in p["features"].as_object().unwrap() {
                for f in list(on).iter().map(|f| f.as_str().unwrap()) {
                    if feature == "default" {
                        uses.insert(format!("{}/{f}", p["name"].as_str().unwrap()));
                    } else if f.contains('/') {
                        uses.insert(f.replace('?', ""));
                    }
                }
            }
            let main = |t: &&Value| ["lib", "bin"].iter().any(|k| t["kind"][0] == *k);
            let file = local(&list(&p["targets"]).iter().find(main).expect("a library or a program")["src_path"]);
            Crate {
                name: p["name"].as_str().unwrap().into(),
                folder: local(&p["manifest_path"]).replace("Cargo.toml", ""),
                uses,
                text: text(&file),
                file,
            }
        })
        .collect()
}

/// The tests that a test program runs, without those it skips.
fn not_ignored(program: &str) -> BTreeSet<String> {
    let list = |more: &[&str]| -> BTreeSet<String> {
        let out = Command::new(program).args(["--list", "--format=terse"]).args(more).output().expect("ask a test program");
        assert!(out.status.success(), "{program} can't list its tests");
        String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.strip_suffix(": test")).map(String::from).collect()
    };
    &list(&[]) - &list(&["--ignored"])
}

/// Every test that really runs, as the file of its program and its name, and
/// every e2e case. The programs say so themselves, so nothing can hide it.
fn running() -> BTreeSet<String> {
    let out = cargo().args(["test", "--no-run", "--quiet", "--message-format=json", "--workspace", "--exclude", "fos-kernel"]).output().expect("run cargo");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let mut all: BTreeSet<String> = e2e::CASES.iter().map(|c| format!("e2e {}", c.0)).collect();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let v: Value = serde_json::from_str(line).unwrap_or_default();
        if v["profile"]["test"] != true {
            continue; // an example, which has no tests to list
        }
        let (Some(program), Some(file)) = (v["executable"].as_str(), v["target"]["src_path"].as_str()) else { continue };
        let file = file.strip_prefix(root().to_str().unwrap()).unwrap_or(file).trim_start_matches('/');
        all.extend(not_ignored(program).iter().map(|test| format!("{file} {test}")));
    }
    all
}

/// Attacks that the layers count on, but that don't happen.
fn missing(layers: &Layers, running: &BTreeSet<String>) -> Vec<String> {
    let all = layers.iter().flat_map(|(name, l)| l.attacks.iter().map(move |a| (name, a)));
    all.filter(|(_, a)| !running.contains(*a))
        .map(|(name, a)| format!("layers.toml says that \"{a}\" attacks {name}, but no such test runs. If it moved, change it there. Don't remove it."))
        .collect()
}

/// Everything that isn't as the layers say, each with what to do about it.
fn problems(layers: &Layers, crates: &[Crate]) -> Vec<String> {
    let mut out = vec![];
    for name in layers.keys().filter(|n| !crates.iter().any(|c| c.name == **n)) {
        out.push(format!("layers.toml has {name}, which doesn't exist. Remove it there."));
    }
    for c in crates {
        let (name, file) = (&c.name, &c.file);
        let contract = c.contract();
        for part in ["Owns: ", "Never: ", "Instead: ", "Distrusts: "] {
            if !contract.lines().any(|l| l.starts_with(part) && l.len() > part.len()) {
                out.push(format!("{file} doesn't say what the layer is for. Add a line \"//! {part}...\" at the top, as in the other crates."));
            }
        }
        let Some(layer) = layers.get(name) else {
            out.push(format!("{name} isn't in layers.toml. A new layer is a decision for the owner: ask, then add it."));
            continue;
        };
        for used in c.uses.difference(&layer.uses) {
            out.push(format!(
                "{name} uses {used}, which layers.toml doesn't allow. The code probably belongs in another layer:\n{}\n\
                 If it really belongs here, ask the owner to allow it.",
                rules(&contract)
            ));
        }
        for unused in layer.uses.difference(&c.uses) {
            out.push(format!("layers.toml lets {name} use {unused}, but it doesn't. Remove that there."));
        }
        if layer.attacks.is_empty() && !contract.contains("Distrusts: nothing") {
            out.push(format!("Nothing attacks {name}. Write a test that feeds it the worst of what it distrusts, and name it under `attacks` in layers.toml."));
        }
        let has = |line: &str| c.text.lines().any(|l| l.trim() == line);
        if layer.pure {
            for line in ["#![no_std]", "#![forbid(unsafe_code)]"] {
                if !has(line) {
                    out.push(format!("{file} needs {line}, because the simulator has to run the same code as the machine."));
                }
            }
            if has("extern crate std;") {
                out.push(format!("{file} brings std back. The machine has no operating system: pass in what you need instead."));
            }
        }
    }
    out
}

fn layers() -> Layers {
    toml::from_str(&fs::read_to_string(root().join("layers.toml")).unwrap()).unwrap_or_else(|e| panic!("layers.toml: {e}"))
}

pub fn run() {
    stop_if("layers", &problems(&layers(), &crates()));
    // Side by side, because each spends much of its time waiting.
    let strict = ["--", "-D", "warnings"];
    let clippy = ["clippy", "--quiet", "--workspace", "--exclude", "fos-kernel", "--all-targets"];
    let kernel = ["clippy", "--quiet", "-p", "fos-kernel", "--target", TARGET];
    let web = ["clippy", "--quiet", "-p", "fos-web", "--target", site::TARGET];
    let steps = [
        ("clippy", [&clippy[..], &strict].concat()),
        ("clippy, kernel", [&kernel[..], &strict].concat()),
        ("clippy, web page", [&web[..], &strict].concat()),
        ("tests", vec!["test", "--quiet", "--workspace", "--exclude", "fos-kernel"]),
        ("dependencies", vec!["deny", "--log-level=error", "check", "advisories", "sources"]),
    ];
    let ok = thread::scope(|s| {
        let running = steps.each_ref().map(|(name, args)| s.spawn(move || step(name, args)));
        running.map(|r| r.join().unwrap())
    });
    if ok.contains(&false) {
        std::process::exit(1);
    }
    // The tests are built by now, so this is quick.
    stop_if("attacks", &missing(&layers(), &running()));
    rules_only();
}

/// Only the last part, for whoever works on a rule or its test.
pub fn rules_only() {
    stop_if("rules", &rules::problems(&root()));
}

fn stop_if(what: &str, wrong: &[String]) {
    if !wrong.is_empty() {
        eprintln!("{}\n\n{} problems with the {what}", wrong.join("\n\n"), wrong.len());
        std::process::exit(1);
    }
    println!("ok     {what}");
}

fn step(name: &str, args: &[&str]) -> bool {
    let out = cargo().args(args).output().expect("run cargo");
    if out.status.success() {
        println!("ok     {name}");
    } else {
        let text = [out.stdout, out.stderr].concat();
        println!("FAILED {name}: cargo {}\n{}", args.join(" "), String::from_utf8_lossy(&text));
    }
    out.status.success()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layers_are_in_order() {
        let wrong = problems(&layers(), &crates());
        assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
    }

    /// However a feature is turned on, it shows.
    #[test]
    fn features_are_found() {
        let uses = |dependency: Value, features: Value| {
            let target = serde_json::json!({"kind": ["lib"], "src_path": "/r/a/lib.rs"});
            let p = serde_json::json!({"name": "a", "manifest_path": "/r/a/Cargo.toml", "targets": [target],
                "dependencies": [dependency], "features": features});
            let all = read(&serde_json::json!({"packages": [p]}), "/r", |_| String::new());
            all[0].uses.iter().cloned().collect::<Vec<_>>().join(" ")
        };
        let b = |features: Value| serde_json::json!({"name": "b", "path": "/r/b", "features": features});
        let none = serde_json::json!([]);
        assert_eq!(uses(b(none.clone()), serde_json::json!({"x": []})), "b");
        assert_eq!(uses(b(serde_json::json!(["x"])), serde_json::json!({})), "b b/x");
        assert_eq!(uses(b(none.clone()), serde_json::json!({"y": ["b?/x"]})), "b b/x");
        assert_eq!(uses(b(none), serde_json::json!({"default": ["y"], "y": []})), "a/y b");
    }

    #[test]
    #[ignore = "it is here to be skipped, for the test below"]
    fn skipped() {}

    #[test]
    fn a_skipped_attack_does_not_count() {
        let all = not_ignored(std::env::current_exe().unwrap().to_str().unwrap());
        assert!(all.contains("check::tests::a_skipped_attack_does_not_count"), "{all:?}");
        assert!(!all.contains("check::tests::skipped"), "{all:?}");
    }

    #[test]
    fn every_mistake_is_found() {
        let good = "//! A layer.\n//!\n//! Owns: a\n//! Never: b\n//! Instead: c\n//! Distrusts: d\n#![no_std]\n#![forbid(unsafe_code)]\n";
        let layers: Layers = toml::from_str("[a]\npure = true\nuses = [\"b\"]\nattacks = [\"t.rs x\"]").unwrap();
        let look = |layers: &Layers, name: &str, uses: &[&str], text: &str| {
            let uses = uses.iter().map(|u| u.to_string()).collect();
            let c = Crate { name: name.into(), folder: "a/".into(), uses, file: "a.rs".into(), text: text.into() };
            problems(layers, &[c])
        };
        let found = |name: &str, uses: &[&str], text: &str| look(&layers, name, uses, text);
        assert_eq!(found("a", &["b"], good), [""; 0]);
        for (uses, text, what) in [
            (&["b", "c"][..], good.to_string(), "a uses c"),
            (&["b", "b/x"], good.to_string(), "a uses b/x"),
            (&[], good.to_string(), "lets a use b"),
            (&["b"], good.replace("Never: b", "Never: "), "Never: "),
            (&["b"], good.replace("Instead", "Or"), "Instead: "),
            (&["b"], good.replace("Distrusts", "Likes"), "Distrusts: "),
            (&["b"], good.replace("#![no_std]", "#![cfg_attr(x, no_std)]"), "needs #![no_std]"),
            (&["b"], good.replace("forbid", "deny"), "needs #![forbid"),
            (&["b"], format!("{good}extern crate std;"), "brings std back"),
        ] {
            let all = found("a", uses, &text);
            assert!(all.len() == 1 && all[0].contains(what), "{what}: {all:?}");
        }
        assert_eq!(found("z", &[], good).len(), 2, "one is new and one is gone");
        assert!(missing(&layers, &["t.rs x".to_string()].into()).is_empty());
        assert!(missing(&layers, &["t.rs xy".to_string()].into())[0].contains("no such test runs"));
        let safe: Layers = toml::from_str("[a]\npure = true\nuses = [\"b\"]").unwrap();
        assert!(look(&safe, "a", &["b"], good)[0].contains("Nothing attacks a"));
        assert_eq!(look(&safe, "a", &["b"], &good.replace("Distrusts: d", "Distrusts: nothing")), [""; 0]);
    }
}
