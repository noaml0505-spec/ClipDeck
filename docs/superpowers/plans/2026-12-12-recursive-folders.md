# Recursive Folders (v2.0.0) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every `.mp4` at any depth under a library folder shows up in the existing date-sorted grid, live, with all clip actions working, and big first imports stay fast and smooth.

**Architecture:** `library::scan_with` walks folders recursively (skipping hidden/system dirs and reparse points, deduping overlaps), serves cached clips from the probe index immediately, probes unknown files on a bounded thread pool and reports partial lists through a callback. `refresh` forwards partials as a `library-progress` event that the page applies only while its own scan is in flight. Watcher, `in_folders` and the asset scope become recursive. The grid skips painting off-screen day groups.

**Tech Stack:** Rust (Tauri 2, notify 8, std threads), Svelte 5, TypeScript, vitest.

**Spec:** `docs/superpowers/specs/2026-12-12-recursive-folders-design.md`

## Global Constraints

- `.mp4` only (case-insensitive, existing `is_mp4`). No depth limit.
- No access outside the added folders: `..`/`.` components, sibling prefixes (`C:\ClipsOther`) and outside paths are still rejected.
- Never follow symlinks/junctions (reparse points); skip hidden or system directories.
- A file reachable from two added folders appears once.
- One date-sorted grid; no folder UI or filter.
- No new crates.
- Commit attribution line: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Work on branch `clean-main`; never push old `main`.

## Review Focus

1. **A whole folder of clips moved/pasted into the library** — the watcher sees only a directory event; the clips must still appear (Task 4 test `watcher_emits_on_folder_moved_in`).
2. **Junction pointing back up the tree** (`C:\Clips\loop -> C:\Clips`) — scan must terminate and list each clip once (Task 1 test `scan_skips_junctions`).
3. **Partial progress event arriving after the final list** — must not replace the final list with a stale partial (Task 5: page ignores progress when not scanning; test `applyProgress_ignored_when_idle`).
4. **Thousands of clips re-rendered on each partial update** — flip animation must be off for big lists so the grid doesn't stall (Task 6).
5. **Clip in a subfolder: rename, trash, edit, play** — `in_folders` and asset scope must accept it (Task 3 test `accepts_clips_in_nested_subfolders`).

---

### Task 1: Recursive walk with skip rules and dedupe

**Files:**
- Modify: `src-tauri/src/library.rs`

**Interfaces:**
- Produces: `pub fn collect_mp4s(folders: &[String]) -> Vec<(String /*root folder*/, PathBuf, std::fs::Metadata)>` — every `.mp4` file at any depth, each path once (dedupe by lowercased path; first root that reaches it wins). `scan_with` uses it instead of the single `read_dir`.

- [ ] **Step 1: Write failing tests** in `library.rs` tests module (replace `scan_finds_mp4_case_insensitive_non_recursive`):
  - `scan_finds_mp4_at_any_depth`: files `a.mp4`, `B.MP4`, `c.mkv`, `sub/d.mp4`, `sub/deeper/e.mp4` → names sorted `["B","a","d","e"]`.
  - `scan_skips_hidden_and_system_dirs`: `hid/x.mp4` where `hid` gets `attrib +h`, `sys/y.mp4` with `attrib +s` → neither listed.
  - `scan_skips_junctions`: `cmd /c mklink /J <dir>\loop <dir>` plus `a.mp4` → exactly one clip, scan returns.
  - `scan_dedupes_overlapping_folders`: folders `[root, root\sub]`, file `root\sub\a.mp4` → one clip, `folder == root`.
- [ ] **Step 2: Run** `cargo test --manifest-path src-tauri/Cargo.toml scan_` — Expected: the four new tests FAIL.
- [ ] **Step 3: Implement `collect_mp4s`** with an explicit stack (no recursion). For each dir entry use `entry.file_type()`; skip if `is_symlink()`; for directories read `symlink_metadata` and on Windows skip when `file_attributes() & (0x2 HIDDEN | 0x4 SYSTEM | 0x400 REPARSE_POINT) != 0` (`std::os::windows::fs::MetadataExt`). Unreadable dirs are skipped silently. Update the doc comment on `scan_with` ("at any depth").
- [ ] **Step 4: Run** `cargo test --manifest-path src-tauri/Cargo.toml` — Expected: all PASS.
- [ ] **Step 5: Commit** `feat: scan library folders recursively`.

