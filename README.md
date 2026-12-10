<p align="center"><img src="assets/icon.svg" width="112" alt="Balatro Mod Menu icon"></p>

<h1 align="center">Balatro Mod Menu</h1>

A modern, standalone mod manager for [Balatro](https://www.playbalatro.com/). Browse the community's mods, install them in one click with every dependency, build and share modpacks, and keep everything up to date.

Balatro Mod Menu is a tribute to skyline69's Balatro Mod Manager, which was discontinued in September 2026. It is a clean rewrite and shares no code with the original project.

## Features

### Finding and installing mods

- **Browse** every mod from the community [Balatro Mod Index](https://github.com/skyline69/balatro-mod-index) and [Thunderstore](https://thunderstore.io/c/balatro/), with search, categories, sorting, favorites, and "fresh this week" and "most downloaded" views.
- **Wider coverage.** A scheduled job also discovers Balatro mods on GitHub that are not listed in the index. It looks for repositories tagged `balatro-mod`, `steamodded` and similar that contain a Steamodded manifest or Lovely patches.
- **One-click installs with dependencies.** Dependencies are resolved from each mod's Steamodded manifest and from Thunderstore metadata. After download, the mod's own manifest is checked again for anything the index missed.
- **Conflict warnings** appear before you install mods that are known to be incompatible.
- **Install from a link.** Paste any GitHub repository or `.zip` URL.
- **Install links.** Websites can link to `balatro-mod-menu://install?url=...`. The app opens and asks for confirmation before installing anything.

### Managing your setup

- **Installed mods** can be toggled on and off, configured, updated individually or all at once, or removed. Toggling uses Steamodded's own `.lovelyignore` convention, so it stays in sync with the in-game menu.
- **Mod settings editor** for Steamodded mod configuration files.
- **Modpacks.** Build a pack from your installed mods or by hand, install it in one step, and share it as a short `BMM1-…` code or a `.bmmpack` file.
- **Profiles.** Keep separate mod setups, each with its own save slots.
- **Save backups** are created automatically before installs and can also be made on demand. The 30 most recent backups are kept and can be restored at any time.
- **Play vanilla** launches the game without mods, leaving your setup untouched.
- **Crash helper.** After a crash, the app reads Lovely's log and points to the mod most likely responsible.

### Setup and updates

- **Automatic game detection** through Steam on Windows, macOS and Linux (Proton).
- **One-click Lovely install.** Lovely is the injector that loads mods into the game, and it can be removed at any time.
- **Up-to-date mod versions.** The original index stopped updating in September 2026, so a scheduled job re-checks each mod's GitHub repository for its latest release or commit.
- **Optional automatic mod updates** on launch.
- **Self-updating app.** New releases are signed and installed from within the app.
- **No servers.** The mod list is a static `index.json`, rebuilt every 6 hours by a GitHub Actions workflow and published to the `index` branch, with a direct fallback to the index repository.

## Installation

Download the installer for your platform from the [latest release](https://github.com/ayedat/balatro-mod-menu/releases/latest):

| Platform | File |
| --- | --- |
| Windows | `.exe` (setup) or `.msi` |
| macOS (Intel and Apple Silicon) | `.dmg` |
| Linux | `.AppImage`, `.deb` or `.rpm` |

After installing, the app finds Balatro automatically. If it cannot, set the game folder under **Settings**. On Linux with Proton, the app shows the Steam launch option that Lovely needs.

## Project structure

```
crates/mm-core/   Rust core: mod index, game detection, installs, Lovely, modpacks, saves (unit tested, no UI)
src-tauri/        Tauri 2 application: a thin command layer over mm-core
src/              Svelte 5 user interface
.github/          CI, the mod index builder (every 6 hours) and release builds
```

## Development

### Requirements

- Node.js 22 and pnpm
- Rust (stable)
- The [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your platform

### Running

```sh
pnpm install
pnpm tauri dev          # run the desktop app
cargo test --workspace  # run the test suite
```

### Working on the UI in a browser

The UI can run in a regular browser against a mock backend, without Tauri:

```sh
cargo run -p mm-core --bin build-index -- --bmi <path-to-balatro-mod-index-checkout> --out static/dev-index.json
pnpm dev                # then open http://localhost:1420
```

## Releases

Releases are built by the **release** workflow, which can be started from the Actions tab or by pushing a `v*` tag. It produces installers for Windows, macOS and Linux and attaches them to a draft GitHub release. The in-app updater only sees published releases, so a draft has to be published before users receive it.

### Signing

Update bundles are signed, and the app verifies them against the public key in `src-tauri/tauri.conf.json`. The workflow reads the matching private key from these repository secrets:

| Secret | Purpose |
| --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | Private key used to sign update bundles (required) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Password for that key, if it has one |

### Mod index

The **build mod index** workflow rebuilds `index.json` every 6 hours. The repository must be public so the app can download it. The default workflow token allows about 1,000 GitHub API calls per hour. To refresh more mods per run, add a personal access token with no scopes as the `INDEX_TOKEN` secret.

## Contributing

Issues and pull requests are welcome. Before opening a pull request, please run:

```sh
pnpm check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## License

Released under the [MIT License](LICENSE).

Balatro is a trademark of LocalThunk and Playstack. This project is not affiliated with or endorsed by them.
