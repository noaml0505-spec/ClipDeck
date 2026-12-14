import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { trackScan, type Library } from './progress';

/** Mirrors the Rust `ClipInfo` (serialized camelCase). */
export type ClipInfo = {
  path: string;
  name: string;
  folder: string;
  size: number;
  modifiedMs: number;
  duration: number;
  audioTracks: number;
  /** False for audio-only .mp4 files. */
  hasVideo: boolean;
  thumb: string | null;
  /** Display name of the clip's game; null = "Not a game" (manual/detected) or Untagged ('none'). */
  game: string | null;
  gameSource: GameSource;
  /** Online-only cloud file (OneDrive): listed without being downloaded; downloads on play. */
  cloud: boolean;
};

export type GameSource = 'manual' | 'detected' | 'folder' | 'none';

export type Settings = {
  folders: string[];
  favorites: string[];
  keepRunningInBackground: boolean;
  startWithWindows: boolean;
};

/** Parts to keep (seconds, in order, joined back to back) plus one keep-flag per stem (layoutFor order). */
export type EditSpec = { segments: { start: number; end: number }[]; keep: boolean[] };

export const getSettings = () => invoke<Settings>('get_settings');
export const setFolders = (folders: string[]) => trackScan(invoke<Settings>('set_folders', { folders }));
export const setBackground = (on: boolean) => invoke<Settings>('set_background', { on });
export const setAutostart = (on: boolean) => invoke<Settings>('set_autostart', { on });
export const listClips = () => trackScan(invoke<Library>('list_clips'));
export const readAudioTrack = (path: string, track: number) =>
  invoke<ArrayBuffer>('read_audio_track', { path, track });

export const setFavorite = (path: string, on: boolean) => invoke<Settings>('set_favorite', { path, on });
export const renameClip = (path: string, name: string) => invoke<string>('rename_clip', { path, name });
/** A clip `deleteClips` couldn't move to the Recycle Bin, and why. */
export type DeleteFailure = { path: string; error: string };
/** Moves clips to the Recycle Bin (one rescan); resolves with the ones that failed. */
export const deleteClips = (paths: string[]) => invoke<DeleteFailure[]>('delete_clips', { paths });
/** Tag clips by hand (`game` null = Not a game); `clear` returns them to automatic tagging. */
export const setGame = (paths: string[], game: string | null, clear = false) =>
  invoke<void>('set_game', { paths, game, clear });
export const copyClip = (path: string) => invoke<void>('copy_clip', { path });
export const editClip = (path: string, spec: EditSpec, replace: boolean) =>
  invoke<string>('edit_clip', { path, spec, replace });
export const exportAudio = (path: string, tracks: number[]) => invoke<string>('export_audio', { path, tracks });
export const toolsProblem = () => invoke<string | null>('tools_problem');
export const missingFolders = () => invoke<string[]>('missing_folders');
export type Update = { version: string };
export const checkUpdate = () => invoke<Update | null>('check_update');
/** Rejects with a readable message when the check fails (offline, no release yet…). */
export const checkUpdateVerbose = () => invoke<Update | null>('check_update_verbose');
export const installUpdate = () => invoke<void>('install_update');
export const onEditProgress = (cb: (p: { path: string; ratio: number }) => void): Promise<UnlistenFn> =>
  listen<{ path: string; ratio: number }>('edit-progress', (e) => cb(e.payload));

export const onLibraryChanged = (cb: (lib: Library) => void): Promise<UnlistenFn> =>
  listen<Library>('library-changed', (e) => cb(e.payload));
/** Partial clip lists sent while a scan is still probing new files. */
export const onLibraryProgress = (cb: (lib: Library) => void): Promise<UnlistenFn> =>
  listen<Library>('library-progress', (e) => cb(e.payload));
export const onThumbReady = (cb: (p: { path: string; thumb: string }) => void): Promise<UnlistenFn> =>
  listen<{ path: string; thumb: string }>('thumb-ready', (e) => cb(e.payload));

export async function pickFolder(): Promise<string | null> {
  const r = await open({ directory: true, multiple: false, title: 'Choose a clips folder' });
  return typeof r === 'string' ? r : null;
}

/** URL the webview can load a local file from (asset protocol, supports range requests). */
export const assetUrl = (path: string) => convertFileSrc(path);

/** Download a cloud-only clip so it can play; resolves with the clip as it is now. */
export const hydrate = (path: string) => invoke<ClipInfo>('hydrate', { path });
export const cancelHydrate = (path: string) => invoke<void>('cancel_hydrate', { path });
export const onHydrateProgress = (cb: (p: { path: string; done: number; total: number }) => void): Promise<UnlistenFn> =>
  listen<{ path: string; done: number; total: number }>('hydrate-progress', (e) => cb(e.payload));
/** The player shows / stopped showing a clip (a downloaded cloud clip goes back 10 min after release). */
export const clipInUse = (path: string) => invoke<void>('clip_in_use', { path });
export const clipReleased = (path: string) => invoke<void>('clip_released', { path });
