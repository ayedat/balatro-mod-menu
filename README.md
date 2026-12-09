# balatro-mm (working name)

a modern, standalone mod manager for Balatro. browse mods, install them in one click (dependencies included), turn them on and off, and keep them updated.

made as a fresh replacement for skyline69's Balatro Mod Manager, which was discontinued in sept 2026. no code is shared with it.

## what it does

- **browse** every mod from the community [Balatro Mod Index](https://github.com/skyline69/balatro-mod-index) plus [Thunderstore](https://thunderstore.io/c/balatro/), with search, categories and sorting
- **one-click install** that also grabs what a mod needs (Steamodded, Talisman, Thunderstore dependencies)
- **installed tab**: toggle mods on/off (uses Steamodded's own `.lovelyignore`, so it matches the in-game menu), remove, update one or all
- **sets up the game for you**: finds Balatro through Steam (windows, mac, linux/proton) and installs the Lovely injector
- **no servers to shut down**: the mod list is a static `index.json` rebuilt by a github action every 6 hours, with a direct fallback to the index repo

## layout

```
crates/mm-core/   rust core: mod index, game detection, installs, lovely (no ui, unit tested)
src-tauri/        tauri 2 app: thin command layer over mm-core
src/              svelte 5 ui
.github/          ci, index builder (every 6h), release builds
```

## dev

needs node 22 + pnpm, rust stable, and the [tauri prerequisites](https://tauri.app/start/prerequisites/).

```sh
pnpm install
pnpm tauri dev        # run the app
cargo test --workspace
```

to work on just the ui in a browser (fake backend, no tauri):

```sh
cargo run -p mm-core --bin build-index -- <path-to-balatro-mod-index-checkout> skyline69/balatro-mod-index static/dev-index.json
pnpm dev              # open http://localhost:1420
```

## releasing

push a tag like `v0.1.0` and the release workflow builds installers for windows, mac and linux into a draft github release.

## license

MIT
