# ClipDeck v2.0.0 — Recursive folders (design)

## Intent
Old clips live in nested subfolders; new clips go to one folder. The user wants every clip
under an added folder — at any depth — to appear in the library, while ClipDeck stays as
fast and smooth as it is today. Game detection is a separate, later project.

## Goals
- Scan every subfolder of each library folder, any depth.
- Show all clips in the existing single grid, newest first, grouped by day. No folder UI, no filter.
- New/removed clips in any subfolder appear live (watcher).
- Rename, trash, edit, replace-original and playback work on clips in subfolders.
- Big first-time imports (thousands of clips) stay responsive.

## Non-goals
- Folder tree navigation, folder filter, game detection (next project).
- File types other than `.mp4`.

## Anti-goals
- Any access outside the user's added folders (path checks stay strict).
- A long blocking load screen, or janky scrolling with thousands of cards.
- Infinite loops through junctions/symlinks.

## Approaches
1. **Recursive scan in the existing pipeline (chosen).** Extend `scan_with`, the watcher,
   `in_folders` and the asset scope to descend; keep the probe index cache; parallelise
   probing of new files and stream partial results to the UI.
2. Folder-tree UI on top of recursion — rejected: user wants one date-sorted list.
3. Flatten by moving files into one folder — rejected: touches the user's files.

## Design
- **Scan** (`library.rs`): walk each folder recursively; skip hidden/system dirs and
  reparse points (symlinks/junctions); dedupe by path when added folders overlap
  (e.g. a folder and its own parent are both added). `ClipInfo.folder` stays the added
  root folder.
- **Probe speed**: probe unknown files in parallel (bounded worker count); cached files
  stay instant via the existing `path+size+mtime` index.
- **Progressive load**: during a long first scan, emit partial clip lists so the grid
  fills in progressively instead of waiting on one big result.
- **Watcher** (`watcher.rs`): `RecursiveMode::Recursive`.
- **Security** (`in_folders`): accept `.mp4` at any depth under a library folder; still
  reject `..`/`.` components, sibling prefixes (`C:\ClipsOther`) and outside paths.
- **Asset scope** (`allow_assets`): allow library folders recursively.
- **Edits**: output stays next to the source (already true).
- **Rendering**: off-screen cards skipped via `content-visibility: auto` with an intrinsic
  size, so thousands of cards scroll smoothly.
- **Version**: released as v2.0.0.

## Left to the builder (own calls)
- No depth limit; `.mp4` only; overlapping folders scanned once.
- Worker count for parallel probing and the partial-result batching cadence.
