use anyhow::{anyhow, Context, Result};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const CONFIG_FILE: &str = "refab.toml";

#[derive(Debug, Clone, Default)]
pub struct RefabConfig {
    pub places: Vec<PlaceConfig>,
}

#[derive(Debug, Clone)]
pub struct PlaceConfig {
    pub name: String,
    pub root: PathBuf,
    pub place_id: Option<u64>,
}

impl RefabConfig {
    pub fn from_project_root(project_root: &Path) -> Result<Option<Self>> {
        let path = project_root.join(CONFIG_FILE);
        if !path.exists() {
            return Ok(None);
        }

        let text = fs::read_to_string(&path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        Ok(Some(parse_config(&text)?))
    }

    pub fn find_place(&self, name: &str) -> Option<PlaceConfig> {
        self.places.iter().find(|place| place.name == name).cloned()
    }
}

pub fn load_or_create_config(project_root: &Path) -> Result<RefabConfig> {
    if let Some(config) = RefabConfig::from_project_root(project_root)? {
        if !config.places.is_empty() {
            return Ok(config);
        }
    }

    let config = discover_config(project_root)?;
    write_config(project_root, &config)?;
    Ok(config)
}

pub fn discover_config(project_root: &Path) -> Result<RefabConfig> {
    let mut places = BTreeMap::<String, PlaceConfig>::new();

    for project in root_project_files(project_root)? {
        let Some(file_name) = project.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let name = place_name_from_project_file(file_name, project_root);
        places.entry(name.clone()).or_insert_with(|| PlaceConfig {
            name: name.clone(),
            root: PathBuf::from("places").join(&name),
            place_id: None,
        });
    }

    let places_dir = project_root.join("places");
    if places_dir.exists() {
        for entry in fs::read_dir(&places_dir)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }

            let name = entry.file_name().to_string_lossy().to_string();
            let root = PathBuf::from("places").join(&name);
            places.entry(name.clone()).or_insert_with(|| PlaceConfig {
                name,
                root,
                place_id: None,
            });
        }
    }

    if places.is_empty() {
        let project = project_root.join("default.project.json");
        if project.exists() {
            places.insert(
                "default".to_owned(),
                PlaceConfig {
                    name: "default".to_owned(),
                    root: PathBuf::from("places").join("default"),
                    place_id: None,
                },
            );
        }
    }

    if places.is_empty() {
        return Err(anyhow!(
            "could not find any places. Add a root *.project.json or a places/<place> folder."
        ));
    }

    Ok(RefabConfig {
        places: places.into_values().collect(),
    })
}

pub fn write_config(project_root: &Path, config: &RefabConfig) -> Result<()> {
    let mut output = String::new();
    for (index, place) in config.places.iter().enumerate() {
        if index > 0 {
            output.push('\n');
        }
        output.push_str(&format!("[places.{}]\n", place.name));
        output.push_str(&format!("root = \"{}\"\n", slash_config_path(&place.root)));
        if let Some(place_id) = place.place_id {
            output.push_str(&format!("place_id = {place_id}\n"));
        }
    }

    fs::write(project_root.join(CONFIG_FILE), output).with_context(|| {
        format!(
            "failed to write {}",
            project_root.join(CONFIG_FILE).display()
        )
    })
}

pub fn parse_config(text: &str) -> Result<RefabConfig> {
    let mut config = RefabConfig::default();
    let mut current_section = String::new();
    let mut current_place: Option<PlaceConfig> = None;

    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            if let Some(place) = current_place.take() {
                config.places.push(place);
            }

            current_section = line
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .to_owned();

            if let Some(name) = current_section.strip_prefix("places.") {
                current_place = Some(PlaceConfig {
                    name: name.trim().to_owned(),
                    root: PathBuf::new(),
                    place_id: None,
                });
            }
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            return Err(anyhow!("invalid config line: {raw_line}"));
        };
        let key = key.trim();
        let value = value.trim();

        match current_section.as_str() {
            section if section.starts_with("places.") => {
                let place = current_place
                    .as_mut()
                    .ok_or_else(|| anyhow!("place section was not initialized"))?;
                match key {
                    "root" => place.root = PathBuf::from(parse_string(value)?),
                    "place_id" => place.place_id = Some(parse_u64(value)?),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    if let Some(place) = current_place.take() {
        config.places.push(place);
    }

    for place in &mut config.places {
        if place.root.as_os_str().is_empty() {
            place.root = PathBuf::from("places").join(&place.name);
        }
    }

    Ok(config)
}

fn parse_string(value: &str) -> Result<String> {
    let value = value.trim();
    if value.starts_with('"') && value.ends_with('"') && value.len() >= 2 {
        return Ok(value[1..value.len() - 1].to_owned());
    }
    Ok(value.to_owned())
}

fn parse_u64(value: &str) -> Result<u64> {
    parse_string(value)?
        .parse::<u64>()
        .with_context(|| format!("expected number, got {value}"))
}

fn root_project_files(project_root: &Path) -> Result<Vec<PathBuf>> {
    let mut projects = Vec::new();
    for entry in fs::read_dir(project_root)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }

        let file_name = entry.file_name().to_string_lossy().to_string();
        if is_place_project_file(&file_name) {
            projects.push(entry.path());
        }
    }
    projects.sort();
    Ok(projects)
}

fn is_place_project_file(file_name: &str) -> bool {
    file_name.ends_with(".project.json") && file_name != "plugin.project.json"
}

fn place_name_from_project_file(file_name: &str, project_root: &Path) -> String {
    if file_name == "default.project.json" {
        return project_root
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("default")
            .to_owned();
    }

    file_name
        .strip_suffix(".project.json")
        .unwrap_or(file_name)
        .to_owned()
}

fn slash_config_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
