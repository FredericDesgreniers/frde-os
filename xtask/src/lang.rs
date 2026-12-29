//! Builds what runs on a computer and in a web page with our own language, which is in `frde-lang/`.
use crate::{land::Res, vm::root};
use std::{path::{Path, PathBuf}, process::Command};

/// The kernel with the extensions in this list. With `tested`, one that looks after its own registers and says how that went.
pub fn kernel(edition: &Path, tested: bool) -> Res<PathBuf> {
    let to = root().join("target").join(if tested { "kernel-registers.efi" } else { "kernel.efi" });
    let features = if tested { "registers" } else { "" };
    build("k.sh", &to, Command::new("sh").env("FRDE_OS_EDITION", edition).env("FEATURES", features))?;
    Ok(to)
}

/// What runs in a web page.
pub fn page() -> Res<PathBuf> {
    let to = root().join("target/page.wasm");
    build("web.sh", &to, &mut Command::new("sh"))?;
    Ok(to)
}

fn build(script: &str, to: &Path, by: &mut Command) -> Res<()> {
    let home = root().join("frde-lang");
    // The compiler itself comes first. That takes a moment if it's there already.
    let cargo = std::env::var("CARGO").unwrap_or("cargo".into());
    for c in [Command::new(cargo).args(["build", "--quiet", "--release"]), by.arg(script).arg(to)] {
        let ok = c.current_dir(&home).status().map_err(|e| format!("{c:?}: {e}"))?.success();
        if !ok {
            return Err(format!("{} didn't build", to.display()));
        }
    }
    Ok(())
}
