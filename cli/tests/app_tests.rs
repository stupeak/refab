use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use refab::{
    app::App,
    assets::AssetState,
    config::{discover_config, load_or_create_config, CONFIG_FILE},
    metadata::{read_metadata, sidecar_path},
    paths::{slash, CanonicalizeOrIntended},
};

fn temp_project() -> PathBuf {
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("refab-test-{id}"));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("default.project.json"), "{}").unwrap();
    root
}

fn temp_multi_place_project() -> PathBuf {
    let root = temp_project();
    fs::write(
        root.join("refab.toml"),
        r#"
[places.lobby]
root = "places/lobby"

[places.gameplay]
root = "places/gameplay"
"#,
    )
    .unwrap();
    root
}

#[test]
fn discovers_project_root_from_nested_directory() {
    let root = temp_project();
    let nested = root.join("src").join("client");
    fs::create_dir_all(&nested).unwrap();

    let app = App::discover(nested).unwrap();

    assert_eq!(app.project_root, root.canonicalize_or_intended());
    assert!(app.all_places);
    assert_eq!(app.project_root, root.canonicalize_or_intended());

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn scans_rbxm_assets_as_clean_sorted_entries() {
    let root = temp_project();
    fs::write(
        root.join("refab.toml"),
        r#"
[places.default]
root = "places/default"
"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("places").join("default").join("Workspace")).unwrap();
    fs::create_dir_all(root.join("places").join("default").join("StarterGui")).unwrap();
    fs::create_dir_all(
        root.join("places")
            .join("default")
            .join("ServerStorage")
            .join("Drops"),
    )
    .unwrap();
    fs::write(
        root.join("places")
            .join("default")
            .join("Workspace")
            .join("Rewards.rbxm"),
        b"workspace",
    )
    .unwrap();
    fs::write(
        root.join("places")
            .join("default")
            .join("StarterGui")
            .join("CurrencyUI.rbxm"),
        b"gui",
    )
    .unwrap();
    fs::write(
        root.join("places").join("default").join("README.md"),
        b"ignored",
    )
    .unwrap();
    fs::write(
        root.join("places")
            .join("default")
            .join("ServerStorage")
            .join("Drops")
            .join("RewardChest.rbxm"),
        b"server",
    )
    .unwrap();

    let app = App::discover_configured(root.clone()).unwrap();
    let assets = app.scan_assets().unwrap();

    assert_eq!(assets.len(), 3);
    assert_eq!(
        assets[0].source,
        "places/default/ServerStorage/Drops/RewardChest.rbxm"
    );
    assert_eq!(assets[0].target, "ServerStorage.Drops.RewardChest");
    assert_eq!(assets[0].name, "RewardChest");
    assert_eq!(assets[0].size, 6);
    assert!(matches!(assets[0].status, AssetState::Clean));
    assert_eq!(
        assets[1].source,
        "places/default/StarterGui/CurrencyUI.rbxm"
    );
    assert_eq!(assets[1].target, "StarterGui.CurrencyUI");
    assert_eq!(assets[2].source, "places/default/Workspace/Rewards.rbxm");
    assert_eq!(assets[2].target, "Workspace.Rewards");

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn scan_uses_refab_sidecar_metadata_when_present() {
    let root = temp_project();
    fs::write(
        root.join("refab.toml"),
        r#"
[places.default]
root = "places/default"
"#,
    )
    .unwrap();
    let workspace = root.join("places").join("default").join("Workspace");
    fs::create_dir_all(&workspace).unwrap();
    let asset_path = workspace.join("Car.rbxm");
    fs::write(&asset_path, b"car").unwrap();
    fs::write(
        sidecar_path(&asset_path),
        r#"{
  "v": 2,
  "id": "car_stable_id",
  "className": "Model",
  "hash": "old"
}
"#,
    )
    .unwrap();

    let app = App::discover_configured(root.clone()).unwrap();
    let assets = app.scan_assets().unwrap();

    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].id, "car_stable_id");
    assert_eq!(assets[0].class_name, "Model");
    assert!(assets[0].has_metadata);
    assert_ne!(assets[0].hash, "old");

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn repair_creates_missing_refab_sidecars() {
    let root = temp_project();
    fs::write(
        root.join("refab.toml"),
        r#"
[places.default]
root = "places/default"
"#,
    )
    .unwrap();
    let workspace = root.join("places").join("default").join("Workspace");
    fs::create_dir_all(&workspace).unwrap();
    let asset_path = workspace.join("Car.rbxm");
    fs::write(&asset_path, b"car").unwrap();

    let app = App::discover_configured(root.clone()).unwrap();
    let dry_report = app.repair_metadata(true).unwrap();
    assert_eq!(dry_report.checked, 1);
    assert_eq!(dry_report.missing, 1);
    assert_eq!(dry_report.created, 0);
    assert!(!sidecar_path(&asset_path).exists());

    let report = app.repair_metadata(false).unwrap();
    assert_eq!(report.checked, 1);
    assert_eq!(report.missing, 1);
    assert_eq!(report.created, 1);

    let metadata = read_metadata(&asset_path).unwrap().unwrap();
    assert_eq!(metadata.v, 2);
    assert_eq!(metadata.class_name, "rbxm");
    assert!(metadata.id.starts_with("car_"));

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn metadata_check_reports_missing_and_orphan_sidecars() {
    let root = temp_project();
    fs::write(
        root.join("refab.toml"),
        r#"
[places.default]
root = "places/default"
"#,
    )
    .unwrap();
    let workspace = root.join("places").join("default").join("Workspace");
    let moved = workspace.join("Moved");
    fs::create_dir_all(&moved).unwrap();
    fs::write(moved.join("Car.rbxm"), b"car").unwrap();
    fs::write(
        workspace.join("Car.refab.json"),
        r#"{
  "v": 2,
  "id": "car_stable_id",
  "className": "Model",
  "hash": "old"
}
"#,
    )
    .unwrap();

    let app = App::discover_configured(root.clone()).unwrap();
    let diagnostics = app.check_metadata().unwrap();

    assert!(!diagnostics.ok);
    assert_eq!(diagnostics.checked, 1);
    assert_eq!(diagnostics.missing, 1);
    assert_eq!(diagnostics.orphan, 1);
    assert_eq!(diagnostics.invalid, 0);
    assert_eq!(diagnostics.changed, 0);

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn repair_moves_matching_refab_sidecar_after_asset_move() {
    let root = temp_project();
    fs::write(
        root.join("refab.toml"),
        r#"
[places.default]
root = "places/default"
"#,
    )
    .unwrap();
    let workspace = root.join("places").join("default").join("Workspace");
    let moved = workspace.join("Moved");
    fs::create_dir_all(&moved).unwrap();
    let original_asset = workspace.join("Car.rbxm");
    let moved_asset = moved.join("Car.rbxm");
    fs::write(&original_asset, b"car").unwrap();

    let app = App::discover_configured(root.clone()).unwrap();
    app.repair_metadata(false).unwrap();
    let original_metadata = read_metadata(&original_asset).unwrap().unwrap();
    fs::rename(&original_asset, &moved_asset).unwrap();

    let report = app.repair_metadata(false).unwrap();

    assert_eq!(report.updated, 1);
    assert!(report.assets.iter().any(|asset| asset.kind == "moved"));
    assert!(!sidecar_path(&original_asset).exists());
    assert!(sidecar_path(&moved_asset).exists());

    let moved_metadata = read_metadata(&moved_asset).unwrap().unwrap();
    assert_eq!(moved_metadata.id, original_metadata.id);
    assert_eq!(moved_metadata.hash, original_metadata.hash);
    assert!(app.check_metadata().unwrap().ok);

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn repair_moves_refab_sidecar_after_asset_rename() {
    let root = temp_project();
    fs::write(
        root.join("refab.toml"),
        r#"
[places.default]
root = "places/default"
"#,
    )
    .unwrap();
    let workspace = root.join("places").join("default").join("Workspace");
    fs::create_dir_all(&workspace).unwrap();
    let original_asset = workspace.join("Car.rbxm");
    let renamed_asset = workspace.join("Truck.rbxm");
    fs::write(&original_asset, b"same content").unwrap();

    let app = App::discover_configured(root.clone()).unwrap();
    app.repair_metadata(false).unwrap();
    let original_metadata = read_metadata(&original_asset).unwrap().unwrap();
    fs::rename(&original_asset, &renamed_asset).unwrap();

    let report = app.repair_metadata(false).unwrap();

    assert_eq!(report.updated, 1);
    assert!(report.assets.iter().any(|asset| asset.kind == "moved"));
    assert!(!sidecar_path(&original_asset).exists());
    assert!(sidecar_path(&renamed_asset).exists());

    let renamed_metadata = read_metadata(&renamed_asset).unwrap().unwrap();
    assert_eq!(renamed_metadata.id, original_metadata.id);
    assert_eq!(renamed_metadata.hash, original_metadata.hash);
    assert!(app.check_metadata().unwrap().ok);

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn runtime_repair_deletes_sidecar_after_asset_delete() {
    let root = temp_project();
    fs::write(
        root.join("refab.toml"),
        r#"
[places.default]
root = "places/default"
"#,
    )
    .unwrap();
    let workspace = root.join("places").join("default").join("Workspace");
    fs::create_dir_all(&workspace).unwrap();
    let asset_path = workspace.join("Car.rbxm");
    fs::write(&asset_path, b"car").unwrap();

    let app = App::discover_configured(root.clone()).unwrap();
    app.repair_metadata(false).unwrap();
    let metadata_path = sidecar_path(&asset_path);
    assert!(metadata_path.exists());

    fs::remove_file(&asset_path).unwrap();
    app.repair_runtime_metadata().unwrap();

    assert!(!metadata_path.exists());
    assert!(app.check_metadata().unwrap().ok);

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn repair_command_keeps_orphan_sidecar_after_asset_delete() {
    let root = temp_project();
    fs::write(
        root.join("refab.toml"),
        r#"
[places.default]
root = "places/default"
"#,
    )
    .unwrap();
    let workspace = root.join("places").join("default").join("Workspace");
    fs::create_dir_all(&workspace).unwrap();
    let asset_path = workspace.join("Car.rbxm");
    fs::write(&asset_path, b"car").unwrap();

    let app = App::discover_configured(root.clone()).unwrap();
    app.repair_metadata(false).unwrap();
    let metadata_path = sidecar_path(&asset_path);
    fs::remove_file(&asset_path).unwrap();

    let report = app.repair_metadata(false).unwrap();

    assert_eq!(report.orphan, 1);
    assert!(metadata_path.exists());

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn repair_does_not_guess_rename_when_multiple_orphans_match_hash() {
    let root = temp_project();
    fs::write(
        root.join("refab.toml"),
        r#"
[places.default]
root = "places/default"
"#,
    )
    .unwrap();
    let workspace = root.join("places").join("default").join("Workspace");
    fs::create_dir_all(&workspace).unwrap();
    let asset_path = workspace.join("Truck.rbxm");
    fs::write(&asset_path, b"same content").unwrap();

    let metadata = r#"{
  "v": 2,
  "id": "asset_stable_id",
  "className": "Model",
  "hash": "a636bd7cd42060a4d07fa1bfbcc010eb7794c2ba721e1e3e4c20335a15b66eaf"
}
"#;
    fs::write(workspace.join("Car.refab.json"), metadata).unwrap();
    fs::write(workspace.join("Boat.refab.json"), metadata).unwrap();

    let app = App::discover_configured(root.clone()).unwrap();
    let report = app.repair_metadata(false).unwrap();

    assert_eq!(report.updated, 0);
    assert_eq!(report.created, 1);
    assert!(sidecar_path(&asset_path).exists());
    assert!(workspace.join("Car.refab.json").exists());
    assert!(workspace.join("Boat.refab.json").exists());

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn repair_updates_changed_refab_sidecar_hash() {
    let root = temp_project();
    fs::write(
        root.join("refab.toml"),
        r#"
[places.default]
root = "places/default"
"#,
    )
    .unwrap();
    let workspace = root.join("places").join("default").join("Workspace");
    fs::create_dir_all(&workspace).unwrap();
    let asset_path = workspace.join("Car.rbxm");
    fs::write(&asset_path, b"car").unwrap();
    fs::write(
        sidecar_path(&asset_path),
        r#"{
  "v": 2,
  "id": "car_stable_id",
  "className": "Model",
  "hash": "old"
}
"#,
    )
    .unwrap();

    let app = App::discover_configured(root.clone()).unwrap();
    let diagnostics = app.check_metadata().unwrap();
    assert_eq!(diagnostics.changed, 1);

    let report = app.repair_metadata(false).unwrap();
    assert_eq!(report.updated, 1);
    let metadata = read_metadata(&asset_path).unwrap().unwrap();
    assert_eq!(metadata.id, "car_stable_id");
    assert_eq!(metadata.class_name, "Model");
    assert_ne!(metadata.hash, "old");

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn resolves_asset_paths_under_place_root() {
    let root = temp_multi_place_project();
    let app = App::discover_for_place(root.clone(), Some("lobby"), false).unwrap();

    let absolute = app
        .asset_absolute_path("places/lobby/Workspace/Rewards")
        .unwrap();

    assert_eq!(
        slash(absolute.strip_prefix(app.place_root).unwrap()),
        "Workspace/Rewards.rbxm"
    );

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rejects_asset_paths_that_escape_place_root() {
    let root = temp_multi_place_project();
    let app = App::discover_for_place(root.clone(), Some("lobby"), false).unwrap();

    let error = app
        .asset_absolute_path("places/lobby/Workspace/../../default.project.json")
        .unwrap_err();

    assert!(error.to_string().contains("cannot contain '..'"));

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn discovers_named_place_root_from_refab_config() {
    let root = temp_multi_place_project();
    let workspace = root.join("places").join("lobby").join("Workspace");
    fs::create_dir_all(&workspace).unwrap();
    fs::write(workspace.join("Boat.rbxm"), b"boat").unwrap();

    let app = App::discover_for_place(root.clone(), Some("lobby"), false).unwrap();
    let assets = app.scan_assets().unwrap();

    assert_eq!(app.active_place.as_ref().unwrap().name, "lobby");
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].source, "places/lobby/Workspace/Boat.rbxm");
    assert_eq!(assets[0].target, "Workspace.Boat");

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn discovers_all_configured_places_for_runtime() {
    let root = temp_multi_place_project();
    let lobby_workspace = root.join("places").join("lobby").join("Workspace");
    let gameplay_workspace = root.join("places").join("gameplay").join("Workspace");
    fs::create_dir_all(&lobby_workspace).unwrap();
    fs::create_dir_all(&gameplay_workspace).unwrap();
    fs::write(lobby_workspace.join("Boat.rbxm"), b"boat").unwrap();
    fs::write(gameplay_workspace.join("Car.rbxm"), b"car").unwrap();

    let app = App::discover_configured(root.clone()).unwrap();
    let assets = app.scan_assets().unwrap();

    assert!(app.all_places);
    assert_eq!(assets.len(), 2);
    assert_eq!(assets[0].source, "places/gameplay/Workspace/Car.rbxm");
    assert_eq!(assets[1].source, "places/lobby/Workspace/Boat.rbxm");

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn creates_refab_config_from_root_project_files() {
    let root = std::env::temp_dir().join(format!(
        "refab-config-test-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(root.join("places").join("lobby")).unwrap();
    fs::create_dir_all(root.join("places").join("gameplay")).unwrap();
    fs::write(root.join("lobby.project.json"), "{}").unwrap();
    fs::write(root.join("gameplay.project.json"), "{}").unwrap();

    let config = load_or_create_config(&root).unwrap();
    let written = fs::read_to_string(root.join(CONFIG_FILE)).unwrap();

    assert_eq!(config.places.len(), 2);
    assert!(written.contains("[places.gameplay]"));
    assert!(written.contains("root = \"places/gameplay\""));
    assert!(written.contains("[places.lobby]"));
    assert!(written.contains("root = \"places/lobby\""));
    assert!(!written.contains("project ="));

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn load_config_does_not_rewrite_existing_refab_toml() {
    let root = std::env::temp_dir().join(format!(
        "refab-existing-config-test-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(root.join("places").join("lobby")).unwrap();
    fs::create_dir_all(root.join("places").join("gameplay")).unwrap();
    fs::write(root.join("lobby.project.json"), "{}").unwrap();
    fs::write(root.join("gameplay.project.json"), "{}").unwrap();
    let original = r#"
[places.lobby]
root = "places/lobby"
"#;
    fs::write(root.join(CONFIG_FILE), original).unwrap();

    let config = load_or_create_config(&root).unwrap();
    let written = fs::read_to_string(root.join(CONFIG_FILE)).unwrap();

    assert_eq!(config.places.len(), 1);
    assert_eq!(config.places[0].name, "lobby");
    assert_eq!(written, original);

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn discovers_place_folders_without_project_files() {
    let root = std::env::temp_dir().join(format!(
        "refab-folder-test-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(root.join("places").join("sandbox")).unwrap();

    let config = discover_config(&root).unwrap();

    assert_eq!(config.places.len(), 1);
    assert_eq!(config.places[0].name, "sandbox");
    assert_eq!(slash(&config.places[0].root), "places/sandbox");

    fs::remove_dir_all(root).unwrap();
}
