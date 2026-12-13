<p align="center"><img src="assets/icon.svg" width="112" alt="Balatro Mod Menu icon"></p>

<h1 align="center">Balatro Mod Menu</h1>

<p align="center">
  A modern, standalone mod manager for <a href="https://www.playbalatro.com/">Balatro</a>.
</p>

<p align="center">
  <a href="https://ayedat.github.io/balatro-mod-menu/"><img src="https://img.shields.io/badge/website-ayedat.github.io-4b9cf5" alt="Website"></a>
  <a href="https://github.com/ayedat/balatro-mod-menu/releases/latest"><img src="https://img.shields.io/github/v/release/ayedat/balatro-mod-menu?label=download&color=fe5f55" alt="Latest release"></a>
  <a href="https://github.com/ayedat/balatro-mod-menu/releases"><img src="https://img.shields.io/github/downloads/ayedat/balatro-mod-menu/total?color=009dff" alt="Downloads"></a>
  <a href="https://github.com/ayedat/balatro-mod-menu/actions/workflows/ci.yml"><img src="https://github.com/ayedat/balatro-mod-menu/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/ayedat/balatro-mod-menu?color=f5b143" alt="MIT License"></a>
</p>

<p align="center"><img src="docs/screenshot.png" width="800" alt="Browsing mods in Balatro Mod Menu"></p>

Browse hundreds of community mods, install them in one click with every dependency, build and share modpacks, make your own jokers and cards without writing code, and keep everything up to date, all from one app.

Balatro Mod Menu is a tribute to skyline69's Balatro Mod Manager, which was discontinued in September 2026. It is a clean rewrite and shares no code with the original project.

## Features

### Finding and installing mods

