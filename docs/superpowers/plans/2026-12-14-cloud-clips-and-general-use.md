# Cloud clips, general wording, month grouping — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** List OneDrive cloud-only clips without downloading them, download on play with progress and free them 10 minutes later; neutral (non-gaming) wording with the tray off by default for new installs; a Month grouping.

**Architecture:** Rust backend detects cloud placeholders by file attributes and skips ffprobe/ffmpeg for them; thumbnails come from the Windows shell; a new `cloud.rs` hydrates by sequential read (progress events) and a low-priority worker sets the *unpinned* attribute on files ClipDeck downloaded. Svelte frontend adds a download ring and the third grouping segment.

**Tech Stack:** Tauri 2, Rust 2024 (`windows-sys` 0.61 + new `windows` 0.61 crate), SvelteKit 5 (runes), Vitest, `cargo test`.

**Spec:** `docs/superpowers/specs/2026-12-14-cloud-clips-and-general-use-design.md`

## Global Constraints
- Visual design unchanged except the third segment; reuse existing CSS tokens (`--accent`, `--dur`, `--ease-*`) and reduced-motion guards.
- Visible text only: no renaming of `game`, `GameSource`, `games.json`, `groupBy === 'game'` value, localStorage keys.
- Attributes: cloud-only = `0x400000` (RECALL_ON_DATA_ACCESS) or `0x1000` (OFFLINE); `PINNED` = `0x80000`; `UNPINNED` = `0x100000`.
- Free delay: 10 minutes after release; worker tick 60 s; one file per tick.
- Hydrate read chunk 4 MiB; progress events at most ~10/s.
- Every new command that takes a path checks `library::in_folders` first (same as `rename_clip`).
- Never read data of a cloud-only file outside `hydrate` (no ffprobe, no ffmpeg, no `File::open` + read).
- Commit after each task; messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus
1. **Pinned file** ("Always keep on this device") that ClipDeck downloaded is never freed — Task 6 `eligible_rejects_pinned`.
2. **File edited/replaced while in the freed-later list** (size or mtime changed, e.g. trim with replace) is dropped from the list, not freed — Task 6 `eligible_rejects_changed_file`.
3. **App closed during a download, or right after playing** — list persists, freed on next launch; partial download is just a partially hydrated file OneDrive handles — Task 5 `list_roundtrips_through_disk`.
4. **Cloud clip opened again before 10 minutes** — in-use clips are never freed and the timer restarts on release — Task 6 `eligible_rejects_in_use` / `eligible_waits_ten_minutes_after_release`.
5. **Freed clip rescanned** keeps duration/audio tracks from the probe index and shows `cloud: true` — Task 3 `cloud_clip_uses_cached_probe_without_probing`.

---

### Task 1: Month grouping

**Files:**
- Modify: `src/lib/format.ts`, `src/lib/format.test.ts`, `src/lib/components/Library.svelte`, `src/routes/+page.svelte`

**Interfaces:**
- Produces: `monthLabel(ms: number): string`; `groupBy: 'day' | 'month' | 'game'`.

- [ ] **Step 1: Failing test** in `format.test.ts`:
```ts
test('monthLabel names month and year', () => {
  expect(monthLabel(new Date(2026, 11, 14).getTime())).toBe('December 2026');
  expect(monthLabel(new Date(2025, 0, 1).getTime())).toBe('January 2025');
});
```
- [ ] **Step 2:** `npx vitest run src/lib/format.test.ts` → FAIL (`monthLabel` not exported).
- [ ] **Step 3:** Implement `monthLabel` with `toLocaleDateString('en-US', { month: 'long', year: 'numeric' })`.
- [ ] **Step 4:** Library groups: `groupBy === 'month'` groups consecutive clips by `monthLabel` exactly like the day branch (key `month:<label>`). Widen the prop type.
- [ ] **Step 5:** `+page.svelte`: state reads `'day' | 'month' | 'game'` from `clipdeck.groupBy` (unknown → `'day'`). Segment order **Day, Month, App** (App label comes in Task 2; keep `Game` text for now). Month button uses a calendar-grid glyph distinct from Day (e.g. calendar with 3×2 dots). The `liquid` action and `.seg-thumb` move to one of three positions: replace boolean `right` with a position index 0/1/2 (`translate: calc(var(--i) * 100%)` on a thumb one third wide). Restack motion triggers on any groupBy change (already keyed on `groupBy`).
- [ ] **Step 6:** `npx vitest run && npm run check` → all pass, 0 errors.
- [ ] **Step 7:** Commit `feat: group clips by month`.