### Task 2: Parallel probing with partial results

**Files:**
- Modify: `src-tauri/src/library.rs`, `src-tauri/src/commands.rs` (call site only)

**Interfaces:**
- Consumes: `collect_mp4s` (Task 1).
- Produces:
  - `pub fn scan_with(folders: &[String], index: &mut Index, probe: impl Fn(&Path) -> Result<ProbeInfo, String> + Sync, on_partial: impl Fn(&[ClipInfo])) -> Vec<ClipInfo>`
  - `pub fn scan(folders: &[String], index: &mut Index, on_partial: impl Fn(&[ClipInfo])) -> Vec<ClipInfo>`
  - Partial lists are always sorted newest first (same order as the final list).

- [ ] **Step 1: Write failing tests**:
  - `scan_reports_cached_then_partials`: 3 files, one already in index; `on_partial` records calls → first call has exactly the cached clip; last returned list has all 3; every recorded list is sorted newest first.
  - `scan_probes_in_parallel`: 8 files, fake probe sleeps 200 ms → whole scan < 1000 ms.
  - Existing tests pass `|_| {}` for `on_partial`.
- [ ] **Step 2: Run** `cargo test --manifest-path src-tauri/Cargo.toml scan_` — Expected: FAIL (signature).
- [ ] **Step 3: Implement.** Split collected files into cached (index hit) and unknown. If unknown is non-empty: call `on_partial` with the sorted cached list, then probe unknown with `std::thread::scope` and `available_parallelism().clamp(2, 6)` workers pulling from a shared `AtomicUsize` cursor, sending `(key, path, meta, Result)` over an mpsc channel. On the calling thread, insert successes into `index` and the clip list; call `on_partial` with the sorted list every 100 new clips or 750 ms, whichever first. No partial calls when nothing needs probing. `refresh` in `commands.rs` passes a no-op for now.
- [ ] **Step 4: Run** `cargo test --manifest-path src-tauri/Cargo.toml` — Expected: PASS.
- [ ] **Step 5: Commit** `perf: probe new clips in parallel and report partial results`.

### Task 3: Clip actions and playback in subfolders

**Files:**
- Modify: `src-tauri/src/library.rs` (`in_folders` + its tests), `src-tauri/src/commands.rs` (`allow_assets`, `clip_path` doc comment)

**Interfaces:**
- Produces: `in_folders(path, folders)` returns true for an `.mp4` anywhere under a folder.

