# Refab Agent Notes

Refab is a Roblox Studio content workflow tool. It moves serialized Roblox
content between Studio and local project folders so content can be tracked in
Git.

Refab is not a Rojo replacement. Do not assume one fixed project layout beyond
what `refab.toml` configures.

## Project Shape

- `plugin/`: Studio plugin UI and Studio-side serialization/apply logic.
- `cli/`: Rust CLI for local filesystem operations and plugin installation.
- `places/`: configured/example content roots containing `.rbxm` / `.rbxmx`
  assets.
- `src/`: normal Roblox source code, typically owned by Rojo.
- `docs/`, `README.md`, `CHANGELOG.md`, `.release-notes/`: docs and release
  material.

Do not serve `plugin/plugin.project.json` as a Rojo place. It builds the Studio
plugin artifact.

## Product Rules

- Main flows are `To Roblox` and `To Local`.
- `To Roblox`: local `.rbxm` / `.rbxmx` files update the open Studio place.
- `To Local`: selected Studio instances are serialized into local files.
- Clean/no-change items should stay out of the main change list.
- Changed files replace matching instances; new files insert new instances.
- Moved assets are detected by Refab metadata id when possible and shown as
  `Moved`. Do not split move into extra states.
- Place mapping comes from `refab.toml`; do not hard-code `assets/` or
  `places/<place>/content/` as the required product model.
- `refab run` checks local sidecar metadata on startup and watches configured
  place folders while running. Watcher events should mark diagnostics dirty;
  safe repairs should happen lazily from status/asset requests.

Studio metadata lives in one JSON attribute named `Refab`:

```json
{"v":2,"id":"...","path":"...","hash":"..."}
```

Local metadata lives next to each asset file as `<AssetName>.refab.json`:

```json
{"v":2,"id":"...","className":"Model","hash":"..."}
```

Read legacy `RefabAssetId`, `RefabSourcePath`, and `RefabLocalHash` only for
migration compatibility.

## Developing Features

Before editing, decide where the change belongs:

- Plugin UI or Studio behavior: `plugin/src`.
- CLI, filesystem, config, commands, install flow: `cli/src`.
- User docs: `README.md`.
- Developer/release docs: `docs/` or this file.
- Release summary: `.release-notes/` and `CHANGELOG.md`.
- Tests: `cli/tests` or scripts under `tests/`.

When changing UI, keep it compact and workflow-first. Avoid internal wording
like "helper". Use clear status color/badges, but do not add noisy repeated
text.

When changing CLI behavior, keep `refab`, `refab help`, and `refab --version`
useful. `refab run` and `refab r` are the normal local workflow commands.
`refab repair` fixes safe local sidecar metadata issues and reports orphan
sidecars without deleting them.

## Build And Test

For local Studio testing after plugin or CLI changes, run:

```powershell
.\scripts\dev.ps1
```

This stops any running Refab CLI, builds the Rust CLI, builds `Refab.rbxm`,
copies it into the local Roblox Studio Plugins folder, and starts the CLI again.

Use focused checks when the full dev reload is not needed:

```powershell
.\tests\plugin\build.ps1
.\tests\cli\test.ps1
.\tests\run-all.ps1
```

Do not say a plugin change is ready for Studio testing unless the current
`Refab.rbxm` was installed/copied into the Studio Plugins folder.

## Releases

When preparing a version, update the relevant version sources, release notes,
and changelog:

- `cli/Cargo.toml`
- `cli/Cargo.lock`
- `plugin/src/config/Settings.luau`
- `README.md`
- `.release-notes/vX.Y.Z.md`
- `CHANGELOG.md`

Release notes should be concise and user-facing. Avoid raw commit noise.
