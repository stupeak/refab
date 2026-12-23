use crate::{
    app::App,
    assets::{
        AssetState, AssetSummary, CompareAssetRequest, DeleteAssetRequest, WriteAssetRequest,
        WriteMetadataRequest,
    },
    metadata::{delete_metadata, metadata_for_asset, write_metadata},
    paths::{asset_name, infer_target, is_asset_file, sha256_hex, slash, CanonicalizeOrIntended},
    version::{CLI_VERSION, PROTOCOL_VERSION},
};
use anyhow::{anyhow, Context, Result};
use base64::{engine::general_purpose, Engine as _};
use notify::{recommended_watcher, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    env, fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};
use url::Url;

pub const DEFAULT_PORT: u16 = 34874;

pub fn helper_port() -> u16 {
    env::var("REFAB_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(DEFAULT_PORT)
}

pub fn run_helper(app: App, port: u16) -> Result<()> {
    let address = format!("127.0.0.1:{port}");
    let server = Server::http(&address).map_err(|error| anyhow!("{error}"))?;
    let state = RuntimeState::new(&app);

    println!("Refab listening on http://{address}");
    println!("Project root: {}", app.project_root.display());
    if let Some(place) = &app.active_place {
        println!("Place:        {}", place.name);
        println!("Place root:   {}", app.place_root.display());
    } else if app.all_places {
        println!("Places:       all");
    } else {
        println!("Place root:   {}", app.place_root.display());
    }
    print_metadata_preflight(&state.metadata(&app)?);

    for request in server.incoming_requests() {
        match handle_request(&app, &state, request) {
            Ok(should_stop) if should_stop => break,
            Ok(_) => {}
            Err(error) => eprintln!("request error: {error:#}"),
        }
    }

    Ok(())
}

pub fn status_payload(app: &App) -> Result<serde_json::Value> {
    status_payload_with_metadata(app, serde_json::to_value(app.check_metadata()?)?)
}

fn status_payload_with_metadata(
    app: &App,
    metadata: serde_json::Value,
) -> Result<serde_json::Value> {
    let app = app.with_latest_config()?;
    let place_root = if app.all_places {
        serde_json::Value::Null
    } else {
        serde_json::Value::String(slash(&app.place_root))
    };

    Ok(serde_json::json!({
        "ok": true,
        "cliVersion": CLI_VERSION,
        "protocolVersion": PROTOCOL_VERSION,
        "projectRoot": slash(&app.project_root),
        "placeRoot": place_root,
        "currentPlace": app.active_place.as_ref().map(|place| place.name.clone()),
        "allPlaces": app.all_places,
        "places": app.places.iter().map(|place| serde_json::json!({
            "name": place.name,
            "root": slash(app.project_root.join(&place.root)),
            "placeId": place.place_id,
        })).collect::<Vec<_>>(),
        "assetCount": app.scan_assets()?.len(),
        "metadata": metadata,
    }))
}

struct RuntimeState {
    metadata_dirty: Arc<AtomicBool>,
    metadata: Mutex<Option<serde_json::Value>>,
    _watcher: Option<RecommendedWatcher>,
}

impl RuntimeState {
    fn new(app: &App) -> Self {
        let dirty = Arc::new(AtomicBool::new(true));
        let watcher = create_watcher(app, Arc::clone(&dirty));
        Self {
            metadata_dirty: dirty,
            metadata: Mutex::new(None),
            _watcher: watcher,
        }
    }

    fn mark_dirty(&self) {
        self.metadata_dirty.store(true, Ordering::Relaxed);
    }

    fn metadata(&self, app: &App) -> Result<serde_json::Value> {
        let mut cached = self.metadata.lock().expect("metadata mutex poisoned");
        if self.metadata_dirty.swap(false, Ordering::Relaxed) || cached.is_none() {
            let app = app.with_latest_config()?;
            app.repair_runtime_metadata()?;
            *cached = Some(serde_json::to_value(app.check_metadata()?)?);
        }
        Ok(cached
            .clone()
            .unwrap_or_else(|| serde_json::json!({ "ok": true })))
    }
}

fn create_watcher(app: &App, dirty: Arc<AtomicBool>) -> Option<RecommendedWatcher> {
    let mut watcher = match recommended_watcher(move |result: notify::Result<notify::Event>| {
        if result.is_ok() {
            dirty.store(true, Ordering::Relaxed);
        }
    }) {
        Ok(watcher) => watcher,
        Err(error) => {
            eprintln!("metadata watcher unavailable: {error}");
            return None;
        }
    };

    let roots = watcher_roots(app);
    for root in roots {
        if let Err(error) = fs::create_dir_all(&root) {
            eprintln!(
                "metadata watcher could not create {}: {error}",
                root.display()
            );
            continue;
        }
        if let Err(error) = watcher.watch(&root, RecursiveMode::Recursive) {
            eprintln!(
                "metadata watcher could not watch {}: {error}",
                root.display()
            );
        }
    }

    Some(watcher)
}

fn watcher_roots(app: &App) -> Vec<PathBuf> {
    if app.all_places {
        return app
            .places
            .iter()
            .map(|place| app.project_root.join(&place.root))
            .collect();
    }

    vec![app.place_root.clone()]
}

fn print_metadata_preflight(metadata: &serde_json::Value) {
    if metadata
        .get("ok")
        .and_then(|value| value.as_bool())
        .unwrap_or(true)
    {
        println!("Metadata:     ok");
        return;
    }

    println!("Metadata:     needs repair");
    println!(
        "  missing: {}, orphan: {}, invalid: {}, changed: {}",
        metadata
            .get("missing")
            .and_then(|value| value.as_u64())
            .unwrap_or(0),
        metadata
            .get("orphan")
            .and_then(|value| value.as_u64())
            .unwrap_or(0),
        metadata
            .get("invalid")
            .and_then(|value| value.as_u64())
            .unwrap_or(0),
        metadata
            .get("changed")
            .and_then(|value| value.as_u64())
            .unwrap_or(0)
    );
    println!("  Run `refab repair --check` for details or `refab repair` to fix safe cases.");
}

fn handle_request(app: &App, state: &RuntimeState, mut request: Request) -> Result<bool> {
    let method = request.method().clone();
    let url = Url::parse(&format!("http://localhost{}", request.url()))?;
    let path = url.path().to_owned();
    let mut should_stop = false;

    let result = match (method, path.as_str()) {
        (Method::Get, "/status") => status_payload_with_metadata(app, state.metadata(app)?),
        (Method::Get, "/assets") => {
            let place_app = app_for_request_place(app, &url)?;
            let metadata = state.metadata(app)?;
            Ok(serde_json::json!({
                "ok": true,
                "metadata": metadata,
                "assets": place_app.scan_assets()?,
            }))
        }
        (Method::Get, "/assets/read") => handle_read_asset(app, &url),
        (Method::Post, "/assets/compare") => handle_compare_asset(app, &mut request),
        (Method::Post, "/assets/delete") => handle_delete_asset(app, state, &mut request),
        (Method::Post, "/assets/write") => handle_write_asset(app, state, &mut request),
        (Method::Post, "/assets/metadata/write") => handle_write_metadata(app, state, &mut request),
        (Method::Post, "/rescan") => {
            let place_app = app_for_request_place(app, &url)?;
            let metadata = state.metadata(app)?;
            Ok(serde_json::json!({
                "ok": true,
                "metadata": metadata,
                "assets": place_app.scan_assets()?,
            }))
        }
        (Method::Post, "/shutdown") => {
            should_stop = true;
            Ok(serde_json::json!({
                "ok": true,
                "message": "Refab stopped",
            }))
        }
        _ => Ok(serde_json::json!({
            "ok": false,
            "message": format!("Unknown route: {} {}", request.method(), url.path()),
        })),
    };

    match result {
        Ok(payload) => respond_json(request, 200, payload)?,
        Err(error) => respond_json(
            request,
            500,
            serde_json::json!({
                "ok": false,
                "message": error.to_string(),
            }),
        )?,
    };

    Ok(should_stop)
}

fn app_for_request_place(app: &App, url: &Url) -> Result<App> {
    let place = url
        .query_pairs()
        .find_map(|(key, value)| (key == "place").then(|| value.into_owned()));

    if let Some(place) = place {
        return app.for_place(&place);
    }

    Ok(app.clone())
}

fn handle_read_asset(app: &App, url: &Url) -> Result<serde_json::Value> {
    let source = url
        .query_pairs()
        .find_map(|(key, value)| (key == "path").then(|| value.into_owned()))
        .ok_or_else(|| anyhow!("path query parameter is required"))?;
    let absolute = app.asset_absolute_path(&source)?;
    if !absolute.exists() {
        return Ok(serde_json::json!({
            "ok": false,
            "message": format!("Asset not found: {source}"),
        }));
    }

    let bytes = fs::read(&absolute)?;
    let normalized_source = app.source_from_absolute_path(&absolute)?;
    let asset = app
        .scan_assets()?
        .into_iter()
        .find(|asset| asset.source == normalized_source);

    Ok(serde_json::json!({
        "ok": true,
        "asset": asset,
        "dataBase64": general_purpose::STANDARD.encode(bytes),
    }))
}

fn handle_compare_asset(app: &App, request: &mut Request) -> Result<serde_json::Value> {
    let mut body = String::new();
    request.as_reader().read_to_string(&mut body)?;
    let payload: CompareAssetRequest = serde_json::from_str(&body).context("invalid JSON")?;
    let absolute = app.asset_absolute_path(&payload.source)?;
    let incoming = general_purpose::STANDARD
        .decode(payload.data_base64)
        .context("invalid dataBase64")?;
    let incoming_hash = sha256_hex(&incoming);

    let status = if !absolute.exists() {
        AssetState::New
    } else {
        let local_hash = sha256_hex(&fs::read(&absolute)?);
        if local_hash == incoming_hash {
            AssetState::Clean
        } else {
            AssetState::Changed
        }
    };

    Ok(serde_json::json!({
        "ok": true,
        "source": payload.source,
        "hash": incoming_hash,
        "status": status,
    }))
}

fn handle_write_asset(
    app: &App,
    state: &RuntimeState,
    request: &mut Request,
) -> Result<serde_json::Value> {
    let mut body = String::new();
    request.as_reader().read_to_string(&mut body)?;
    let payload: WriteAssetRequest = serde_json::from_str(&body).context("invalid JSON")?;
    let absolute = app.asset_absolute_path(&payload.source)?;
    let bytes = general_purpose::STANDARD
        .decode(payload.data_base64)
        .context("invalid dataBase64")?;

    if let Some(parent) = absolute.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&absolute, &bytes)?;

    let mut moved_from = None;
    if let Some(previous_source) = payload.previous_source.as_deref() {
        let previous_absolute = app.asset_absolute_path(previous_source)?;
        if !same_intended_path(&previous_absolute, &absolute) {
            if !is_asset_file(&previous_absolute) {
                return Err(anyhow!("previous source is not an .rbxm or .rbxmx file"));
            }
            if previous_absolute.exists() {
                fs::remove_file(&previous_absolute)?;
            }
            delete_metadata(&previous_absolute)?;
            moved_from = Some(previous_source.to_owned());
        }
    }

    let source = app.source_from_absolute_path(&absolute)?;
    let relative = slash(normalize_asset_source_for_name(&source)?);
    let metadata = metadata_for_asset(
        &absolute,
        payload.class_name.as_deref(),
        payload.id.as_deref(),
    )?;
    write_metadata(&absolute, &metadata)?;
    state.mark_dirty();

    let entry = AssetSummary {
        id: metadata.id,
        name: payload.name.unwrap_or_else(|| asset_name(&relative)),
        source: source.clone(),
        target: payload.target.unwrap_or_else(|| infer_target(&relative)),
        class_name: metadata.class_name,
        hash: metadata.hash,
        has_metadata: true,
        size: bytes.len() as u64,
        status: AssetState::Clean,
    };

    Ok(serde_json::json!({
        "ok": true,
        "message": match moved_from {
            Some(previous) => format!("Moved {previous} to {source}"),
            None => format!("Wrote {source}"),
        },
        "asset": entry,
    }))
}

