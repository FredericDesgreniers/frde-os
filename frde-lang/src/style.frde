use crate::defs::Source;
use std::path::Path;

// WHY: a page looks as the libraries say that it's made of, unless it says otherwise itself, and in a style the last one wins.
pub fn of_all(sources: &[Source]) -> Result<Vec<u8>, String> {
    let mut all = String::new();
    for s in sources {
        let file = s.root.with_extension("css");
        if let Ok(css) = std::fs::read_to_string(&file) {
            all.push_str(&with_what_it_names(&css, &file)?);
        }
    }
    Ok(all.into_bytes())
}
// WHY: a page is only a few files, and whoever serves it knows of no others.
fn with_what_it_names(css: &str, file: &Path) -> Result<String, String> {
    let mut parts = css.split("url(\"./");
    let mut all = parts.next().unwrap_or("").to_string();
    for part in parts {
        let (name, rest) = part.split_once("\")").ok_or_else(|| format!("{} has an address without an end", file.display()))?;
        let at = file.with_file_name(name);
        let bytes = std::fs::read(&at).map_err(|e| format!("{} names {}, which can't be read: {e}", file.display(), at.display()))?;
        let kind = match name.rsplit('.').next() {
            Some("woff2") => "font/woff2",
            Some("otf") => "font/otf",
            Some("ttf") => "font/ttf",
            Some("svg") => "image/svg+xml",
            Some("png") => "image/png",
            _ => return Err(format!("{} names {name}, which is neither a font nor a picture that a page can show", file.display())),
        };
        all.push_str(&format!("url(\"data:{kind};base64,{}\"){rest}", base64(&bytes)));
    }
    Ok(all)
}
fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut all = String::new();
    for three in bytes.chunks(3) {
        let n = three.iter().fold(0, |n, b| n << 8 | *b as u32) << (8 * (3 - three.len()));
        for i in 0..4 {
            all.push(if i <= three.len() { LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    all
}
