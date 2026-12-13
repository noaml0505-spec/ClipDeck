# ClipDeck v2.0.0 — Game tags (design)

## Intent
The user wants to know which game each clip is from (or that it is not a game: desktop,
browser, Discord) and to browse the library by game. Their clips are mostly OBS replay-buffer
files named `Replay YYYY-MM-DD HH-MM-SS` in one folder, so names carry no game. ClipDeck is
usually closed while they play; they accept a light background mode **only if it costs
essentially no performance** while gaming. Speed and smoothness remain the app's core value.

## Goals
1. **Auto-tag new clips** with the foreground game at the moment the clip file appears,
   via a light background (tray) mode.
2. **Folder-name tagging**: a clip under a subfolder whose name matches a known game is tagged
   with that game.
3. **Manual tagging**: right-click → Game ▸ (existing games, "Not a game", "+ New game…",
   "Clear"); works on one clip or a multi-selection.
4. **Browse by game** in the library UI (see UI).

## Non-goals
- Image/ML recognition of old clips (possible later).
- Detecting games for clips recorded while ClipDeck was fully closed (they get folder/manual tags).
- Editing/renaming games globally (beyond what manual tagging gives).

## Anti-goals
- Any noticeable CPU/RAM/disk cost while gaming. Background mode does no thumbnails, no ffprobe,
  no rescans of the whole library, no polling.
- Folders that are not games becoming "games".
- Two ClipDeck processes running at once.
- Background mode breaking in-app updates.

## Approaches (background mode)
1. **Same app, window destroyed, Rust process stays in tray (CHOSEN).** Closing the window
   destroys the WebView; only the Rust process + tray icon remain. Tray click recreates the
   window. Target ≤ 30 MB RAM, ~0% CPU idle; measured before done. If measurement exceeds
   30 MB, fall back to approach 2 (a decision the builder raises, not takes).
2. Separate tiny watcher executable writing tags to a file — lightest (2–5 MB) but two processes
   to ship and update.
3. Hide the window (WebView alive) — rejected: 150–250 MB RAM.
User picked 1.