fn handle_delete_asset(
    app: &App,
    state: &RuntimeState,
    request: &mut Request,
) -> Result<serde_json::Value> {
    let mut body = String::new();
    request.as_reader().read_to_string(&mut body)?;
    let payload: DeleteAssetRequest = serde_json::from_str(&body).context("invalid JSON")?;
    let absolute = app.asset_absolute_path(&payload.source)?;

    if !is_asset_file(&absolute) {
        return Err(anyhow!("only .rbxm and .rbxmx files can be deleted"));
    }

    if absolute.exists() {
        fs::remove_file(&absolute)?;
    }
    delete_metadata(&absolute)?;
    state.mark_dirty();

    Ok(serde_json::json!({
        "ok": true,
        "message": format!("Deleted {}", payload.source),
    }))
}

fn handle_write_metadata(
    app: &App,
    state: &RuntimeState,
    request: &mut Request,
) -> Result<serde_json::Value> {
    let mut body = String::new();
    request.as_reader().read_to_string(&mut body)?;
    let payload: WriteMetadataRequest = serde_json::from_str(&body).context("invalid JSON")?;
    let absolute = app.asset_absolute_path(&payload.source)?;

    if !absolute.exists() {
        return Ok(serde_json::json!({
            "ok": false,
            "message": format!("Asset not found: {}", payload.source),
        }));
    }

    let metadata = metadata_for_asset(
        &absolute,
        payload.class_name.as_deref(),
        payload.id.as_deref(),
    )?;
    write_metadata(&absolute, &metadata)?;
    state.mark_dirty();
    let source = app.source_from_absolute_path(&absolute)?;
    let relative = slash(normalize_asset_source_for_name(&source)?);
    let size = fs::metadata(&absolute)?.len();
    let entry = AssetSummary {
        id: metadata.id,
        name: asset_name(&relative),
        source: source.clone(),
        target: infer_target(&relative),
        class_name: metadata.class_name,
        hash: metadata.hash,
        has_metadata: true,
        size,
        status: AssetState::Clean,
    };

    Ok(serde_json::json!({
        "ok": true,
        "message": format!("Wrote metadata for {source}"),
        "asset": entry,
    }))
}

fn normalize_asset_source_for_name(source: &str) -> Result<std::path::PathBuf> {
    crate::paths::normalize_asset_source(source)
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

fn respond_json(request: Request, status: u16, payload: serde_json::Value) -> Result<()> {
    let body = serde_json::to_string(&payload)?;
    let response = Response::from_string(body)
        .with_status_code(StatusCode(status))
        .with_header(Header::from_bytes("Content-Type", "application/json").unwrap());
    request
        .respond(response)
        .map_err(|error| anyhow!("{error}"))
}