- **Browse** every mod from the community [Balatro Mod Index](https://github.com/skyline69/balatro-mod-index) and [Thunderstore](https://thunderstore.io/c/balatro/), with search, categories, sorting, favorites, and "fresh this week", "recently updated", and "most downloaded" views. Filters also cover installed, not installed, needs update, "compatible with what you have on", and any combination of tags.
- **Wider coverage.** A scheduled job also discovers Balatro mods on GitHub that are not listed in the index. It looks for repositories tagged `balatro-mod`, `steamodded` and similar that contain a Steamodded manifest or Lovely patches.
- **One-click installs with dependencies.** Dependencies are resolved from each mod's Steamodded manifest and from Thunderstore metadata. After download, the mod's own manifest is checked again for anything the index missed.
- **Conflict warnings** appear before you install mods that are known to be incompatible.
- **Install from a link.** Paste any GitHub repository or `.zip` URL.
- **Install links.** Websites can link to `balatro-mod-menu://install?url=...`. The app opens and asks for confirmation before installing anything.

### Managing your setup

- **Installed mods** can be toggled on and off, configured, updated individually or all at once, or removed. Select several at once to enable, disable, update, remove, or save them as a modpack. Toggling uses Steamodded's own `.lovelyignore` convention, so it stays in sync with the in-game menu.
- **Open folders.** From Installed, open the Mods folder, a single mod's folder, Lovely's logs, the game folder, or the save folder.
- **Mod settings editor** for Steamodded mod configuration files.
- **Modpacks.** Build a pack from your installed mods or by hand, install it in one step, and share it as a short `BMM1-…` code or a `.bmmpack` file.
- **Profiles.** Keep separate mod setups, each with its own save slots.
- **Save backups** are created automatically before installs and can also be made on demand. The 30 most recent backups are kept and can be restored at any time.
- **Setup backup.** Settings can export the whole setup as a `.bmmbackup` file: the mod list and which mods are on, mod configs, modpacks, profiles, favorites, and optionally Balatro saves. Restoring is selective, and overwriting saves makes a safety backup first. Game and Mods folder paths stay on the machine they belong to.
- **Play vanilla** launches the game without mods, leaving your setup untouched.
- **Crash helper.** After a crash, the app reads Lovely's log and points to the mod most likely responsible.
- **Mod health check.** From Installed, **check health** scans for a missing or outdated Lovely injector, duplicate Lovely DLLs, missing or disabled dependencies (including Steamodded), conflicts, duplicate mod ids, broken manifests, nested or empty folders, and outdated mods. Each issue has a one-click fix where one is safe.

### Making your own mods

The **Create** tab builds Steamodded mods for you, no Lua needed.

New to it? Follow the [make your first joker guide](docs/first-joker.md), which takes about five minutes.

- **Custom jokers.** Set the name, rarity, cost, art (upload a picture or use a generated placeholder), and Blueprint, Eternal and Perishable compatibility. Effects are built from blocks that read like a sentence: *when* a hand or card is scored, a card is held, retriggered or discarded, a blind is selected or the round ends, *if* the hand type, suit, rank, face card, hand size, discards left or a 1 in N chance matches, *give* chips, mult, Xmult, money or retriggers.
- **Scaling jokers.** Jokers can keep their own chips, mult, Xmult or money counters that grow, reset, or pay out, with a "(Currently …)" line on the card.
- **Custom rarities** with their own name, colour and shop weight.
- **Custom cards.** Make Tarot, Planet or Spectral style consumables, or your own card types with their own colours. Cards can enhance, change suit, rank up, add seals or editions, destroy or copy selected cards, give money, level up hands, or create cards and jokers.
- **Live preview** of each card, with Balatro's coloured text, plus starter templates to begin from.
- **Test in game.** One button installs the mod and starts Balatro straight into a new run with your joker in hand, your voucher redeemed, your deck or challenge picked, or your boss up first. Saving is paused during a test run, so your real saves stay as they were. See [docs/test-run.md](docs/test-run.md).
- **Install or export.** Install the mod straight into your Mods folder, export it as a `.zip` anyone can install, or view the generated code.
- **Code view.** Every item has a Code section that shows the Lua its blocks make. When the blocks can't do something, add your own fields or code that runs after the item is made (both stay put when you change the blocks), or switch the item to fully hand-written Lua. Lua is syntax-checked as you type, and the mod won't install while it has errors. See [docs/code-view.md](docs/code-view.md).
- **Share it.** One click publishes your mod to a public GitHub repo with a ready-to-install release. It shows up for everyone under **Browse › Community creations**, where others can install it or **Remix** it into their own Create tab. You can also build a Thunderstore package or upload it straight to Thunderstore. See [docs/sharing.md](docs/sharing.md).

### Setup and updates

- **Automatic game detection** through Steam on Windows, macOS and Linux (Proton).
- **One-click Lovely install.** Lovely is the injector that loads mods into the game, and it can be removed at any time.
- **Up-to-date mod versions.** The original index stopped updating in September 2026, so a scheduled job re-checks each mod's GitHub repository for its latest release or commit.
- **What's new.** An update can show that mod's GitHub release notes, or the recent commits when the mod is tracked by branch, both on the mod's page and next to the update button.
- **Optional automatic mod updates** on launch.
- **Self-updating app.** New releases are signed and installed from within the app.
- **No servers.** The mod list is a static `index.json`, rebuilt every 6 hours by a GitHub Actions workflow and published to the `index` branch, with a direct fallback to the index repository.

## Installation

Download the installer for your platform from the [latest release](https://github.com/ayedat/balatro-mod-menu/releases/latest):

| Platform | File |
| --- | --- |
| Windows 10 and 11 | `…_x64-setup.exe` (recommended) or `…_x64_en-US.msi` |
| macOS (Intel and Apple Silicon) | `…_universal.dmg` |
| Linux | `.AppImage`, `.deb` or `.rpm` |

Once installed, the app checks for its own updates every time it starts.

### Getting started

1. Open Balatro Mod Menu. It finds your Balatro installation through Steam. If it cannot, set the game folder under **Settings**.
2. Click **Install Lovely**. Lovely is the injector that lets Balatro load mods.
3. On Linux (Proton), copy the launch option the app shows into Balatro's **Properties → Launch Options** in Steam.
4. Browse for a mod, click **Install**, then click **Play Balatro**.

### Security warnings

The installers are not yet code-signed with a paid certificate, so your system may warn you the first time you run them:

- **Windows:** if SmartScreen shows "Windows protected your PC", click **More info**, then **Run anyway**.
- **macOS:** if the app "cannot be opened", right-click it in Applications and choose **Open**.

App updates are always verified against the project's own signing key before they are installed.

## Troubleshooting

- **Mods don't load in the game.** Make sure Lovely is installed (the header shows a green check). On Linux, confirm the Steam launch option is set.
- **The game crashes on startup.** The app shows a crash banner on its next launch that points to the mod most likely responsible. You can also start the game with **Play vanilla** from the arrow beside the Play button to check whether the issue is caused by a mod.
- **Something else.** Please [open an issue](https://github.com/ayedat/balatro-mod-menu/issues) and include your operating system and, if possible, the latest log from `Mods/lovely/log`.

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

## Contributing

Issues and pull requests are welcome. Before opening a pull request, please run:

```sh
pnpm check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## Acknowledgements

Balatro Mod Menu builds on the work of the Balatro modding community, including:

- [Steamodded](https://github.com/Steamodded/smods), the modding framework most mods use
- [Lovely](https://github.com/ethangreen-dev/lovely-injector), the injector that loads mods into the game
- The [Balatro Mod Index](https://github.com/skyline69/balatro-mod-index) and [Thunderstore](https://thunderstore.io/c/balatro/), where the mod list comes from
- Every mod author whose work appears in the app

## License

Released under the [MIT License](LICENSE).

Balatro is a trademark of LocalThunk and Playstack. This project is not affiliated with or endorsed by them.
