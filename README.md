# Balatro Mod Menu

a modern, standalone mod manager for Balatro. browse mods, install them in one click (dependencies included), turn them on and off, and keep them updated.

a nod to skyline69's Balatro Mod Manager, which was discontinued in sept 2026. this is a fresh rewrite, not a fork: no code is shared with it.

## what it does

- **browse** every mod from the community [Balatro Mod Index](https://github.com/skyline69/balatro-mod-index) plus [Thunderstore](https://thunderstore.io/c/balatro/), with search, categories and sorting
- **more mods**: a github action also finds balatro mods on github that aren't in the index (repos tagged `balatro-mod`, `steamodded` etc. that have a Steamodded manifest or lovely patches)
- **one-click install with every dependency**: reads each mod's own Steamodded manifest (and Thunderstore deps) and installs whatever it needs, then checks the downloaded mod's manifest again for anything the index missed
- **install from a link**: paste any github repo or .zip url
- **fresh versions**: the old index stopped updating in sept 2026, so the action re-checks each mod's github for its newest release or commit
- **installed tab**: toggle mods on/off (uses Steamodded's own `.lovelyignore`, so it matches the in-game menu), remove, update one or all
- **sets up the game for you**: finds Balatro through Steam (windows, mac, linux/proton) and installs the Lovely injector
- **modpacks**: build a pack from your installed mods or by hand, install it in one go, and share it as a short `BMM1-...` code or a `.bmmpack` file
- **profiles**: separate mod setups, each with its own save slots
- **save backups**: automatic before installs (and on demand), restore any of the last 30
- **play vanilla** with one click, without touching your mods
- **crash helper**: reads lovely's log after a crash and points at the mod that likely caused it
- **conflict warnings** before you install mods that don't get along
- **mod settings editor** for Steamodded mod configs
- **favorites** plus "fresh this week" and "most downloaded" views
- **auto-update mods** on launch (optional), and the app updates itself
- **one-click install links**: `balatro-mod-menu://install?url=...` opens the app and asks before installing
- **no servers to shut down**: the mod list is a static `index.json` rebuilt by a github action every 6 hours, with a direct fallback to the index repo. the repo has to be public for the app to download it. add a personal access token as the `INDEX_TOKEN` secret to refresh faster than the built-in token allows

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

bump the version in `src-tauri/tauri.conf.json`, then run the release workflow from the actions tab (or push a tag like `v0.1.0`). it builds installers for windows, mac and linux into a draft github release. publish the draft so the in-app updater sees it.

the updater checks `releases/latest/download/latest.json`, and releases are signed: add the private key as the `TAURI_SIGNING_PRIVATE_KEY` repo secret (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if it has one). the public key is in `tauri.conf.json`.

## license

MIT
