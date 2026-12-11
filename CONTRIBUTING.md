# Contributing to ClipDeck

Thanks for helping! ClipDeck is a Windows desktop app built with [Tauri 2](https://tauri.app), Rust, SvelteKit and TypeScript.

## Setup

You need Node.js 22+, [Rust](https://rustup.rs) and ffmpeg (with ffprobe) on your PATH.

```powershell
npm install
npm run tauri dev
```

## Before opening a pull request

```powershell
npm test
npm run check
cargo test --manifest-path src-tauri/Cargo.toml
```

CI runs the same three commands on every pull request.

## Guidelines

- Keep changes focused: one fix or feature per pull request.
- Add or update a test when you change logic (`src/lib/*.test.ts`, or `#[cfg(test)]` modules in Rust).
- ClipDeck never modifies a user's clip unless they explicitly rename, trim or delete it. Keep it that way.
- Found a bug? Open an issue with your Windows version, the ClipDeck version (Settings → About) and steps to reproduce.

## Releases (maintainers)

```powershell
npm run release
git push origin main
git push origin v<version>
```

The tag triggers the Release workflow, which builds a signed installer and publishes it. It needs the repository secret `TAURI_SIGNING_PRIVATE_KEY`.
