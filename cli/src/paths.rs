use anyhow::{anyhow, Result};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const PLACES_DIR: &str = "places";
pub const CONTENT_DIR: &str = "content";

pub trait CanonicalizeOrIntended {
    fn canonicalize_or_intended(&self) -> PathBuf;
}

impl CanonicalizeOrIntended for Path {
    fn canonicalize_or_intended(&self) -> PathBuf {
        self.canonicalize().unwrap_or_else(|_| self.to_path_buf())
    }
}

pub fn find_project_root(start: &Path) -> PathBuf {
    let mut current = start.canonicalize_or_intended();
    loop {
        if current.join("refab.toml").exists() || current.join("default.project.json").exists() {
            return current;
        }
        if has_project_file(&current) {
            return current;
        }
        if !current.pop() {
            return start.canonicalize_or_intended();
        }
    }
}

fn has_project_file(path: &Path) -> bool {
    let Ok(entries) = path.read_dir() else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .ends_with(".project.json")
    })
}

pub fn normalize_asset_source(source: &str) -> Result<PathBuf> {
    let mut normalized = source.replace('\\', "/").trim_start_matches('/').to_owned();
    if let Some(stripped) = normalized.strip_prefix(&format!("{CONTENT_DIR}/")) {
        normalized = stripped.to_owned();
    }
    if let Some(stripped) = strip_place_prefix(&normalized) {
        normalized = stripped.to_owned();
    }
    if normalized.split('/').any(|part| part == "..") {
        return Err(anyhow!("file path cannot contain '..'"));
    }
    if !normalized.ends_with(".rbxm") && !normalized.ends_with(".rbxmx") {
        normalized.push_str(".rbxm");
    }
    Ok(PathBuf::from(normalized))
}

pub fn infer_target(source: &str) -> String {
    let normalized = source.replace('\\', "/");
    let source = strip_place_prefix(&normalized).unwrap_or(&normalized);
    let source = source
        .strip_prefix(&format!("{CONTENT_DIR}/"))
        .unwrap_or(source);
    source
        .trim_end_matches(".rbxm")
        .trim_end_matches(".rbxmx")
        .split('/')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(".")
}

pub fn asset_name(source: &str) -> String {
    Path::new(source)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Asset")
        .to_owned()
}

fn strip_place_prefix(source: &str) -> Option<&str> {
    let mut parts = source.splitn(4, '/');
    let first = parts.next()?;
    let _place = parts.next()?;
    let third = parts.next()?;
    if first != PLACES_DIR {
        return None;
    }
    if third == CONTENT_DIR {
        return parts.next();
    }
    source.splitn(3, '/').nth(2)
}

pub fn is_asset_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| matches!(extension.to_ascii_lowercase().as_str(), "rbxm" | "rbxmx"))
        .unwrap_or(false)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn slash(path: impl AsRef<Path>) -> String {
    path.as_ref()
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/")
}
