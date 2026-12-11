# ClipDeck

A fast, lightweight library and player for your OBS Replay Buffer clips (Windows).

- Browse all your clips in one grid with thumbnails, search and favorites
- Play clips with **per-track audio**: mute or solo game, mic and Discord separately
- Trim clips frame-accurately, remove audio tracks, or export audio only
- Copy a clip as a file and paste it straight into Discord
- Rename and delete (to the Recycle Bin) without leaving the app
- New clips appear automatically as OBS saves them
- One-click updates from GitHub

## Install

1. Download `ClipDeck_<version>_x64-setup.exe` from the [latest release](https://github.com/noaml0505-spec/ClipDeck/releases/latest).
   It is the only file you need. The other files on the release page (`.sig`, `latest.json`, source code) are used by the in-app updater and by developers.
2. Run it. No administrator rights needed.
3. On first launch, choose the folder where OBS saves your replays.

### Requirement: ffmpeg

ClipDeck uses [ffmpeg](https://ffmpeg.org) (with ffprobe) for thumbnails, audio and editing. It is not bundled. Install it once:

```powershell
winget install Gyan.FFmpeg
```

ClipDeck tells you on the welcome screen if ffmpeg is missing.

## Updates

ClipDeck checks GitHub for a new release and shows an **Update now** banner. You can also use Settings → About → **Check for updates**. Updates keep all your settings and favorites.

## Build from source

You need Node.js 22+, [Rust](https://rustup.rs) and ffmpeg.

```powershell
npm install
npm run tauri dev      # run in development
npm run tauri build    # build the installer
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for tests and the release process.

## License

[MIT](LICENSE)