## Tag resolution (priority, highest first)
1. Manual tag (user's choice, including "Not a game").
2. Save-time detection (background mode or app open when the clip appeared).
3. Folder name: the clip's directory names under its library root, nearest first, compared
   case- and whitespace-insensitively against known games (installed Steam/Epic titles + every
   game already used as a tag). First match wins. Non-matching folders give nothing.
4. Otherwise **Untagged**.
Tags 1–2 are stored; 3 is computed at scan time (not stored) so it follows folder renames.

## Save-time detection
- Trigger: the watcher sees a new `.mp4` (create/rename-in). Immediately (before the stability
  wait) read the foreground window → process image path (Win32: GetForegroundWindow,
  GetWindowThreadProcessId, QueryFullProcessImageNameW). Record `(clip path, exe path, time)`.
- Name mapping, in order: Steam (libraryfolders.vdf → appmanifest_*.acf `name` + `installdir`;
  exe under `steamapps\common\<installdir>` → `name`), Epic (`%ProgramData%\Epic\
  EpicGamesLauncher\Data\Manifests\*.item` → `DisplayName` by `InstallLocation`), else the exe's
  version-info FileDescription / ProductName, else the exe file stem.
- "Not a game" list: explorer.exe, common browsers (chrome, msedge, firefox, opera, brave),
  Discord, OBS, ClipDeck itself, the desktop/shell. Stored as "Not a game".
- Steam/Epic manifests are read lazily, cached in memory, refreshed at most once per hour.
- Cost: one syscall batch per new clip; nothing else runs in the background.

### Which file events count (builder-check answers — my calls)
- Detect only on **create** of a new `.mp4` (not rename-in / move-in), and ignore files ClipDeck
  itself writes (edit outputs, `.clipdeck-tmp` replace, renames): ClipDeck registers its own
  output paths for a short window and the detector skips them. Edit/replace/rename tags follow
  the Storage rules below instead.
- If the foreground process is **explorer.exe or ClipDeck**, store **nothing** (a copy/paste in
  Explorer must not block folder tagging; an OBS desktop clip then falls to folder/Untagged and
  can be tagged manually). Browsers, Discord and OBS store "Not a game".
- If the exe path can't be read (e.g. anti-cheat-protected process), fall back to the
  foreground window title, matched against known game names (same normalisation as folders);
  if no match, use the window title as the name; if there is no title, store nothing.
- **One game, one name**: all game names (Steam/Epic, FileDescription, exe stem, window title,
  manual, folder) are compared case- and whitespace-insensitively; equal names merge into one
  chip/group. Display name = the Steam/Epic name if known, else the first one seen.

## Background (tray) mode
- Closing the main window destroys it; the process keeps running with a tray icon
  (menu: Open ClipDeck, Quit). Clicking the icon reopens the window (≈1 s).
- While windowless: the watcher stays on, only to record save-time detections; no library
  rescans, thumbnails, probes or emits. On window reopen, the normal refresh runs.
- Single instance: launching ClipDeck while the tray process runs focuses/reopens the window
  instead of starting a second process.
- Settings: "Keep running in the background when closed" (default ON, since the user wants it)
  and "Start with Windows" (default OFF; starts minimized to tray).
- Updates: the in-app updater must fully exit the tray process before installing.
- Measure idle RAM/CPU of the windowless process and report it.

## Storage
- `%APPDATA%\ClipDeck\games.json`: `{ "version": 1, "tags": { "<lowercased path>":
  { "game": "<name>" | null, "source": "manual" | "detected" } } }` where `null` = Not a game.
- Rename moves the tag with the clip (like favorites); delete removes it; edit "save as new"
  copies the source clip's tag; "replace original" keeps it.
- Renames/moves done outside ClipDeck (Explorer): when a path lookup misses, fall back to
  matching an orphaned tag by **file name + size** and re-key it to the new path (my call; keeps
  tags across Explorer moves without a heavier identity scheme). Orphans with no matching file
  are pruned after a full scan.
- `ClipInfo` gains `game: Option<String>` (display name, or "Not a game") and
  `game_source: "manual" | "detected" | "folder" | "none"`.

## UI
- **Game chips row** under the top bar: "All games N", one chip per game with counts (most clips
  first), then "Not a game" and "Untagged". One click filters; combines with search and
  Favorites. When chips overflow one line, the rest move into a "More ▾" dropdown at the row end.
- **Group by: Day / Game** toggle next to All/Favorites. Game mode: one section per game
  (most clips first), newest clips first inside; Untagged and Not a game last.
- **Game badge** on each card's thumbnail (small pill, bottom-left).
- **Right-click → Game ▸** submenu: existing games (✓ on current), Not a game, + New game…
  (text dialog), Clear (back to automatic).
- **Multi-select**: Ctrl+click toggles a card, Shift+click selects a range; right-click on a
  selected card applies Game ▸ to all selected. Esc clears selection.
  Ctrl/Shift+click selects instead of opening the player (plain click still opens). With 2+
  clips selected, the context menu shows only **Game ▸**, **Add to favorites** and
  **Delete… (N clips)**; Open/Rename/Copy/Edit apply to single clips only (my call).
- Style follows the existing Liquid Glass look and motion conventions.

## Constraints
- Windows only. New crates allowed where needed (Win32 bindings, single-instance, tray features)
  — keep them few and small.
- Must keep v2.0.0 recursive-folder behavior and performance (thousands of clips).
- Do not release or push; v2.0.0 ships later on the user's say-so.

## Left to the builder (my calls)
- Exact crates; vdf parsing approach; chip/badge styling details within the existing design.
- Multi-select keyboard details beyond Ctrl/Shift/Esc.
