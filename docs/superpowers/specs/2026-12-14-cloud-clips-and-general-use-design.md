# ClipDeck v2.1.0 — Cloud clips, general wording, month grouping (design)

## Intent
The user keeps clips in OneDrive to save disk space. Today ClipDeck downloads every
cloud-only clip the moment it is added, because it reads each new file with ffprobe (length,
audio tracks) and ffmpeg (first-frame thumbnail). The user wants cloud-only clips to show in
the library with a thumbnail and no download, download only when played (with a download
animation), and go back to the cloud a few minutes later in the background, quietly.

ClipDeck should also suit people who just want to watch and edit their videos, not only
gamers: same design, neutral wording. And the library gets a third grouping: by month.

## Goals
1. **Cloud clips**
   - A cloud-only clip (OneDrive "online-only", or any Windows cloud-files placeholder) is
     listed without being downloaded: no ffprobe, no ffmpeg, no read of its data.
   - Its card shows the thumbnail Windows itself shows in Explorer (supplied by the cloud
     provider without downloading), plus a small cloud badge.
   - Opening it shows a download progress ring on the card; when done, the player opens on
     its own. Closing the player or pressing Esc during the download cancels it.
   - 10 minutes after the player stops showing that clip, ClipDeck returns the file to the
     cloud in the background (same effect as Explorer's "Free up space").
   - Only files ClipDeck itself downloaded are returned. Files the user marked "Always keep
     on this device", and files that were already local, are never touched.
   - The pending list survives a restart: files ClipDeck downloaded and has not yet freed
     are freed on the next launch (after the same 10-minute rule).
   - Edit/trim of a cloud-only clip downloads it first (same flow), then edits.
2. **General wording** (design unchanged, words only)
   - Grouping control: **Day / Month / App**.
   - Chips: "All apps" instead of "All games"; "New game" → "New app"; "Not a game" →
     "No app"; any other "game" in visible UI text → "app".
   - Welcome: "your video clips" wording, no mention of OBS or replays.
   - Background section explains: in the tray ClipDeck notes which app each new clip was
     recorded in.
   - App/package description: drop "OBS replay".
3. **Tray default** — the existing "Keep running in the background when closed" switch stays.
   New installs default to **off**; existing users keep the value in their settings file.
4. **Month grouping** — third segment, sections labelled "December 2026" (year always
   shown), newest first, same restack motion as Day ↔ Game today.

## Non-goals
- Cloud providers other than those using Windows cloud files (Google Drive's streaming
  drive letter, network shares): they behave as today.
- Showing cloud clips' audio-track count before first download.
- Renaming internal code identifiers (`game`, `games.json`, `GameSource`): only visible text.
- Any change to colours, layout, spacing or motion other than the new third segment.

## Anti-goals
- Listing a cloud folder triggers downloads (the thing we are fixing).
- Freeing a file the user wants kept locally, or one that is open/playing.
- Background work that causes stutter: freeing runs on a low-priority thread, one file at a
  time, at most once a minute.
- Data loss: freeing never deletes or rewrites content; it only asks the provider to drop
  the local copy, which the provider refuses if the file is not in sync.

## Approaches
1. **Windows shell + cloud-file attributes (chosen).** Detect placeholders by file
   attributes; get thumbnails from the Windows shell (`IShellItemImageFactory`, thumbnail
   only), which asks the cloud provider; hydrate by reading the file sequentially ourselves
   (real progress); free by setting the *unpinned* attribute, which OneDrive honours like
   "Free up space". Works for any Windows cloud provider, no account or network code.
2. **OneDrive web API (Microsoft Graph).** Thumbnails and metadata from the cloud. Rejected:
   needs sign-in, network code and secrets; heavy for a local viewer.
3. **Copy to a local cache and play the copy.** Rejected: doubles storage while playing,
   and the OneDrive file still hydrates if anything else reads it.

## Design

### Detecting cloud-only files (`library.rs`)
- A file is *cloud-only* when its attributes include `RECALL_ON_DATA_ACCESS` (0x400000) or
  `OFFLINE` (0x1000). Computed per scan from metadata (not cached), so a clip flips between
  local and cloud as it is downloaded and freed.
- `ClipInfo` gains `cloud: bool`.
- For a cloud-only file the scan never probes. If the probe index already has its key
  (it was downloaded before), the cached probe is used. Otherwise the clip is listed with
  `duration` from the shell property `System.Media.Duration` when Windows has it without
  downloading (fast-properties only), else 0 (card shows no length), `audio_tracks: 0`,
  `has_video: true`.
- Verify early: whether `collect_mp4s`' reparse-point skip (0x400) hides OneDrive
  subfolders. If OneDrive directories expose the reparse attribute, cloud-file reparse
  points (tag `IO_REPARSE_TAG_CLOUD*`) must be walked, while real junctions/symlinks stay
  skipped.

### Thumbnails (`thumbs.rs`)
- Cloud-only clips: `IShellItemImageFactory::GetImage` at 480 px with thumbnail-only
  flags (never the icon fallback, never a download). The bitmap is written to the same
  `<key>.webp` cache path (via a temporary BMP converted by ffmpeg, which reads only the
  local BMP). No thumbnail available → card keeps today's placeholder.
- Local clips: unchanged (ffmpeg first frame). The cache key does not change on
  download/free (mtime and size are unchanged), so a clip keeps its thumbnail.
- Uses the `windows` crate (COM, Shell, GDI features) alongside `windows-sys`.

### Downloading on open (new `cloud.rs` + commands)
- Command `hydrate(path)`: path must be inside the library folders (`in_folders`). Opens
  the file and reads it start to end in 4 MiB chunks on a background thread, emitting
  `hydrate-progress {path, done, total}` events (throttled, ~10/s). Cancellable via
  `cancel_hydrate(path)`. On success: probe the file, store the probe in the index, record
  the path in the *freed-later* list, emit `hydrate-done {path, clip}` with the updated
  `ClipInfo` (real duration and audio tracks). On failure: `hydrate-failed {path, error}`,
  the card shows the existing error feedback.
- Frontend: opening a `cloud` clip starts `hydrate`; the card shows a progress ring and the
  player opens when `hydrate-done` arrives. Next/previous in the player onto a cloud clip
  runs the same flow inside the player (spinner/progress in place of the video).

### Returning to the cloud (`cloud.rs`)
- *Freed-later* list persisted as `%LOCALAPPDATA%\ClipDeck\hydrated.json`:
  `{path, size, modifiedMs, lastUsedMs}`.
- The frontend reports `clip_in_use(path)` / `clip_released(path)` when the player shows /
  stops showing a clip (and while editing). `lastUsedMs` updates on release.
- A low-priority background thread wakes every 60 s; for each entry not in use, released
  ≥ 10 min ago, still the same size/mtime, not pinned (`PINNED` 0x80000 unset) and not
  already cloud-only: set `UNPINNED` (0x100000) via `SetFileAttributesW`, then drop the
  entry. If the file is gone or changed, drop the entry without touching it.
- Before freeing, the audio-track cache for that clip (if any) stays — it is ClipDeck's own
  cache, not the user's file.

### Wording and tray default
- Visible strings in `+page.svelte`, `GameChips.svelte`, `SettingsPanel.svelte`,
  `Welcome.svelte`, `ContextMenu.svelte`, `PlayerOverlay.svelte`, tray menu labels and
  `Cargo.toml`/`tauri.conf.json` descriptions, per Goal 2.
- `Settings::default().keep_running_in_background = false`. Settings files that already
  contain the field keep it.

### Month grouping
- `groupBy: 'day' | 'month' | 'game'`, persisted under the existing localStorage key.
- `monthLabel(ms)` in `format.ts` → "December 2026".
- The segmented control grows to three segments; the sliding "liquid" highlight moves
  between three positions instead of two. Same restack animation.

## Left to the builder
- Exact progress-ring look on the card (reuse existing accent colour and motion tokens).
- Exact BMP → WebP conversion path, and the shell call's COM threading.
- Test seams for attribute checks (fake attribute source) so cloud logic is unit-tested
  without OneDrive.
