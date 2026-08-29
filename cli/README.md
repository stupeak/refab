# Refab CLI

Rust CLI for Refab local asset sync.

Run from the repository root:

```powershell
cargo run --manifest-path cli/Cargo.toml -- run
```

Rojo place project files are expected at the repository root:

```powershell
rojo serve place1.project.json
```

Useful checks:

```powershell
cargo run --manifest-path cli/Cargo.toml -- install-plugin
cargo run --manifest-path cli/Cargo.toml -- r --no-plugin-check
cargo run --manifest-path cli/Cargo.toml -- places
cargo run --manifest-path cli/Cargo.toml -- status
cargo run --manifest-path cli/Cargo.toml -- scan
cargo run --manifest-path cli/Cargo.toml -- repair --check
cargo run --manifest-path cli/Cargo.toml -- repair
cargo run --manifest-path cli/Cargo.toml -- --version
cargo run --manifest-path cli/Cargo.toml -- stop
```

The CLI listens on:

```text
http://127.0.0.1:34874
```

It handles local asset operations:

- resolve `refab.toml` place config
- create `refab.toml` from existing project files when missing
- scan configured place folders
- read `.rbxm` bytes
- write `.rbxm` bytes
- write `.refab.json` sidecar metadata
- watch configured place folders for metadata changes while running

Content paths map files to Roblox:

```text
places/<Place>/<RobloxService>/<Folders>/<AssetName>.rbxm
```

Asset identity is stored in the matching sidecar:

```text
places/<Place>/<RobloxService>/<Folders>/<AssetName>.refab.json
```

`refab run` checks metadata on startup and repairs safe metadata cases while it
is running. `refab repair --check` reports missing, orphan, invalid, and changed
sidecars. `refab repair` fixes safe cases, including moved or renamed assets
with one matching orphan sidecar, and leaves unmatched orphans for the user to
review.

The Studio plugin owns Roblox Instance operations:

- selection
- `SerializationService:SerializeInstancesAsync`
- `SerializationService:DeserializeInstancesAsync`
- inserting Instances into the DataModel
