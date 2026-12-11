# ClipDeck Phase 2 (Clip Actions) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rename, delete, favorite, search, copy-to-clipboard, trim + remove audio tracks, and export audio-only, from both the grid and the player overlay.

**Architecture:** New Rust modules do the file work. `files.rs` handles rename/trash, `clipboard.rs` handles CF_HDROP, and `edit.rs` builds ffmpeg argument lists and runs them with progress. Commands live in `commands.rs`. The UI adds a header search/favorites filter, a card context menu, an overlay toolbar, and an edit mode in the overlay.

**Tech Stack:** As phase 1, plus crates `trash` (Recycle Bin) and `clipboard-win` (file-list clipboard).

**Spec:** `docs/2026-12-09-clipdeck-design.md`. §7 covers the UI, §8 the decisions (1–7), and §12 the audio layout and the edit rule.

## Global Constraints

- Everything from the phase-1 plan still holds: hidden processes, English UI, dark theme, close-means-exit, Unicode names.
- **Delete** sends the file to the Recycle Bin after a confirm dialog. Never a permanent delete.
- **Edits never overwrite silently.**
  - "Save as new" writes `<name>_edit.mp4`, or `<name>_edit2.mp4`, `_edit3`… if that name is taken.
  - "Replace original" sends the original to the Recycle Bin, then puts the edited file at the original path.
- **Trim is frame-accurate:** a video re-encode with the first working encoder of `h264_nvenc` → `h264_qsv` → `h264_amf` → `libx264`. Audio is re-encoded to AAC 192k.
- **Removing an audio stem keeps the track count:**
  - The removed stem becomes silence, and track 1 is rebuilt as the mix of the kept stems.
  - This keeps `layoutFor` labels correct (Game/Discord/Mic), and other players that only play track 1 hear exactly what was kept.
- **Audio export** is MP3 at 192 kbps: a mix of the chosen stems, saved next to the clip as `<name>.mp3`, `<name> (2).mp3`… if taken.
- **Copy** puts the file itself on the clipboard (CF_HDROP), so Ctrl+V in Discord attaches it.
- **Favorites** are stored in settings by path and follow renames done in the app.
- Temp files from edits use the extension `.clipdeck-tmp`, so the watcher (`*.mp4` only) ignores them. They are deleted on failure.
- Before delete, rename or replace of the open clip, the UI releases the `<video>` source, because Windows won't move a file that is open.

## Review Focus

1. **Renaming to an invalid or taken name.** Characters `<>:"/\|?*`, trailing dot or space, empty, or an existing file. Expected: a clear error, and the file untouched. Test: Task 1 `rename_rejects_*`.
2. **Replace-original failing midway** (encoder error). Expected: the original is still in place, and no tmp file is left. Test: Task 3 `failed_edit_leaves_original_and_no_tmp`.
3. **Old 3-track clips and 1-track edited clips in the editor.** Expected: track checkboxes match `layoutFor`. A 1-track clip has no track options, and trim still works. Test: Task 3 `edit_single_track_clip_trims`.
4. **Deleting/renaming the clip that is open in the player.** Expected: the player releases the file first and the op succeeds. Checked manually in Task 7.
5. **Clips with Hebrew names through every ffmpeg path.** Fixtures use Hebrew names in Tasks 3–4.

---

### Task 1: Files, rename, delete, favorites

**Files:**
- Create: `src-tauri/src/files.rs`.
- Modify: `settings.rs` (add `favorites: Vec<String>`), `commands.rs`, `lib.rs`, `Cargo.toml` (`trash = "5"`).

**Interfaces — Produces:**
- `files::validate_name(name: &str) -> Result<String, String>`: returns the trimmed name.
- `files::rename_clip(path: &Path, new_stem: &str) -> Result<PathBuf, String>`: keeps the extension, and refuses if the target exists.
- `files::trash_clip(path: &Path) -> Result<(), String>`.
- `settings::Settings { folders, favorites }`.
- Commands:
  - `rename_clip(path, name) -> String /*new path*/`: rewrites a matching favorite to the new path.
  - `delete_clip(path)`: also drops it from favorites.
  - `set_favorite(path, on: bool) -> Settings`.
  - All three emit `library-changed` via `refresh` so the UI updates without waiting for the watcher.

