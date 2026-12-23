use crate::{
    assets::{AssetState, AssetSummary},
    config::{load_or_create_config, PlaceConfig, RefabConfig},
    metadata::{
        asset_path_from_sidecar, is_sidecar_file, metadata_for_asset, read_metadata, read_sidecar,
        sidecar_path, write_metadata, MetadataDiagnostics, MetadataIssue, RepairEntry,
        RepairReport,
    },
    paths::{
        asset_name, find_project_root, infer_target, is_asset_file, normalize_asset_source,
        sha256_hex, slash, CanonicalizeOrIntended,
    },
};
use anyhow::{anyhow, Result};
use std::{collections::HashSet, fs, path::PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct App {
    pub project_root: PathBuf,
    pub place_root: PathBuf,
    pub active_place: Option<PlaceConfig>,
    pub places: Vec<PlaceConfig>,
    pub all_places: bool,
}

impl App {
    pub fn discover(start: PathBuf) -> Result<Self> {
        let project_root = find_project_root(&start);
        Self::discover_configured(project_root)
    }

    pub fn discover_for_place(
        start: PathBuf,
        place_name: Option<&str>,
        all_places: bool,
    ) -> Result<Self> {
        let project_root = find_project_root(&start);
        let config = RefabConfig::from_project_root(&project_root)?;

        let Some(config) = config else {
            if place_name.is_some() || all_places {
                return Err(anyhow!(
                    "refab.toml was not found. Add one before using named places."
                ));
            }
            return Err(anyhow!(
                "refab.toml was not found. Run `refab run` from a Roblox project with root *.project.json files or places/<place> folders."
            ));
        };

        if all_places {
            return Ok(Self {
                place_root: project_root.clone(),
                active_place: None,
                places: config.places,
                all_places: true,
                project_root,
            });
        }

        let active_place = match place_name {
            Some(name) => Some(
                config
                    .find_place(name)
                    .ok_or_else(|| anyhow!("unknown place: {name}"))?,
            ),
            None if config.places.len() == 1 => config.places.first().cloned(),
            None if config.places.is_empty() => None,
            None => {
                return Err(anyhow!(
                    "multiple places are configured. Use `refab run` to load the full project."
                ))
            }
        };

        let place_root = active_place
            .as_ref()
            .map(|place| project_root.join(&place.root))
            .ok_or_else(|| anyhow!("refab.toml has no places configured."))?;

        Ok(Self {
            project_root,
            place_root,
            active_place,
            places: config.places,
            all_places: false,
        })
    }

    pub fn discover_configured(start: PathBuf) -> Result<Self> {
        let project_root = find_project_root(&start);
        let config = load_or_create_config(&project_root)?;
        if config.places.is_empty() {
            return Err(anyhow!(
                "refab.toml has no places configured. Add at least one [places.<name>] entry."
            ));
        }

        Ok(Self {
            place_root: project_root.clone(),
            active_place: None,
            places: config.places,
            all_places: true,
            project_root,
        })
    }

    pub fn for_place(&self, place_name: &str) -> Result<Self> {
        let place = self
            .places
            .iter()
            .find(|place| place.name == place_name)
            .ok_or_else(|| anyhow!("unknown place: {place_name}"))?
            .clone();

        Ok(Self {
            project_root: self.project_root.clone(),
            place_root: self.project_root.join(&place.root),
            active_place: Some(place),
            places: self.places.clone(),
            all_places: false,
        })
    }

    pub fn with_latest_config(&self) -> Result<Self> {
        let config = load_or_create_config(&self.project_root)?;
        if config.places.is_empty() {
            return Err(anyhow!(
                "refab.toml has no places configured. Add at least one [places.<name>] entry."
            ));
        }
        let active_place = self
            .active_place
            .as_ref()
            .and_then(|active| config.find_place(&active.name));
        let place_root = active_place
            .as_ref()
            .map(|place| self.project_root.join(&place.root))
            .unwrap_or_else(|| self.project_root.clone());

        Ok(Self {
            project_root: self.project_root.clone(),
            place_root,
            active_place,
            places: config.places,
            all_places: self.all_places,
        })
    }

    pub fn ensure_project_folders(&self) -> Result<()> {
        if self.all_places {
            for place in &self.places {
                fs::create_dir_all(self.project_root.join(&place.root))?;
            }
            return Ok(());
        }

        fs::create_dir_all(&self.place_root)?;
        Ok(())
    }

    pub fn scan_assets(&self) -> Result<Vec<AssetSummary>> {
        if self.all_places {
            let mut assets = Vec::new();
            for place in &self.places {
                let place_app = Self {
                    project_root: self.project_root.clone(),
                    place_root: self.project_root.join(&place.root),
                    active_place: Some(place.clone()),
                    places: self.places.clone(),
                    all_places: false,
                };
                assets.extend(place_app.scan_assets()?);
            }
            assets.sort_by(|a, b| a.source.cmp(&b.source));
            return Ok(assets);
        }

        self.ensure_project_folders()?;
        let mut assets = Vec::new();

        for entry in WalkDir::new(&self.place_root)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }

            let absolute = entry.path();
            if !is_asset_file(absolute) {
                continue;
            }

            let bytes = fs::read(absolute)?;
            let relative = slash(absolute.strip_prefix(&self.place_root)?);
            let source = self.source_from_content_relative(&relative);
            let metadata = read_metadata(absolute).ok().flatten();
            let has_metadata = metadata.is_some();
            let hash = sha256_hex(&bytes);
            let id = metadata
                .as_ref()
                .map(|metadata| metadata.id.clone())
                .unwrap_or_else(|| source.clone());
            let class_name = metadata
                .as_ref()
                .map(|metadata| metadata.class_name.clone())
                .unwrap_or_else(|| "rbxm".to_owned());

            assets.push(AssetSummary {
                id,
                name: asset_name(&relative),
                source: source.clone(),
                target: infer_target(&relative),
                class_name,
                hash,
                has_metadata,
                size: bytes.len() as u64,
                status: AssetState::Clean,
            });
        }

        assets.sort_by(|a, b| a.source.cmp(&b.source));
        Ok(assets)
    }

    pub fn asset_absolute_path(&self, source: &str) -> Result<PathBuf> {
        if let Some((place_name, relative)) = place_source_parts(source) {
            let place = self
                .places
                .iter()
                .find(|place| place.name == place_name)
                .ok_or_else(|| anyhow!("unknown place in asset source: {place_name}"))?;
            let relative = normalize_asset_source(&relative)?;
            return guarded_asset_path(&self.project_root.join(&place.root), relative);
        }

        let relative = normalize_asset_source(source)?;
        if self.active_place.is_none() {
            return Err(anyhow!(
                "file path must include a configured place prefix, for example places/place1/Workspace/Thing.rbxm"
            ));
        }
        guarded_asset_path(&self.place_root, relative)
    }

    pub fn source_from_content_relative(&self, relative: &str) -> String {
        if let Some(place) = &self.active_place {
            format!("places/{}/{relative}", place.name)
        } else {
            relative.to_owned()
        }
    }

    pub fn source_from_absolute_path(&self, absolute: &std::path::Path) -> Result<String> {
        let absolute = absolute.canonicalize_or_intended();

        if self.active_place.is_some() {
            if let Ok(relative) = absolute.strip_prefix(self.place_root.canonicalize_or_intended())
            {
                return Ok(self.source_from_content_relative(&slash(relative)));
            }
        }

        for place in &self.places {
            let root = self
                .project_root
                .join(&place.root)
                .canonicalize_or_intended();
            if let Ok(relative) = absolute.strip_prefix(root) {
                return Ok(format!("places/{}/{}", place.name, slash(relative)));
            }
        }

        Err(anyhow!(
            "file path is outside configured place folders in refab.toml"
        ))
    }

    pub fn repair_metadata(&self, check_only: bool) -> Result<RepairReport> {
        if self.all_places {
            let mut checked = 0;
            let mut missing = 0;
            let mut orphan = 0;
            let mut invalid = 0;
            let mut changed = 0;
            let mut created = 0;
            let mut updated = 0;
            let mut assets = Vec::new();

            for place in &self.places {
                let place_app = Self {
                    project_root: self.project_root.clone(),
                    place_root: self.project_root.join(&place.root),
                    active_place: Some(place.clone()),
                    places: self.places.clone(),
                    all_places: false,
                };
                let report = place_app.repair_metadata(check_only)?;
                checked += report.checked;
                missing += report.missing;
                orphan += report.orphan;
                invalid += report.invalid;
                changed += report.changed;
                created += report.created;
                updated += report.updated;
                assets.extend(report.assets);
            }

            assets.sort_by(|a, b| a.source.cmp(&b.source));
            return Ok(RepairReport {
                ok: true,
                checked,
                missing,
                orphan,
                invalid,
                changed,
                created,
                updated,
                assets,
            });
        }

        self.ensure_project_folders()?;

        let diagnostics = self.check_metadata()?;
        let mut created = 0;
        let mut updated = 0;
        let mut assets = Vec::new();
        let mut handled_sources = HashSet::new();
        let mut handled_metadata = HashSet::new();

        for moved in self.detect_moved_sidecars(&diagnostics)? {
            if !check_only {
                if let Some(parent) = moved.new_sidecar.parent() {
                    fs::create_dir_all(parent)?;
                }
                if !same_intended_path(&moved.old_sidecar, &moved.new_sidecar) {
                    fs::rename(&moved.old_sidecar, &moved.new_sidecar)?;
                }
                updated += 1;
            }

            handled_sources.insert(moved.source.clone());
            handled_metadata.insert(moved.old_metadata_source.clone());
            assets.push(RepairEntry {
                kind: "moved".to_owned(),
                source: moved.source,
                metadata_path: slash(moved.new_sidecar),
                id: moved.metadata.id,
                class_name: moved.metadata.class_name,
                hash: moved.metadata.hash,
                created: false,
                updated: !check_only,
            });
        }

        for issue in &diagnostics.issues {
            if issue
                .source
                .as_ref()
                .map(|source| handled_sources.contains(source))
                .unwrap_or(false)
            {
                continue;
            }
            if issue
                .metadata_path
                .as_ref()
                .map(|metadata_path| handled_metadata.contains(metadata_path))
                .unwrap_or(false)
            {
                continue;
            }

            let Some(source) = &issue.source else {
                assets.push(RepairEntry {
                    kind: issue.kind.clone(),
                    source: issue
                        .metadata_path
                        .clone()
                        .unwrap_or_else(|| "<unknown metadata>".to_owned()),
                    metadata_path: issue
                        .metadata_path
                        .clone()
                        .unwrap_or_else(|| "<unknown metadata>".to_owned()),
                    id: String::new(),
                    class_name: String::new(),
                    hash: String::new(),
                    created: false,
                    updated: false,
                });
                continue;
            };
            if issue.kind == "orphan" {
                continue;
            }

            let absolute = self.asset_absolute_path(source)?;
            let existing = read_metadata(&absolute).ok().flatten();
            let metadata = metadata_for_asset(
                &absolute,
                existing
                    .as_ref()
                    .map(|metadata| metadata.class_name.as_str()),
                existing.as_ref().map(|metadata| metadata.id.as_str()),
            )?;
            let metadata_path = slash(sidecar_path(&absolute));
            let will_create = issue.kind == "missing";
            let will_update = issue.kind == "invalid" || issue.kind == "changed";

            if !check_only {
                write_metadata(&absolute, &metadata)?;
                if will_create {
                    created += 1;
                } else if will_update {
                    updated += 1;
                }
            }

            assets.push(RepairEntry {
                kind: issue.kind.clone(),
                source: source.clone(),
                metadata_path,
                id: metadata.id,
                class_name: metadata.class_name,
                hash: metadata.hash,
                created: !check_only && will_create,
                updated: !check_only && will_update,
            });
        }

        assets.sort_by(|a, b| a.source.cmp(&b.source));
        Ok(RepairReport {
            ok: true,
            checked: diagnostics.checked,
            missing: diagnostics.missing,
            orphan: diagnostics.orphan,
            invalid: diagnostics.invalid,
            changed: diagnostics.changed,
            created,
            updated,
            assets,
        })
    }

    pub fn repair_runtime_metadata(&self) -> Result<RepairReport> {
        if self.all_places {
            let mut checked = 0;
            let mut missing = 0;
            let mut orphan = 0;
            let mut invalid = 0;
            let mut changed = 0;
            let mut created = 0;
            let mut updated = 0;
            let mut assets = Vec::new();

            for place in &self.places {
                let place_app = Self {
                    project_root: self.project_root.clone(),
                    place_root: self.project_root.join(&place.root),
                    active_place: Some(place.clone()),
                    places: self.places.clone(),
                    all_places: false,
                };
                let report = place_app.repair_runtime_metadata()?;
                checked += report.checked;
                missing += report.missing;
                orphan += report.orphan;
                invalid += report.invalid;
                changed += report.changed;
                created += report.created;
                updated += report.updated;
                assets.extend(report.assets);
            }

            assets.sort_by(|a, b| a.source.cmp(&b.source));
            return Ok(RepairReport {
                ok: true,
                checked,
                missing,
                orphan,
                invalid,
                changed,
                created,
                updated,
                assets,
            });
        }

        let diagnostics = self.check_metadata()?;
        let report = self.repair_metadata(false)?;
        if diagnostics.missing == 0 && diagnostics.invalid == 0 {
            self.delete_orphan_sidecars(&diagnostics)?;
        }
        Ok(report)
    }

    pub fn check_metadata(&self) -> Result<MetadataDiagnostics> {
        if self.all_places {
            let mut checked = 0;
            let mut missing = 0;
            let mut orphan = 0;
            let mut invalid = 0;
            let mut changed = 0;
            let mut issues = Vec::new();

            for place in &self.places {
                let place_app = Self {
                    project_root: self.project_root.clone(),
                    place_root: self.project_root.join(&place.root),
                    active_place: Some(place.clone()),
                    places: self.places.clone(),
                    all_places: false,
                };
                let diagnostics = place_app.check_metadata()?;
                checked += diagnostics.checked;
                missing += diagnostics.missing;
                orphan += diagnostics.orphan;
                invalid += diagnostics.invalid;
                changed += diagnostics.changed;
                issues.extend(diagnostics.issues);
            }

            return Ok(MetadataDiagnostics {
                ok: missing == 0 && orphan == 0 && invalid == 0 && changed == 0,
                checked,
                missing,
                orphan,
                invalid,
                changed,
                issues,
            });
        }

        self.ensure_project_folders()?;

        let mut checked = 0;
        let mut missing = 0;
        let mut orphan = 0;
        let mut invalid = 0;
        let mut changed = 0;
        let mut issues = Vec::new();

        for entry in WalkDir::new(&self.place_root)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }

            let absolute = entry.path();
            if is_asset_file(absolute) {
                checked += 1;
                let source = self.source_from_absolute_path(absolute)?;
                let metadata_path = slash(sidecar_path(absolute));
                match read_metadata(absolute) {
                    Ok(Some(metadata)) => {
                        let hash = sha256_hex(&fs::read(absolute)?);
                        if metadata.hash != hash {
                            changed += 1;
                            issues.push(MetadataIssue {
                                kind: "changed".to_owned(),
                                source: Some(source),
                                metadata_path: Some(metadata_path),
                                message: "Metadata hash does not match the asset file.".to_owned(),
                            });
                        }
                    }
                    Ok(None) => {
                        missing += 1;
                        issues.push(MetadataIssue {
                            kind: "missing".to_owned(),
                            source: Some(source),
                            metadata_path: Some(metadata_path),
                            message: "Asset file is missing Refab metadata.".to_owned(),
                        });
                    }
                    Err(error) => {
                        invalid += 1;
                        issues.push(MetadataIssue {
                            kind: "invalid".to_owned(),
                            source: Some(source),
                            metadata_path: Some(metadata_path),
                            message: error.to_string(),
                        });
                    }
                }
            } else if is_sidecar_file(absolute) && asset_path_from_sidecar(absolute).is_none() {
                orphan += 1;
                issues.push(MetadataIssue {
                    kind: "orphan".to_owned(),
                    source: None,
                    metadata_path: Some(self.source_from_absolute_path(absolute)?),
                    message: "Metadata file has no matching .rbxm or .rbxmx asset.".to_owned(),
                });
            }
        }

        Ok(MetadataDiagnostics {
            ok: missing == 0 && orphan == 0 && invalid == 0 && changed == 0,
            checked,
            missing,
            orphan,
            invalid,
            changed,
            issues,
        })
    }

    fn detect_moved_sidecars(
        &self,
        diagnostics: &MetadataDiagnostics,
    ) -> Result<Vec<MovedSidecar>> {
        let missing = diagnostics
            .issues
            .iter()
            .filter(|issue| issue.kind == "missing")
            .collect::<Vec<_>>();
        let orphans = diagnostics
            .issues
            .iter()
            .filter(|issue| issue.kind == "orphan")
            .collect::<Vec<_>>();
        let mut moves = Vec::new();
        let mut used_orphans = HashSet::new();

        for issue in missing {
            let Some(source) = &issue.source else {
                continue;
            };
            let asset_absolute = self.asset_absolute_path(source)?;
            let asset_hash = sha256_hex(&fs::read(&asset_absolute)?);
            let mut matches = Vec::new();

            for orphan in &orphans {
                let Some(metadata_source) = &orphan.metadata_path else {
                    continue;
                };
                if used_orphans.contains(metadata_source) {
                    continue;
                }

                let old_sidecar = self.raw_absolute_path(metadata_source)?;
                let Ok(metadata) = read_sidecar(&old_sidecar) else {
                    continue;
                };
                if metadata.hash == asset_hash {
                    matches.push((metadata_source.clone(), old_sidecar, metadata));
                }
            }

            if matches.len() != 1 {
                continue;
            }

            let (old_metadata_source, old_sidecar, metadata) = matches.remove(0);
            used_orphans.insert(old_metadata_source.clone());
            moves.push(MovedSidecar {
                source: source.clone(),
                old_metadata_source,
                old_sidecar,
                new_sidecar: sidecar_path(&asset_absolute),
                metadata,
            });
        }

        Ok(moves)
    }

    fn raw_absolute_path(&self, source: &str) -> Result<PathBuf> {
        if let Some((place_name, relative)) = place_source_parts(source) {
            let place = self
                .places
                .iter()
                .find(|place| place.name == place_name)
                .ok_or_else(|| anyhow!("unknown place in file source: {place_name}"))?;
            return guarded_raw_path(
                &self.project_root.join(&place.root),
                PathBuf::from(relative),
            );
        }

        if self.active_place.is_none() {
            return Err(anyhow!(
                "file path must include a configured place prefix, for example places/place1/Workspace/Thing.rbxm"
            ));
        }

        guarded_raw_path(&self.place_root, PathBuf::from(source))
    }

    fn delete_orphan_sidecars(&self, diagnostics: &MetadataDiagnostics) -> Result<()> {
        for issue in &diagnostics.issues {
            if issue.kind != "orphan" {
                continue;
            }
            let Some(metadata_path) = &issue.metadata_path else {
                continue;
            };
            let absolute = self.raw_absolute_path(metadata_path)?;
            if is_sidecar_file(&absolute) && absolute.exists() {
                fs::remove_file(&absolute)?;
            }
        }
        Ok(())
    }
}

