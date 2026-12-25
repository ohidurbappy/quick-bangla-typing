//! `cargo run -p xtask`: build the engine for the web app and stamp the service
//! worker with the content of everything it precaches. Run it after any change
//! to the app, the engine or the model, and commit the result: GitHub Pages
//! serves the repository as it is.

mod sha256;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const TARGET: &str = "wasm32-unknown-unknown";

/// Precached besides everything in `web/`.
const FILES: &[&str] = &[
    "assets/icons/app-192.png",
    "assets/icons/app-512.png",
    "assets/icons/app-apple-180.png",
    "assets/icons/app-maskable-192.png",
    "assets/icons/app-maskable-512.png",
    "assets/icons/app-monochrome-512.png",
    "assets/icons/icon-32.png",
    "assets/icons/icon-small.svg",
    "index.html",
    "manifest.json",
    "model/bangla.model",
];

fn main() -> Result<()> {
    let package = PathBuf::from(env::var("CARGO_MANIFEST_DIR").map_err(|_| "run this through cargo")?);
    let root = package.ancestors().nth(2).ok_or("no workspace")?;
    build_wasm(root)?;

    let mut files: Vec<String> = FILES.iter().map(|f| f.to_string()).collect();
    list(root, "web", &mut files)?;
    files.sort();

    let mut entries = String::new();
    for path in &files {
        let hash = sha256::hex(&read_as_served(&root.join(path))?);
        entries += &format!("  '{path}': '{hash}',\n");
    }
    let version = &sha256::hex(entries.as_bytes())[..12];

    let worker = root.join("sw.js");
    let source = String::from_utf8(read_as_served(&worker)?)?;
    let block = format!("const VERSION = '{version}';\nconst FILES = {{\n{entries}}};\n");
    write_if_changed(&worker, replace_generated(&source, &block)?.as_bytes())?;
    println!("version {version}, {} files", files.len());
    Ok(())
}

fn build_wasm(root: &Path) -> Result<()> {
    let target_dir = env::var_os("CARGO_TARGET_DIR").map_or(root.join("target"), PathBuf::from);
    let status = Command::new(env::var_os("CARGO").unwrap_or("cargo".into()))
        .args(["build", "--release", "-p", "bangla-wasm", "--target", TARGET, "--target-dir"])
        .arg(&target_dir)
        .current_dir(root)
        .status()?;
    if !status.success() {
        return Err("building bangla-wasm failed".into());
    }
    let built = target_dir.join(TARGET).join("release/bangla_wasm.wasm");
    write_if_changed(&root.join("web/bangla.wasm"), &fs::read(built)?)
}

/// All files below `dir`, as `/`-separated paths from the root. Dot files stay out.
fn list(root: &Path, dir: &str, out: &mut Vec<String>) -> Result<()> {
    for entry in fs::read_dir(root.join(dir))? {
        let entry = entry?;
        let name = entry.file_name().into_string().map_err(|n| format!("odd file name {n:?}"))?;
        let path = format!("{dir}/{name}");
        if name.starts_with('.') {
            continue;
        } else if entry.file_type()?.is_dir() {
            list(root, &path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

/// The bytes a visitor will get. Git may have checked text out with CRLF line
/// ends but it publishes LF, so such files are put right first.
fn read_as_served(path: &Path) -> Result<Vec<u8>> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let is_text = path.extension().is_some_and(|e| ["html", "js", "css", "json", "svg"].iter().any(|t| e == *t));
    if !is_text || !bytes.contains(&b'\r') {
        return Ok(bytes);
    }
    let text = String::from_utf8(bytes)?.replace("\r\n", "\n");
    fs::write(path, &text)?;
    Ok(text.into_bytes())
}

fn replace_generated(source: &str, block: &str) -> Result<String> {
    const START: &str = "// <generated>\n";
    const END: &str = "// </generated>\n";
    let start = source.find(START).ok_or("sw.js: no <generated> marker")? + START.len();
    let end = source.find(END).ok_or("sw.js: no </generated> marker")?;
    Ok(format!("{}{block}{}", &source[..start], &source[end..]))
}

fn write_if_changed(path: &Path, content: &[u8]) -> Result<()> {
    if fs::read(path).ok().as_deref() != Some(content) {
        fs::write(path, content)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