- [ ] **Step 1: Failing tests**
  - `validate_name` accepts `"קליפ טוב"` and rejects `""`, `"a:b"`, `"x?"`, `"end."`, `"end "` (after trim the trailing space is gone, so test `"end. "` → trimmed `"end."` → rejected).
  - `rename_rejects_existing_target`.
  - `rename_keeps_extension_and_moves_file`.
  - `trash_clip_removes_file` (temp file).
  - Settings `roundtrip` now with favorites, and an old settings JSON without `favorites` loads with `[]`.
- [ ] **Step 2:** `cargo test files settings` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** → PASS.
- [ ] **Step 5:** Commit `feat: rename, recycle-bin delete, favorites`.

### Task 2: Copy file to clipboard

**Files:** Create `src-tauri/src/clipboard.rs`. Modify `commands.rs`, `Cargo.toml` (`clipboard-win = "5"`).

**Interfaces — Produces:** `clipboard::copy_file(path: &Path) -> Result<(), String>` (CF_HDROP with the absolute path). Command `copy_clip(path)`.

- [ ] **Step 1: Failing test** `copy_file_puts_file_list`: copy a temp file, read back with `clipboard_win::get_clipboard(formats::FileList)` → `vec![path]`. Mark `#[ignore]`-free but serialized (clipboard is global): use a `static LOCK: Mutex<()>`.
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5:** Commit `feat: copy clip file to clipboard`.

### Task 3: Edit engine (trim + remove stems)

**Files:** Create `src-tauri/src/edit.rs`. Modify `commands.rs`.

**Interfaces — Produces:**
- `EditSpec { start: f64, end: f64, keep: Vec<bool> /* one per stem, same order as layoutFor */ }` (serde camelCase).
- `edit::stems_for(audio_tracks: u32) -> Vec<u32>`: Rust mirror of `layoutFor`'s track numbers: 4+ → [2,3,4], 3 → [2,3], 1|2 → [1], 0 → [].
- `edit::detect_encoder() -> &'static str`: the first encoder that succeeds on a 0.1 s `testsrc` → `-f null`. Cached in a `OnceLock`.
- `edit::edit_args(input: &Path, out: &Path, spec: &EditSpec, audio_tracks: u32, encoder: &str) -> Vec<OsString>` (pure).
  - Input seek: `-ss start -to end -i input`.
  - Video: `-map 0:v -c:v <encoder>` plus quality: nvenc `-preset p5 -cq 19`, qsv `-global_quality 19`, amf `-quality quality -qp_i 19 -qp_p 19`, x264 `-crf 18 -preset veryfast`.
  - Audio when stems > 1:
    - `-filter_complex` builds `[0:a:N]` for each stem. Kept stems pass through; removed stems become `volume=0`.
    - Out track 1 = `amix=inputs=k:normalize=0` of the kept stems, or a silent `anullsrc` trimmed to the length if none are kept.
    - Mapped in order: mix, then each stem (silenced or not), at the original track count.
    - For 4-track clips the output is 4 tracks: mix + 3 stems. For 3-track clips: mix + 2.
  - 1–2 track clips: `-map 0:a:0` only, trimmed.
  - `-c:a aac -b:a 192k -movflags +faststart`.
- `edit::run(args, duration: f64, on_progress: impl Fn(f64)) -> Result<(), String>`: parses `-progress pipe:1` `out_time_ms`.
- `edit::unique_path(dir, stem, suffix, ext) -> PathBuf`: `_edit`, `_edit2`… and for audio ` (2)`.
- `edit::apply(clip_path: &Path, spec, audio_tracks, replace: bool, on_progress) -> Result<PathBuf, String>`.
  - Writes `<dir>/<stem>.clipdeck-tmp`, then either renames it to a unique `_edit` path, or trashes the original and renames tmp → original.
  - Removes tmp on any failure.
- Command `edit_clip(path, spec, replace) -> String /*result path*/`: emits `edit-progress` `{ path, ratio }`.

- [ ] **Step 1: Failing tests** (fixtures: a 3 s, 4-track clip named `קליפ עריכה.mp4`; sines differ per track):
  - `stems_for_matches_layout`.
  - `trim_is_accurate`: spec 1.0→2.0 → output duration within 0.05 of 1.0.
  - `removed_stem_is_silent_and_mix_excludes_it`: keep `[true,false,true]` → output has 4 audio tracks; track 3 `max_volume` ≤ −90 dB; track 2 louder than −40 dB.
  - `save_as_new_names_edit_then_edit2`.
  - `replace_puts_result_at_original_path`: output path == input path, duration ≈ trimmed. The original is gone from the folder, since `trash` moves it.
  - `failed_edit_leaves_original_and_no_tmp`: `run` with a bogus encoder name → `Err`, original exists, no `*.clipdeck-tmp`.
  - `edit_single_track_clip_trims`: 1-track fixture → 1 audio track, trimmed duration.
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5:** Commit `feat: frame-accurate trim and stem removal`.

