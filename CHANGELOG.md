# Changelog

## v1.2.1

- Fixed runtime metadata repair so deleting a local `.rbxm` also removes its
  leftover `.refab.json` sidecar when there is no matching move or rename.
- Fixed `refab.toml` handling so existing config files are only read, never
  auto-rewritten. Refab only creates `refab.toml` when the file does not exist.
- Added `Deleted` as a sync state so local deletions can remove matching managed
  Roblox Instances, and full-place To Local sync can remove matching local files.
- Added a `Sync All` action in To Local to scan supported place roots without
  relying on the current Explorer selection.

## v1.2.0

- Switched Refab identity tracking to lightweight JSON metadata on both sides:
  local `.refab.json` sidecars and one Studio `Refab` JSON attribute.
- Added `Moved` as a first-class sync state so renamed or moved content can keep
  the same Refab id when metadata matches safely.
- Added `refab.toml` multi-place config and simplified project layout so Rojo
  project files can stay at the repo root while Refab content lives directly
  under configured place folders.
- Simplified `refab run`: it now loads the whole configured project, creates
  `refab.toml` when possible, checks the installed Studio plugin, and supports
  the short alias `refab r`.
- Added CLI inspection and maintenance commands: `refab places`, `refab status`,
  `refab scan`, `refab repair`, and `refab repair --check`.
- `refab run` now checks metadata on startup, watches configured place folders,
  and repairs safe sidecar issues after local file moves or renames.
- Added optional `place_id` binding so the plugin can match the open Studio
  place to the right local place and warn on mismatches.
- Refined the plugin UI with compact To Roblox / To Local views, clearer place
  selection, cleaner asset tree rows, and better status colors.
- `To Local` moved assets now write the new file and remove the old file through
  one CLI write operation.
- `refab install-plugin` now writes a local `Refab.version` marker so future
  `refab run` calls can detect when the installed plugin should be upgraded.

## v1.1.2

- Fixed `To Roblox` showing already-applied local assets as changed after
  applying them to the place.
- Refab now records the applied local file hash on the target Instance so the
  asset tree can avoid false changed states caused by plugin metadata.

## v1.1.1

- Added `refab install-plugin` to install or update `Refab.rbxm` in the local
  Roblox Studio Plugins folder.
- Updated installation docs around the Rokit-first workflow.

## v1.1.0

- Added cleaner `To Roblox` and `To Local` tree views.
- Improved new and changed asset indicators.
- Added clearer CLI commands for `run`, `stop`, `status`, `scan`, and version.
- Improved connection messages when the local CLI is unavailable.
- Expanded supported Roblox asset roots.
