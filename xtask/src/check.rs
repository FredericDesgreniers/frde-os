//! Checks that every layer is where it belongs, and then that everything works.
use crate::vm::{root, TARGET};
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

/// Everything that isn't as the layers say, each with what to do about it.
fn problems(layers: &Layers, crates: &[Crate]) -> Vec<String> {
    let mut out = vec![];
    for name in layers.keys().filter(|n| !crates.iter().any(|c| c.name == **n)) {
        out.push(format!("layers.toml has {name}, which doesn't exist. Remove it there."));
    }
    for c in crates {
        let (name, file) = (&c.name, &c.file);
        let contract = c.contract();
        for part in ["Owns: ", "Never: ", "Instead: "] {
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
    let wrong = problems(&layers(), &crates());
    if !wrong.is_empty() {
        eprintln!("{}\n\n{} problems with the layers", wrong.join("\n\n"), wrong.len());
        std::process::exit(1);
    }
    println!("ok     layers");
    // Side by side, because each spends much of its time waiting.
    let strict = ["--", "-D", "warnings"];
    let clippy = ["clippy", "--quiet", "--workspace", "--exclude", "fos-kernel", "--all-targets"];
    let kernel = ["clippy", "--quiet", "-p", "fos-kernel", "--target", TARGET];
    let steps = [("clippy", [&clippy[..], &strict].concat()), ("clippy, kernel", [&kernel[..], &strict].concat()), ("tests", vec!["test", "--quiet", "--workspace", "--exclude", "fos-kernel"])];
    let ok = thread::scope(|s| {
        let running = steps.each_ref().map(|(name, args)| s.spawn(move || step(name, args)));
        running.map(|r| r.join().unwrap())
    });
    if ok.contains(&false) {
        std::process::exit(1);
    }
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
    fn every_mistake_is_found() {
        let good = "//! A layer.\n//!\n//! Owns: a\n//! Never: b\n//! Instead: c\n#![no_std]\n#![forbid(unsafe_code)]\n";
        let layers: Layers = toml::from_str("[a]\npure = true\nuses = [\"b\"]").unwrap();
        let found = |name: &str, uses: &[&str], text: &str| {
            let uses = uses.iter().map(|u| u.to_string()).collect();
            problems(&layers, &[Crate { name: name.into(), folder: "a/".into(), uses, file: "a.rs".into(), text: text.into() }])
        };
        assert_eq!(found("a", &["b"], good), [""; 0]);
        for (uses, text, what) in [
            (&["b", "c"][..], good.to_string(), "a uses c"),
            (&["b", "b/x"], good.to_string(), "a uses b/x"),
            (&[], good.to_string(), "lets a use b"),
            (&["b"], good.replace("Never: b", "Never: "), "Never: "),
            (&["b"], good.replace("Instead", "Or"), "Instead: "),
            (&["b"], good.replace("#![no_std]", "#![cfg_attr(x, no_std)]"), "needs #![no_std]"),
            (&["b"], good.replace("forbid", "deny"), "needs #![forbid"),
            (&["b"], format!("{good}extern crate std;"), "brings std back"),
        ] {
            let all = found("a", uses, &text);
            assert!(all.len() == 1 && all[0].contains(what), "{what}: {all:?}");
        }
        assert_eq!(found("z", &[], good).len(), 2, "one is new and one is gone");
    }
}
