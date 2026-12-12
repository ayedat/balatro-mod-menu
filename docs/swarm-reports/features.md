# Features swarm report

Branch `swarm/features`. Nothing was pushed. Four features salvaged from uncommitted Antigravity worktrees (or written here, for the changelog) and finished in this checkout. Each feature is its own commit.

| Commit | Feature |
| --- | --- |
| `90e332b` | Mod health check |
| `10a2d97` | Setup backup (`.bmmbackup`) |
| `895cfbd` | Bulk actions and browse filters |
| `d7f0842` | What's new (release notes or commits) |

Worktrees were read only. They were not modified.

## 1. Mod health check

**What.** Installed → **check health** scans the current setup and lists errors, warnings, and info. Safe one-click fixes install or update Lovely, remove a duplicate Lovely DLL, install a missing mod, or enable/disable a mod. Folder problems open that mod's folder (wired once bulk folder opening landed).

**Why.** A broken setup (missing Steamodded, a disabled dependency, both Lovely DLLs, a nested unzip) is hard to see from the mod list alone.

**Files.**

- `crates/mm-core/src/diagnostics.rs` (new) and `pub mod diagnostics` in `crates/mm-core/src/lib.rs`
- `src-tauri/src/lib.rs`: `run_diagnostics`, `clean_duplicate_lovely`
- `src/lib/HealthCheckDialog.svelte` (new), `src/lib/InstalledView.svelte`
- `src/lib/api.ts`, `src/lib/mock.ts`, `src/lib/types.ts`
- `README.md` (Features → Managing your setup)

The scan stays offline. The UI passes the Lovely version it already fetched.

**Salvage.** Taken from `swarm-diagnostics-b032bb07`. Fixed a lifetime error in version comparison, an unused assignment, and a Svelte effect that would have re-run itself. The "open folder" fix originally opened the Mods folder; it now opens the specific mod folder.

## 2. Setup backup

**What.** Settings can export a `.bmmbackup` zip (mod list, enabled states, mod configs, modpacks, profiles, favorites, optional Balatro saves) and restore any subset after a preview. Game and Mods folder paths are not copied, so a backup can move to another machine. Overwriting the live save slots writes a safety save backup first. The export is revealed in the file manager, same as modpack export.

**Why.** Save backups only cover Balatro slots. Moving a whole setup meant recreating profiles, packs, and which mods are on.

**Files.**

- `crates/mm-core/src/snapshot.rs` (new) and `pub mod snapshot`
- `src-tauri/src/lib.rs`: `setup_backup_export`, `setup_backup_inspect`, `setup_backup_restore`
- `src/lib/SetupBackupSection.svelte` (new), `src/lib/SettingsView.svelte`
- `src/lib/api.ts`, `src/lib/mock.ts`, `src/lib/types.ts`
- `README.md`

**Salvage.** Taken from `swarm-snapshot-83e06c8c`. `ZipFile::name()` in zip 9 returns a `Result`; the worktree called `.to_string()` on that `Result` and would not compile. Clippy `bool_assert_comparison` in the round-trip test was fixed.

Archive reads reject `..`, absolute paths, drive prefixes, unexpected entries, and oversized payloads before anything is written.

## 3. Bulk actions and browse filters

**What.** On Installed, select mods and enable, disable, update, remove, or save them as a modpack. Filter the installed list (on, off, updates, hand-installed, search). **folders** opens Mods, Lovely logs, the game folder, or saves. Each row can open that mod's folder. Browse adds installed / not installed / needs update, "compatible only", multi-tag matching, and a "recently updated" view. The old search, source, sort, favorites, fresh-this-week, and most-downloaded controls stay.

**Why.** Turning many mods off, or finding "what I have that needs an update", was one row at a time.

**Files.**

- `crates/mm-core/src/bulk.rs` (new) and `pub mod bulk`
- `src-tauri/src/lib.rs`: `bulk_set_enabled`, `bulk_uninstall`, `open_folder`, `pack_from_folders`
- `src/lib/BulkActionBar.svelte`, `BrowseFilterBar.svelte`, `QuickFoldersMenu.svelte`, `filters.ts` (new)
- `src/lib/BrowseView.svelte`, `src/lib/InstalledView.svelte`, `src/lib/HealthCheckDialog.svelte`
- `src/lib/api.ts`, `src/lib/mock.ts`, `src/lib/types.ts`
- `README.md`

**Salvage.** Taken from `swarm-bulk-filters-a275a4fb` and merged with the health-check button already on Installed. Folder targets reject `..` and nested paths. Bulk enable/disable/remove report per-folder failures instead of stopping at the first one. Update reuses the existing install command for each selected mod that has a newer index version.

## 4. What's new

**What.** No worktree code existed (`swarm-changelog-f3ac73e8` was empty). A **what's new** control on the mod page, and a compact one next to **update** on Installed, loads GitHub release notes newer than the installed version. Mods downloaded from a branch show recent commits instead. Empty or missing release notes fall back to commits. Drafts are skipped. Bodies are comment-stripped and capped.

**Why.** The update button only showed the new version string.

**Files.**

- `crates/mm-core/src/changelog.rs` (new) and `pub mod changelog`
- `src-tauri/src/lib.rs`: `mod_changelog`
- `src/lib/WhatsNew.svelte` (new), `src/lib/ModDetail.svelte`, `src/lib/InstalledView.svelte`
- `src/lib/api.ts`, `src/lib/mock.ts`, `src/lib/types.ts`
- `README.md`

The only host is `api.github.com`, which the app already uses. Requests are made when the panel is opened, not on a timer.

## Verification

From the repo root, matching CI:

- `pnpm install --frozen-lockfile` (lockfile unchanged; no new dependencies)
- `pnpm check` (svelte-check, 0 errors)
- `pnpm build` (vite client and server builds, adapter-static wrote `build/`)
- `cargo test --workspace` (mm-core: 67 passed, including diagnostics, snapshot, bulk, and changelog)
- `cargo clippy --workspace --all-targets -- -D warnings`

The UI was not clicked in a browser. There is no browser tool in this session. `pnpm check` and `pnpm build` compile every new component, and `src/lib/mock.ts` covers the new commands for `pnpm dev`.

## Risky or left undone

- Restoring **live** save slots creates a safety backup first. Restoring **profile** save folders replaces those folders without that zip. A normal export that includes saves still backs up the live slots before writing them.
- The restore summary counts a mod as "applied" even when its enabled state already matched. The switches still end up correct.
- "Needs update" and health-check "outdated" use the same rule as the existing update list: any version string difference counts, including a locally newer build.
- If a branch-tracked mod's installed commit is not in the first page of commits GitHub returns, what's new shows the newest commits anyway, which can include ones already installed.
- Installing missing mods during a restore uses the existing installer and therefore the network. Unlisted mods are skipped and named in the report.
- Not done, on purpose: no new hosts, no telemetry, no release-workflow or version or signing changes, no push.

## Merge into main

Re-integrated onto `origin/main` after the bug, performance, and UI passes. New Tauri commands use `spawn_blocking`, the filesystem mutation lock (Lovely DLL cleanup uses the Lovely lock), path validation, and the cached settings/index. Browse and Installed filters and bulk selection run on the full filtered list, then the existing virtualized windows render a slice. Feature screens use the design tokens and the shared modal focus trap.