### Task 2: General wording and tray default

**Files:**
- Modify: `src/routes/+page.svelte`, `src/lib/components/GameChips.svelte`, `src/lib/components/SettingsPanel.svelte`, `src/lib/components/Welcome.svelte`, `src/lib/components/ContextMenu.svelte` (only if it holds copy), `src/lib/components/PlayerOverlay.svelte` (only if it holds "game" copy), `src/lib/games.ts` (display label of `NOT_A_GAME` group only), `src-tauri/src/settings.rs`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`

- [ ] **Step 1: Failing Rust test** in `settings.rs`:
```rust
#[test]
fn new_install_does_not_keep_running_in_background() {
    assert!(!Settings::default().keep_running_in_background);
}
#[test]
fn existing_file_keeps_its_background_choice() {
    let s: Settings = serde_json::from_str(r#"{"folders":[],"keepRunningInBackground":true}"#).unwrap();
    assert!(s.keep_running_in_background);
}
```
- [ ] **Step 2:** `cargo test --manifest-path src-tauri/Cargo.toml settings` → first FAILS.
- [ ] **Step 3:** Default `keep_running_in_background: false`; frontend initial `background = $state(false)`. Run → PASS.
- [ ] **Step 4: Copy (exact):**
  - Segment: label `App`, title `Group by app`; gamepad glyph → app-window glyph (rounded rect with a title bar line and two dots), same 24-unit stroke style. Day title stays; Month title `Group by month`.
  - Chips: `All apps`; chip group `aria-label="App"`.
  - Context menu: submenu `App`, `New app…`; dialog title `New app`, message `Tag "<name>" with a new app.` / `Tag N clips with a new app.`; any "Not a game" label → `No app`; "Untagged" stays.
  - Settings hint: `In the background ClipDeck sits in the tray and notes which app each new clip was recorded in.`
  - Welcome lead: `A fast, lightweight library and player for your video clips.`; step: `Choose the folder where your clips are saved. ClipDeck watches it, so new clips show up on their own.`
  - Empty library: `No clips in these folders yet. New clips show up here automatically.`
  - `tauri.conf.json` shortDescription `Browse, trim and share your video clips`; longDescription `A fast, lightweight library and player for your video clips, with per-track audio, trimming and audio export.`; `Cargo.toml` description `Fast local viewer for video clips`.
  - Then `grep -rniE "game|obs|replay" src --include=*.svelte` and fix any remaining visible text the same way (code identifiers stay).
- [ ] **Step 5:** `npx vitest run && npm run check && cargo test --manifest-path src-tauri/Cargo.toml` → pass (update any test asserting old copy).
- [ ] **Step 6:** Commit `feat: general wording, tray off by default for new installs`.

### Task 3: Detect cloud-only clips in the scan

**Files:**
- Modify: `src-tauri/src/library.rs`, `src/lib/api.ts`

**Interfaces:**
- Produces: `ClipInfo.cloud: bool` (serde `#[serde(default)]`, TS `cloud: boolean`); `pub fn is_cloud_only(attrs: u32) -> bool`; `pub fn file_attrs(meta: &Metadata) -> u32` (0 off Windows); `scan_with` gains a `cloud_info: impl Fn(&Path) -> ProbeInfo + Sync` parameter used for cloud files the index doesn't know (production: Task 4's `shell::cloud_probe`; until then `|_| ProbeInfo { duration: 0.0, audio_tracks: 0, has_video: true }`), and an `attrs: impl Fn(&Metadata) -> u32` seam (production `file_attrs`).

- [ ] **Step 1: Failing tests** (fake attrs return `0x400000` for names starting `cloud`):
  - `is_cloud_only_matches_recall_and_offline`: `0x400000`→true, `0x1000`→true, `0x80000`→false, `0`→false.
  - `cloud_clip_is_listed_without_probing`: dir with `cloud1.mp4`, `local.mp4`; probe closure panics for `cloud1`; result has both, `cloud1.cloud == true`, `duration == 0.0`, `local.cloud == false`.
  - `cloud_clip_uses_cached_probe_without_probing`: pre-seed index with `cloud1`'s key → `ProbeInfo{duration: 42.0, audio_tracks: 3, ..}`; result has 42.0 / 3 and `cloud == true`; probe never called.
  - `cloud_info_is_not_cached`: after a scan, the index has no entry for `cloud1` (so a real probe happens after download).
- [ ] **Step 2:** `cargo test ... library` → FAIL.
- [ ] **Step 3:** Implement: in `scan_with`, for an unknown file whose attrs are cloud-only, push `clip_info(.., cloud_info(&path))` directly (no `probe_once`, no index insert); set `cloud` for every clip from its attrs. `scan()` passes `file_attrs` and the placeholder `cloud_info`.
- [ ] **Step 4: Reparse-point check.** Add `skip_dir_attrs` test `cloud_placeholder_dirs_are_walked`: attrs `0x400 | 0x400000` (reparse + recall) → not skipped; `0x400` alone → skipped; hidden `0x2` → skipped. Implement: skip reparse only when no cloud bit (`0x400000 | 0x40000 RECALL_ON_OPEN | 0x1000`) is set. Run → PASS.
- [ ] **Step 5:** `thumbs.rs`: `ThumbQueue` must not run ffmpeg on `clip.cloud` clips — for now skip them (Task 4 adds the shell path). Test `queue_skips_cloud_clips_without_shell`: enqueue a cloud clip pointing at a non-video file, assert no `on_ready` and no output file.
- [ ] **Step 6:** `cargo test` all + `npm run check` → pass. Commit `feat: list cloud-only clips without downloading them`.

### Task 4: Shell thumbnails and duration for cloud clips

**Files:**
- Create: `src-tauri/src/shell.rs`
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/thumbs.rs`, `src-tauri/src/library.rs` (production `cloud_info`), `src-tauri/src/lib.rs` (`pub mod shell;`)

**Interfaces:**
- Produces: `shell::thumbnail_bmp(path: &Path, size: i32, out_bmp: &Path) -> Result<(), String>`; `shell::cloud_probe(path: &Path) -> ProbeInfo`; `thumbs::generate_from_image(src_image: &Path, out: &Path) -> Result<(), String>` (ffmpeg converts a local image to the same 480-wide WebP).

- [ ] **Step 1:** Add `[target.'cfg(windows)'.dependencies] windows = { version = "0.61", features = ["Win32_Foundation", "Win32_System_Com", "Win32_UI_Shell", "Win32_UI_Shell_PropertiesSystem", "Win32_Graphics_Gdi"] }`. `cargo build` → OK.
- [ ] **Step 2:** `thumbnail_bmp`: `CoInitializeEx(COINIT_APARTMENTTHREADED)` (ignore already-initialised), `SHCreateItemFromParsingName` → `IShellItemImageFactory::GetImage(SIZE{size,size}, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK)`; `GetObjectW` + `GetDIBits` (32-bit, top-down via negative height) → write a BMP (BITMAPFILEHEADER + BITMAPINFOHEADER + pixels) to `out_bmp`; `DeleteObject` the HBITMAP. Error if no bitmap.
- [ ] **Step 3:** `cloud_probe`: `SHCreateItemFromParsingName` → `IShellItem2::GetPropertyStore(GPS_FASTPROPERTIESONLY)` → `PKEY_Media_Duration` (100-ns units → seconds); any failure → 0.0. `audio_tracks: 0`, `has_video: true`. Wire it as production `cloud_info` in `library::scan`.
- [ ] **Step 4: Tests (Windows, local temp files — not cloud):** `generate_from_image_writes_480_wide_webp` (write a tiny BMP by hand, convert, ffprobe width == 480); `cloud_probe_on_missing_file_is_zero`.
- [ ] **Step 5:** ThumbQueue: for `clip.cloud`, `thumbnail_bmp(path, 480, <key>.bmp.tmp)` → `generate_from_image` → remove the BMP; on failure no thumbnail. Local clips unchanged. Update Task 3's skip test to `queue_uses_shell_for_cloud_clips` with an injectable cloud generator (constructor arg `cloud_gen: Box<dyn Fn(&Path,&Path)->Result<(),String> + Send + Sync>`), asserting it is called for the cloud clip and ffmpeg path is not.
- [ ] **Step 6:** `cargo test` → pass. Commit `feat: cloud clip thumbnails and length from Windows`.

### Task 5: Download on demand (`hydrate`) and the freed-later list

**Files:**
- Create: `src-tauri/src/cloud.rs`
- Modify: `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs` (register commands, state), `src/lib/api.ts`

**Interfaces:**
- Produces (Rust):
  - `pub struct Entry { path: String, size: u64, modified_ms: i64, last_used_ms: i64 }` (serde camelCase); `pub struct Hydrated { entries: Vec<Entry> }` with `load(path) -> Hydrated`, `save(&self, path) -> io::Result<()>` (atomic tmp+rename), `upsert(Entry)`, `remove(path)`. File: `cache_dir/hydrated.json`.
  - `pub fn read_through(path: &Path, cancel: &AtomicBool, on_progress: impl FnMut(u64, u64)) -> Result<(), String>` — reads in 4 MiB chunks, calls `on_progress(done, total)`, returns `Err("cancelled")` when `cancel` set.
  - Commands: `hydrate(path) -> Result<ClipInfo, String>`, `cancel_hydrate(path)`. Events: `hydrate-progress {path, done, total}`.
- Produces (TS): `hydrate(path): Promise<ClipInfo>`, `cancelHydrate(path)`, `onHydrateProgress(cb)`, `ClipInfo.cloud`.

- [ ] **Step 1: Failing tests** in `cloud.rs`:
  - `read_through_reports_progress_to_total`: 9 MiB temp file → last progress `(9 MiB, 9 MiB)`, ≥3 calls.
  - `read_through_stops_when_cancelled`: cancel set inside the first progress callback → `Err("cancelled")`.
  - `list_roundtrips_through_disk`: upsert two, save, load → same entries; upsert same path updates instead of duplicating.
  - `missing_list_loads_empty`.
- [ ] **Step 2:** `cargo test cloud` → FAIL. **Step 3:** implement → PASS.
- [ ] **Step 4:** `hydrate` command: `in_folders` check; register a cancel flag in `AppState.hydrating: Mutex<HashMap<String, Arc<AtomicBool>>>` (second call for the same path → error `already downloading`); `read_through` on a blocking thread emitting throttled `hydrate-progress` (≥100 ms apart, plus the final one); then `probe` the file, insert the probe into the index under the clip's key and save `index.json`; record `Entry` (with `last_used_ms = now`) in `AppState.hydrated` and save; build the `ClipInfo` (`cloud: false`, game resolved like a scan) and return it. Only record an entry if the file was cloud-only when `hydrate` started (attrs checked first; already local → just return the clip).
- [ ] **Step 5:** `cargo test && npm run check` → pass. Commit `feat: download cloud clips on demand with progress`.

### Task 6: Return downloaded clips to the cloud

**Files:**
- Modify: `src-tauri/src/cloud.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src/lib/api.ts`

**Interfaces:**
- Produces: `pub fn eligible(e: &Entry, now_ms: i64, in_use: bool, current: Option<(u64, i64, u32)>) -> Verdict` where `current` = (size, mtime, attrs) or `None` if the file is gone; `enum Verdict { Wait, Free, Drop }`. `pub fn free(path: &Path) -> io::Result<()>` sets `UNPINNED` and clears `PINNED` via `SetFileAttributesW` (keeping other attributes). Commands `clip_in_use(path)`, `clip_released(path)`; TS `clipInUse`, `clipReleased`.

- [ ] **Step 1: Failing tests** for `eligible`:
  - `eligible_waits_ten_minutes_after_release`: released 9 min ago → `Wait`; 10 min → `Free`.
  - `eligible_rejects_in_use` → `Wait`.
  - `eligible_rejects_pinned`: attrs `0x80000` → `Drop`.
  - `eligible_rejects_changed_file`: size or mtime differs → `Drop`.
  - `eligible_drops_missing_or_already_cloud`: `None` → `Drop`; attrs `0x400000` → `Drop`.
- [ ] **Step 2:** FAIL → implement → PASS.
- [ ] **Step 3:** Worker thread started in `setup`: every 60 s, lowest thread priority (`SetThreadPriority(THREAD_PRIORITY_LOWEST)`), takes the first entry whose verdict is `Free` or `Drop`; `Free` → `free(path)`; both → remove entry and save list. Errors from `free` → keep entry, retry next tick (at most once a minute). `in_use` = set in `AppState` maintained by `clip_in_use`/`clip_released` (`released` sets `last_used_ms = now` on that entry).
- [ ] **Step 4:** `free` test `free_sets_unpinned_and_clears_pinned` on a normal temp file (attribute round-trip readable with `file_attributes()`; harmless on non-cloud files).
- [ ] **Step 5:** `cargo test` → pass. Commit `feat: return downloaded clips to the cloud after 10 minutes`.

### Task 7: Frontend download flow

**Files:**
- Modify: `src/routes/+page.svelte`, `src/lib/components/ClipCard.svelte`, `src/lib/components/PlayerOverlay.svelte`, `src/lib/components/Library.svelte` (pass-through), `src/lib/api.ts`
- Create: `src/lib/downloads.ts`, `src/lib/downloads.test.ts`

**Interfaces:**
- Produces: `downloads.ts` — pure helpers `ratio(done, total): number` (0..1, total 0 → 0) and `patchClip(clips: ClipInfo[], updated: ClipInfo): ClipInfo[]` (replace by path, keep order).

- [ ] **Step 1: Failing tests**: `ratio(5, 10) === 0.5`, `ratio(0, 0) === 0`; `patchClip` replaces matching path, leaves others identical (same references), no-op when path absent.
- [ ] **Step 2:** FAIL → implement → PASS.
- [ ] **Step 3: Card.** `ClipCard` prop `download?: number | null`. Cloud clips show a small cloud glyph badge in the thumbnail corner (same size/placement family as the existing duration chip). While `download != null`, a circular progress ring (SVG stroke-dashoffset, `--accent`) over the thumbnail centre; reduced-motion: no spin, just the ring fill.
- [ ] **Step 4: Open flow** (`+page.svelte`): `downloads = $state(new Map<string, number>())`, fed by `onHydrateProgress`. `clickCard` plain click on a `cloud` clip → if already downloading, ignore; else `hydrate(path)` → on success `clips = patchClip(clips, c)` and open the player from that card; on error show the existing error feedback and clear the ring. Esc while a card download runs → `cancelHydrate`.
- [ ] **Step 5: Player.** When the player's current clip is `cloud` (navigation onto it), the page starts `hydrate`; `PlayerOverlay` prop `download: number | null` shows the thumbnail with the same ring instead of the video until done, then the clip is patched and plays. Closing the player or navigating away → `cancelHydrate`.
- [ ] **Step 6: In use.** An `$effect` on the open clip calls `clipInUse(path)` when it becomes the shown clip and `clipReleased(path)` when it stops (navigate/close/unmount); the edit panel being open counts as the same clip in use.
- [ ] **Step 7: Edit guard.** Editing/exporting audio of a cloud clip is only reachable from the player, which by then has downloaded it; context-menu "Copy" on a cloud clip still works (Explorer downloads on paste).
- [ ] **Step 8:** `npx vitest run && npm run check && npm run build` → pass. Commit `feat: download animation and playback for cloud clips`.

### Task 8: Verify in the real app

- [ ] **Step 1:** Full suites: `npx vitest run`, `npm run check`, `cargo test --manifest-path src-tauri/Cargo.toml`.
- [ ] **Step 2:** In a OneDrive folder, mark test clips "Free up space", add the folder in `npm run tauri dev`: confirm (Explorer status column) they stay cloud-only after the scan and thumbnails appear; open one → ring, then playback with all audio tracks; after 10 minutes (temporarily lower the delay constant in a local, uncommitted change to verify) the file shows the cloud icon again. A clip set to "Always keep on this device" is never freed.
- [ ] **Step 3:** Check Day / Month / App switching and the new copy; fresh settings file → background switch off.
