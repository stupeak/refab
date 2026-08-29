use crate::paths::{asset_name, sha256_hex};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const METADATA_VERSION: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetMetadata {
    pub v: u32,
    pub id: String,
    pub class_name: String,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairEntry {
    pub kind: String,
    pub source: String,
    pub metadata_path: String,
    pub id: String,
    pub class_name: String,
    pub hash: String,
    pub created: bool,
    pub updated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairReport {
    pub ok: bool,
    pub checked: usize,
    pub missing: usize,
    pub orphan: usize,
    pub invalid: usize,
    pub changed: usize,
    pub created: usize,
    pub updated: usize,
    pub assets: Vec<RepairEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataIssue {
    pub kind: String,
    pub source: Option<String>,
    pub metadata_path: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataDiagnostics {
    pub ok: bool,
    pub checked: usize,
    pub missing: usize,
    pub orphan: usize,
    pub invalid: usize,
    pub changed: usize,
    pub issues: Vec<MetadataIssue>,
}

pub fn sidecar_path(asset_path: &Path) -> PathBuf {
    let mut sidecar = asset_path.to_path_buf();
    let stem = asset_path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("asset");
    sidecar.set_file_name(format!("{stem}.refab.json"));
    sidecar
}

pub fn asset_path_from_sidecar(sidecar_path: &Path) -> Option<PathBuf> {
    let file_name = sidecar_path.file_name()?.to_str()?;
    let stem = file_name.strip_suffix(".refab.json")?;
    let mut rbxm = sidecar_path.to_path_buf();
    rbxm.set_file_name(format!("{stem}.rbxm"));
    if rbxm.exists() {
        return Some(rbxm);
    }

    let mut rbxmx = sidecar_path.to_path_buf();
    rbxmx.set_file_name(format!("{stem}.rbxmx"));
    if rbxmx.exists() {
        return Some(rbxmx);
    }

    None
}

pub fn is_sidecar_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.ends_with(".refab.json"))
        .unwrap_or(false)
}

pub fn read_metadata(asset_path: &Path) -> Result<Option<AssetMetadata>> {
    let sidecar = sidecar_path(asset_path);
    if !sidecar.exists() {
        return Ok(None);
    }

    let text = fs::read_to_string(&sidecar)
        .with_context(|| format!("failed to read {}", sidecar.display()))?;
    let metadata = serde_json::from_str(&text)
        .with_context(|| format!("failed to parse {}", sidecar.display()))?;
    Ok(Some(metadata))
}

pub fn read_sidecar(sidecar_path: &Path) -> Result<AssetMetadata> {
    let text = fs::read_to_string(sidecar_path)
        .with_context(|| format!("failed to read {}", sidecar_path.display()))?;
    serde_json::from_str(&text)
        .with_context(|| format!("failed to parse {}", sidecar_path.display()))
}

pub fn write_metadata(asset_path: &Path, metadata: &AssetMetadata) -> Result<()> {
    let sidecar = sidecar_path(asset_path);
    if let Some(parent) = sidecar.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = format!("{}\n", serde_json::to_string_pretty(metadata)?);
    fs::write(&sidecar, text).with_context(|| format!("failed to write {}", sidecar.display()))
}

pub fn delete_metadata(asset_path: &Path) -> Result<()> {
    let sidecar = sidecar_path(asset_path);
    if sidecar.exists() {
        fs::remove_file(&sidecar)
            .with_context(|| format!("failed to delete {}", sidecar.display()))?;
    }
    Ok(())
}

pub fn metadata_for_asset(
    asset_path: &Path,
    class_name: Option<&str>,
    id: Option<&str>,
) -> Result<AssetMetadata> {
    let bytes = fs::read(asset_path)?;
    let hash = sha256_hex(&bytes);
    let class_name = class_name
        .filter(|value| !value.is_empty())
        .unwrap_or("rbxm")
        .to_owned();
    let id = id
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| generated_id(asset_path, &hash));

    Ok(AssetMetadata {
        v: METADATA_VERSION,
        id,
        class_name,
        hash,
    })
}

fn generated_id(asset_path: &Path, hash: &str) -> String {
    let name = asset_name(&asset_path.to_string_lossy());
    let slug = slugify(&name);
    let suffix = hash.get(0..8).unwrap_or(hash);
    format!("{slug}_{suffix}")
}

fn slugify(value: &str) -> String {
    let mut slug = String::new();
    let mut previous_separator = false;

    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
            previous_separator = false;
        } else if !previous_separator {
            slug.push('_');
            previous_separator = true;
        }
    }

    let trimmed = slug.trim_matches('_');
    if trimmed.is_empty() {
        "asset".to_owned()
    } else {
        trimmed.to_owned()
    }
}