#[derive(Debug)]
struct MovedSidecar {
    source: String,
    old_metadata_source: String,
    old_sidecar: PathBuf,
    new_sidecar: PathBuf,
    metadata: crate::metadata::AssetMetadata,
}

fn guarded_asset_path(root: &std::path::Path, relative: PathBuf) -> Result<PathBuf> {
    let absolute = root.join(relative).canonicalize_or_intended();
    let relative_from_place_root = absolute
        .strip_prefix(root.canonicalize_or_intended())
        .map_err(|_| anyhow!("file path is outside the configured place folder"))?;
    if relative_from_place_root
        .components()
        .any(|part| part.as_os_str() == "..")
    {
        return Err(anyhow!("file path is outside the configured place folder"));
    }
    Ok(absolute)
}

fn guarded_raw_path(root: &std::path::Path, relative: PathBuf) -> Result<PathBuf> {
    let relative = relative.to_string_lossy().replace('\\', "/");
    if relative.split('/').any(|part| part == "..") {
        return Err(anyhow!("file path cannot contain '..'"));
    }

    let absolute = root.join(relative).canonicalize_or_intended();
    let relative_from_place_root = absolute
        .strip_prefix(root.canonicalize_or_intended())
        .map_err(|_| anyhow!("file path is outside the configured place folder"))?;
    if relative_from_place_root
        .components()
        .any(|part| part.as_os_str() == "..")
    {
        return Err(anyhow!("file path is outside the configured place folder"));
    }
    Ok(absolute)
}

fn place_source_parts(source: &str) -> Option<(String, String)> {
    let normalized = source.trim_start_matches('/').replace('\\', "/");
    let mut parts = normalized.splitn(4, '/');
    let first = parts.next()?;
    let place = parts.next()?;
    let third = parts.next()?;
    let rest = parts.next()?;
    if first == "places" && third == "content" {
        Some((place.to_owned(), rest.to_owned()))
    } else {
        let rest = format!("{third}/{rest}");
        if first == "places" {
            Some((place.to_owned(), rest))
        } else {
            None
        }
    }
}

fn same_intended_path(left: &std::path::Path, right: &std::path::Path) -> bool {
    let left = slash(left.canonicalize_or_intended());
    let right = slash(right.canonicalize_or_intended());
    if cfg!(windows) {
        left.eq_ignore_ascii_case(&right)
    } else {
        left == right
    }
}