### Task 4: Audio-only export

**Files:** Modify `edit.rs`, `commands.rs`.

**Interfaces — Produces:**
- `edit::export_audio_args(input, out, stems: &[u32] /* chosen track numbers */) -> Vec<OsString>`: one stem uses `-map 0:a:N`; several use `amix=normalize=0`. Then `-c:a libmp3lame -b:a 192k`.
- `edit::export_audio(clip_path, stems, on_progress) -> Result<PathBuf>`: writes `<stem>.mp3` (unique).
- Command `export_audio(path, tracks: Vec<u32>) -> String`.

- [ ] **Step 1: Failing tests:**
  - `export_audio_single_stem_is_mp3`: codec mp3, duration ≈ 3.
  - `export_audio_mixes_two_stems`: the output is louder than either stem alone, or at least not silent.
  - `export_audio_unique_name`: second export → `name (2).mp3`.
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5:** Commit `feat: export audio-only mp3`.

### Task 5: UI logic (pure, tested)

**Files:** Create `src/lib/filter.ts` (+test) and `src/lib/names.ts` (+test). Modify `api.ts` (new commands and the `edit-progress` listener).

**Interfaces — Produces:**
- `filterClips(clips, query: string, favoritesOnly: boolean, favorites: Set<string>): ClipInfo[]`: case-insensitive substring on name, keeps order.
- `nameError(name: string): string | null`: the same rules as Rust `validate_name`. Returns a message, or null when the name is OK.

- [ ] **Step 1: Failing tests** for both. Include Hebrew query `'קליפ'` and the `'a:b'` → message case.
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5:** Commit `feat: search filter and name validation`.

### Task 6: UI

**Files:**
- Create `src/lib/components/ContextMenu.svelte`, `ConfirmDialog.svelte`, `EditPanel.svelte`.
- Modify `+page.svelte`, `ClipCard.svelte`, `PlayerOverlay.svelte`.

- [ ] **Step 1: Header.** A search box ("Search clips") and a ★ favorites toggle. The count shows "n of m" while filtering. Overlay ‹ › navigate within the filtered list.
- [ ] **Step 2: Card.** A ★ on the thumbnail corner when favorited. Right-click opens the ContextMenu: Open, Rename, Add to favorites / Remove from favorites, Copy file, Delete…
- [ ] **Step 3: Overlay toolbar** (header right): ★, Copy (shows "Copied" for 1.5 s), Trim & tracks (✂), Export audio, Delete. Click on the title → inline rename input. Enter saves, Esc cancels, and invalid names show `nameError` under the input.
- [ ] **Step 4: Delete.** ConfirmDialog: "Move '<name>' to the Recycle Bin?" with buttons [Cancel] [Move to Recycle Bin]. Before the op, the player releases the file. After it, the overlay moves to the next clip, or closes if none is left.
- [ ] **Step 5: EditPanel** (replaces the stems row while editing):
  - The seek bar gains two amber handles (start/end) with times. The default is the whole clip.
  - "Preview" plays from start to end.
  - Checkboxes for each stem (only when stems > 1).
  - Buttons [Cancel] [Save as new clip] [Replace original].
  - A progress bar while running. On success the overlay opens the result clip.
  - Errors show inline in the panel's voice ("Trim failed: …").
- [ ] **Step 6: Export audio.** A small popover with stem checkboxes (all on), then [Export MP3]. When done it shows "Saved <file>" with the folder.
- [ ] **Step 7:** `npm run check` → 0 errors. Commit `feat: clip actions UI`.

### Task 7: Verification

- [ ] **Step 1:** `cargo test`, `npm test`, and `npm run check` are all green.
- [ ] **Step 2:** In the release build, on a **copy** of a real 4-track clip, check each of these:
  - Rename it (Hebrew name).
  - Favorite it, then filter by favorites.
  - Copy it and paste into a Discord DM draft. Visual check only; don't send.
  - Trim 10 s with Mic removed. Save as new → the toggles still read Game/Discord/Mic, and Mic is silent.
  - Replace original.
  - Export Game+Discord to MP3.
  - Delete it → it's in the Recycle Bin.
- [ ] **Step 3:** Record the edit time for a 60 s clip in the design doc. Commit.
