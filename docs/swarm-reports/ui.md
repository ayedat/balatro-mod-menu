# UI swarm report

Branch: `swarm/ui`. No pushes, tags, releases, or edits to the release workflow, signing keys, updater pubkey, or version numbers. Worker branches and their worktrees were left untouched.

## Merges

The four worker branches were already merged into this checkout when this pass started. Each was re-checked with `git log swarm/ui..<branch>` (empty) and a diff against `swarm/ui` (the branch only lacks the other workers' files, nothing unique was dropped).

| Commit | Branch | What landed |
| --- | --- | --- |
| `397881d` | `swarm-design-system-fb795690` | Tokens, button/chip/banner/skeleton utilities, reduced motion, `:where()` form controls so component CSS can override them |
| `3bd3203` | `swarm-browse-shell-3ae2af8a` | Shell, tabs, header task line, browse filters, mod cards, pixel-art thumbs only when the source is small |
| `2f45d82` | `swarm-detail-modals-9ca31bce` | Mod detail, config dialog, deep-link dialog, shared modal focus trap / scroll lock / stacked Escape |
| `d9fc708` | `swarm-manage-views-4e35367a` | Installed, modpacks, and settings screens |

## Finishing pass

The merged UI was already the Balatro card-table look. This pass closed the gaps that were still rough in use.

- **Refresh failures.** A failed reload used to set `indexError` and then hide it whenever an older index was still on screen. Browse now shows a warning banner with Try again. The toast fires only when that banner is not on screen (other tabs, or Settings saving a new index URL). Overlapping reloads ignore the stale response, so a slow failure cannot paint an error over a newer success.
- **Update all.** The bar used `(current - 1) / total`, so it never matched the "2 / 5" label and the last item never filled it. It now tracks `current / total`. Per-mod "Installed …" toasts during the batch are suppressed; warnings (missing deps, conflicts) still appear, and one summary toast closes the run. An update that is already in flight is not counted as a failure, and Update all stays disabled while one of those mods is busy. A single update toast says "Updated" instead of "Installed".
- **Modpack installs** use the header task line (`app.track`) as well as the button spinner.
- **Contrast.** White text on the old bright red (`#e5484d`) and blue (`#4b9cf5`) fills was under 4.5:1. Filled red/blue buttons, selected chips, count badges, and the skip link use darker fills (`--fill-red` `#c43238`, `--fill-blue` `#1a56a3`, with lighter tops that still clear 4.5:1). Hover on those buttons does not use `brightness()`, which would have pushed them back under the line. Gold and green buttons keep dark text. `--red` and `--blue` are unchanged for icons, borders, and glows.
- **Toasts** move up while the task pill is showing so the two do not sit on the same bottom edge.
- **Remove / delete confirms** focus Cancel, restore focus to the trigger, close on Escape, and the installed row's other controls are `inert` while the confirm is open.

## Files

Finishing pass:

- `src/lib/state.svelte.ts` — index request generation, toast policy, `track`, update-all progress and summary
- `src/lib/BrowseView.svelte` — stale-index banner
- `src/lib/InstalledView.svelte` — progress math, confirm focus, inert row
- `src/lib/ModpacksView.svelte` — task tracking, confirm focus
- `src/lib/Toasts.svelte` — lift above the task pill
- `src/lib/SettingsView.svelte` — progress name, explicit button types
- `src/app.css` — fill tokens and button/chip/badge contrast
- `src/routes/+page.svelte` — shared progress fraction, refresh toast only off Browse, skip-link contrast
- `docs/swarm-ui/browse-after.png`, `docs/swarm-ui/browse-narrow-after.png`

Earlier merged work (already on the branch) touches `src/app.css`, `src/app.html`, the views under `src/lib/`, `src/routes/+page.svelte`, and the before screenshots in `docs/swarm-ui/`.

## Verification

From the repo root, after the finishing pass:

- `pnpm install --frozen-lockfile` — lockfile already matched
- `pnpm check` — 0 errors, 0 warnings
- `pnpm build` — client and static adapter succeeded
- `cargo test --workspace` — 37 mm-core tests passed
- `cargo clippy --workspace --all-targets -- -D warnings` — clean

No Rust changed, so no new Rust tests. A reviewer read the finishing diff and the four bugs they found (stale reload race, double alert, confirm focus, update-all false failure) are fixed in this pass.

Screenshots were taken with headless Edge against `pnpm dev` and a temporary `static/dev-index.json` (deleted, not committed). Desktop 1440×960 and 720×900. The mock has no URL for other tabs, so Installed, Modpacks, and Settings were not re-shot; those screens are the merged worker commits.

## Risks and left undone

- Single-mod installs are still a spinner plus the header task line. The backend does not report byte progress, and this pass did not add any.
- Darker red and blue fills are a small shift from the brighter chip color. They are limited to controls that put white text on the fill.
- Update all no longer toasts every successful mod. A batch that also hits missing dependencies still toasts those warnings, then the summary.
- Other tabs were not screenshotted in this pass.