- [ ] **Step 1: Update tests.** `accepts_clips_in_nested_subfolders`: `C:\Clips\sub\a.mp4` and `C:\Clips\a\b\c\d.mp4` accepted. `rejects_everything_else` keeps: `C:\Clips\..\Windows\a.mp4`, `C:\Clips\.\a.mp4`, `C:\ClipsOther\a.mp4`, `C:\ClipsOther\sub\a.mp4`, `C:\Windows\a.mp4`, `C:\Clips\sub\a.mkv`, empty folders list.
- [ ] **Step 2: Run** `cargo test --manifest-path src-tauri/Cargo.toml in_folders` — Expected: FAIL.
- [ ] **Step 3: Implement.** Accept when normalized parent equals a normalized folder or starts with it followed by `\`. In `allow_assets` change `allow_directory(f, false)` to `true`. Update both doc comments (no longer "directly inside").
- [ ] **Step 4: Run** `cargo test --manifest-path src-tauri/Cargo.toml` — Expected: PASS.
- [ ] **Step 5: Commit** `feat: allow clip actions and playback in subfolders`.

### Task 4: Recursive watcher

**Files:**
- Modify: `src-tauri/src/watcher.rs`

- [ ] **Step 1: Write failing tests**: `watcher_emits_in_subfolder` (copy fixture into `watched/sub/new.mp4`, `sub` created before watching → callback fires) and `watcher_emits_on_folder_moved_in` (build `outside/batch/a.mp4`, then `fs::rename(outside/batch, watched/batch)` → callback fires). Use the same wait pattern as `watcher_emits_on_add_and_remove`.
- [ ] **Step 2: Run** `cargo test --manifest-path src-tauri/Cargo.toml watcher` — Expected: FAIL.
- [ ] **Step 3: Implement.** `RecursiveMode::Recursive`. Forward an event path when `is_mp4(&p) || p.extension().is_none()` (directories). The stability wait only applies to `.mp4` paths that still exist; directory paths skip it. Update module doc comment.
- [ ] **Step 4: Run** `cargo test --manifest-path src-tauri/Cargo.toml` — Expected: PASS.
- [ ] **Step 5: Commit** `feat: watch library folders recursively`.

### Task 5: Progressive loading in the UI

**Files:**
- Modify: `src-tauri/src/commands.rs` (`refresh`, module doc events line), `src/lib/api.ts`, `src/routes/+page.svelte`
- Create: `src/lib/progress.ts`, `src/lib/progress.test.ts`

**Interfaces:**
- Consumes: `scan(folders, index, on_partial)` (Task 2).
- Produces: event `library-progress` with payload `ClipInfo[]`; `onLibraryProgress(cb: (clips: ClipInfo[]) => void): Promise<UnlistenFn>` in `api.ts`; `applyProgress(scanning: boolean, current: ClipInfo[], partial: ClipInfo[]): ClipInfo[]` in `progress.ts` (returns `partial` when scanning, else `current`).

- [ ] **Step 1: Write failing tests** in `progress.test.ts`: `applyProgress_used_while_scanning` and `applyProgress_ignored_when_idle`.
- [ ] **Step 2: Run** `npm test` — Expected: FAIL (module missing).
- [ ] **Step 3: Implement.** `refresh` attaches existing thumbs to each partial and emits `library-progress` (no thumb enqueue for partials). In `+page.svelte`: register listeners before the first `listClips()`; a `scanning` counter is incremented around `reload()`, `edited()` and the folder-setting call, and progress events set `clips = applyProgress(scanning > 0, clips, next)` and `loaded = true`.
- [ ] **Step 4: Run** `npm test` and `npm run check` — Expected: PASS, 0 errors.
- [ ] **Step 5: Commit** `feat: show clips progressively during long scans`.

### Task 6: Smooth grid with thousands of clips

**Files:**
- Modify: `src/lib/components/Library.svelte`

- [ ] **Step 1: Implement.** On the day-group `section`: `content-visibility: auto; contain-intrinsic-size: auto 420px;`. Make `flip` duration 0 when the total clip count exceeds 300 (via the existing `flipDuration()` call site). If the hover ring/lift on edge cards is clipped by paint containment, add `padding: 4px` with matching negative margin on the section.
- [ ] **Step 2: Verify.** `npm run check` and `npm run build` pass. Run the app (`npm run tauri dev`) against a folder with nested subfolders and several hundred clips (generate with `test_support::make_clip` copies or real clips): grid fills progressively, scroll is smooth, hover ring on top-row and bottom-row cards isn't clipped, playing/renaming a clip in a subfolder works. Screenshot as proof.
- [ ] **Step 3: Commit** `perf: skip painting off-screen day groups`.

### Task 7: Release v2.0.0 (only with the user's go-ahead)

- [ ] **Step 1:** Full verification: `cargo test --manifest-path src-tauri/Cargo.toml`, `npm test`, `npm run check`, `npm run build` — all pass.
- [ ] **Step 2:** Privacy/security scan of the diff (no personal paths/names, no secrets), as for earlier releases.
- [ ] **Step 3:** Ask the user, then `npm run release -- major` (1.0.9 → 2.0.0) and push the commit and tag `v2.0.0`.
