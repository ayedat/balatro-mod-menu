# Balatro Mod Menu — Performance Overhaul Swarm Report

**Branch:** `swarm/perf`  
**Baseline commit:** `a203303` (`readme: mac builds are available`)  
**Integrated commit (pre-report):** `7c19ba4` (26 commits across 5 worker branches, 0 merge conflicts)  
**Scope:** Strictly performance across Rust core (`mm-core`), Tauri IPC backend (`src-tauri`), and Svelte 5 frontend (`src/`). Zero UI/visual design changes, zero behavior regressions, zero new dependencies, zero new network hosts/telemetry, and zero forbidden files touched.

---

## 1. Headline Before → After Metrics

All measurements below clearly note their source methodology: **Vite build outputs** (`pnpm build` on `a203303` vs `7c19ba4`), **Rust `--release` benchmarks** (`cargo test -p mm-core --release ... -- --ignored --nocapture`), **Rust `src-tauri` benchmarks** (`cargo test -p balatro-mod-menu`), **JS microbenchmarks** (1,500 synthetic mods), or **static/template analysis**.

| Area / Metric | Method | Before (`a203303`) | After (`7c19ba4`) | Improvement |
|---|---|---:|---:|---:|
| **Initial startup JS** (manifest import graph) | `pnpm build` (Vite output) | 239.41 kB raw / 84.26 kB gz | **129.58 kB raw / 50.66 kB gz** | **-45.9% raw / -39.9% gz** |
| **App/page initial JS** (`nodes/2` + `state` + `updater` + `Thumb`) | `pnpm build` (Vite output) | 149.72 kB raw / 48.93 kB gz | **39.70 kB raw / 15.26 kB gz** | **-73.5% raw / -68.8% gz** |
| **`nodes/2.js` main page chunk** | `pnpm build` (Vite output) | 149.72 kB raw / 48.93 kB gz | **19.73 kB raw / 7.45 kB gz** | **-86.8% raw / -84.8% gz** |
| **Initial startup CSS** (`0` + `2` + `Thumb`) | `pnpm build` (Vite output) | 19.50 kB raw / 4.56 kB gz | **8.36 kB raw / 2.84 kB gz** | **-57.1% raw / -37.7% gz** |
| **Startup local IPC calls** (warm cache) | Code path audit | 7 calls (6 local + `lovely_latest`) | **1 call (`bootstrap`)** (+ idle `lovely_latest`) | **-85.7% round trips** |
| **Blocking sync Tauri commands / Tokio worker blocking calls** | Code path audit | 25 sync / 9 async-worker | **0 / 0** (all offloaded to `spawn_blocking`) | **100% eliminated** |
| **`BrowseView` mounted cards** (scrolled through 1,000 mods, 1280×800) | Template DOM analysis | 1,000 cards (~15,000 nodes) | **35 cards (~525 nodes)** | **-96.5% DOM nodes** |
| **`InstalledView` mounted rows** (300 mods) | Template DOM analysis | 300 `<li>` (~3,000 nodes) | **~25 `<li>` (~250 nodes)** | **-91.7% DOM nodes** |
| **Thumbnail observers / max concurrent fetches** | Code path audit | 1 per card / unbounded | **1 shared IO / max 6** (viewport-first + LRU) | **O(N) → O(1) observers** |
| **JS filter+sort** (`query='joker'`, `sort=name`, 1,500 mods) | JS microbenchmark | 0.412 ms (1.116 ms w/ Proxy) | **0.052 ms** | **7.9× – 21.3× faster** |
| **JS `findByModId`** (20 lookups, 1,500 mods) | JS microbenchmark | 2.077 ms | **0.0038 ms** | **543.7× faster** |
| **JS `compact()`** (×1,500 calls) | JS microbenchmark | 53.175 ms | **1.370 ms** | **38.8× faster** |
| **Tauri `paths()`** (×100 calls) | Rust unit benchmark | 34.423 ms | **26.5 µs** | **1,299× faster** |
| **Tauri `settings()`** (×10,000 reads, 100 favorites) | Rust unit benchmark | 102.264 ms | **565.1 µs** | **181× faster** |
| **Tauri `ModIndex` lookup** (×10,000 across 1,000 mods) | Rust unit benchmark | 34.597 ms | **2.275 ms** | **15.2× faster** |
| **Tauri auto-backup recency check** (×100 calls) | Rust unit benchmark | 68.585 ms | **6.1 µs** | **11,243× faster** |
| **Tauri startup assembly** (×20, 20 mods + 1,000-mod index) | Rust unit benchmark | 85.727 ms | **51.294 ms** | **-40.2%** |
| **Rust `parse_thunderstore`** (600 pkgs × 15 vers, 4.45 MB) | Rust `--release` bench | 17.70 ms | **3.00 ms** | **5.9× faster (-83.1%)** |
| **Rust `parse_bmi + summarize`** (1,000 entries) | Rust `--release` bench | 8.03 ms | **2.00 ms** | **4.0× faster (-75.1%)** |
| **Rust `combine`** (1,200 entries w/ dups) | Rust `--release` bench | 3.40 ms | **1.70 ms** | **2.0× faster (-50.0%)** |
| **Rust `find_by_mod_id`** (100 queries / 1,000 mods) | Rust `--release` bench | 45.41 ms | **1.43 ms** (linear) / **6.7 µs** (`ModLookup`) | **31.8× / 6,778× faster** |
| **Rust `check_deps`** (50 × 8 deps / 1,000 mods) | Rust `--release` bench | 101.97 ms | **4.62 ms** (batch) / **75.2 µs** (`ModLookup`) | **22.1× / 1,356× faster** |
| **Rust `installed_names + find_manifest`** (30 dirs × 40 files) | Rust `--release` bench | 103.41 ms | **5.06 ms** | **20.4× faster (-95.1%)** |
| **Rust `github` hot paths** (1,000 URLs + 1,000 `pick_asset`) | Rust `--release` bench | 2.00 ms | **0.26 ms** | **7.7× faster (-87.0%)** |
| **Rust `install_pack`** (8 mods @ 35 ms loopback RTT) | Rust `--release` bench | 782.41 ms | **196.92 ms** | **3.97× faster (-74.8%)** |
| **Rust `install_with_deps`** (8 mods @ 35 ms loopback RTT) | Rust `--release` bench | 781.40 ms | **269.63 ms** | **2.90× faster (-65.5%)** |
| **Rust `list_installed` / `with_dependencies` / `conflicts_for`** (80 mods) | Rust `--release` bench | 18.16 / 55.19 / 43.27 ms | **8.90 / 21.51 / 14.70 ms** | **2.04× / 2.57× / 2.94×** |
| **Rust `saves::last_crash`** (5 MB log, 60 mods, clean / crash) | Rust `--release` bench | 22.43 / 30.50 ms | **4.38 / 18.44 ms** | **5.12× / 1.65×** |
| **Rust `saves::backup_to` / `restore_from`** (1.5 MB saves) | Rust `--release` bench | 16.19 / 46.75 ms | **6.35 / 31.86 ms** | **2.55× / 1.47×** |
| **Rust `luatable::parse` / `to_source`** (47 KB Lua table) | Rust `--release` bench | 0.777 / 0.893 ms | **0.378 / 0.111 ms** | **2.06× / 8.05×** |
| **Unit tests passing** (`cargo test --workspace`) | CI test run | 37 passed (`mm-core` only) | **67 passed** (+5 ignored benches) | **+30 new unit tests** |

---

## 2. Per-Area Breakdown

### 2.1 Rust Core — Index Loading, Caching, Parsing & Dependency Resolution (`rust-index`)

- **Merge commit:** `1a50a56`  
- **Commits:** `9416808`, `30e6b1d`, `e95a958`, `5f2fc61`  
- **Files modified (6):**
  - `crates/mm-core/src/model.rs`
  - `crates/mm-core/src/manifest.rs`
  - `crates/mm-core/src/index.rs`
  - `crates/mm-core/src/github.rs`
  - `crates/mm-core/src/modpack.rs`
  - `crates/mm-core/src/bin/build_index.rs`
- **What & why:**
  - **O(1) Lookup & Manifest Scanning (`model.rs`, `manifest.rs`):** Added zero-clone `ModLookup<'a>` and owned `Send + Sync` `IndexedModIndex` with lazy `OnceLock` normalized mod-id/title/folder maps preserving exact `Source`-rank tie-breaking (`Bmi < Github < Thunderstore < other`). Eliminated double `read_dir` and per-asset `stat` syscalls in `find_manifest` via `DirEntry::file_type()`, added zero-alloc `skip_json`, `is_ignored`, `dep_name_str`, `dep_alternatives_iter`, `eq_normalized_mod_name`, direct-parse fast path in `parse_manifest`/`parse_manifest_bytes`, single-pass zero-alloc `find_by_mod_id` with rank-0 early exit, and batch O(N) `check_deps` + O(D) `check_deps_with_lookup`.
  - **Streaming Parsing & Atomic ETag/SWR Caching (`index.rs`):** Replaced full Thunderstore `Vec<TsVersion>` deserialization with a streaming `SeqAccess` visitor (`TsVersionsSummary`) that deserializes only `versions[0]` in full and sums `downloads` across historical versions `1..N` with zero `String`/`Vec` allocations while immediately dropping deprecated/NSFW/lovely packages. Added byte-slice `lenient_json`, in-place `summarize`, ASCII fast-path `parse_date`, zero-clone `combine`, and `install_plan_with_lookup`. Implemented atomic streaming JSON disk cache (`atomic_write_json` using `BufWriter` + PID/counter temp file + Windows-safe rename/fallback cleanup), `load_cache_with_freshness`, and conditional HTTP `If-None-Match`/`If-Modified-Since` revalidation (`fetch_all_conditional` wired into `fetch_all` with full 304, partial 304, URL invalidation, corrupt-cache retry, and `spawn_blocking` JSON parsing).
  - **GitHub, Modpack & Index Builder Hot Paths (`github.rs`, `modpack.rs`, `bin/build_index.rs`):** Added zero-alloc `parse_repo_str`, single-alloc `repo_key`, `pick_asset`, `Github::with_client`, borrowed `SlimModpack`/`SlimPackMod` streaming straight into `DeflateEncoder` in `modpack::to_code`, zero-copy `modpack::parse` fast path, `resolve_with_lookup`, atomic `save_in`, and buffered output writing in `build_index.rs`.
- **Before → After (`--release` median, `run_all_benchmarks` on `a203303` → `1a50a56`):**
  - `parse_thunderstore` (600×15, 4.45 MB): 17.70 ms → **3.00 ms** (5.9×)
  - `parse_bmi + summarize` (1,000 entries): 8.03 ms → **2.00 ms** (4.0×)
  - `combine` (1,200 entries): 3.40 ms → **1.70 ms** (2.0×)
  - `find_by_mod_id` (100 queries / 1,000 mods): 45.41 ms → **1.43 ms** linear / **6.7 µs** via `ModLookup` (31.8× / 6,778×)
  - `check_deps` (50×8 deps / 1,000 mods): 101.97 ms → **4.62 ms** batch / **75.2 µs** via `check_deps_with_lookup` (22.1× / 1,356×)
  - `installed_names + find_manifest` (30 dirs × 40 files): 103.41 ms → **5.06 ms** (20.4×)
  - `github` hot paths (1,000 URLs + 1,000 `pick_asset`): 2.00 ms → **0.26 ms** (7.7×)
  - `modpack::resolve` (100 mods / 1,000-mod index): 67.0 µs → **1.4 µs** via `resolve_with_lookup` (~48×)
  - `install_plan_with_lookup` (100 plans / 1,000 mods): 0.28 ms → **0.21 ms** (`ModLookup::new`: 14.8 µs)
  - `save_cache_to` atomic (1,000 mods): **3.08 ms** | `load_cache_with_freshness_from`: **2.75 ms** (vs 5.74 ms baseline `cache_load`)

---

### 2.2 Rust Core — Parallel Downloads, Streaming Unzip & Filesystem/Config Hot Paths (`rust-install`)

- **Merge commit:** `7c19ba4`  
- **Commits:** `cf363fa`, `0e56c15`, `1c6f5b5`, `f8be6a7`, `4f2ff8e`  
- **Files modified (6):**
  - `crates/mm-core/src/install.rs`
  - `crates/mm-core/src/saves.rs`
  - `crates/mm-core/src/lovely.rs`
  - `crates/mm-core/src/config.rs`
  - `crates/mm-core/src/game.rs`
  - `crates/mm-core/src/luatable.rs`
- **What & why:**
  - **Parallel Streaming Download & Install Pipeline (`install.rs`):** Added `download_to_file` streaming chunks over a bounded Tokio channel to a 64 KB `BufWriter` on a blocking thread (no full-archive RAM buffering), streaming `extract_zip_reader`/`install_zip_file` with reusable 64 KB buffer and parent-directory cache, unique `.mm-tmp` paths with empty-only cleanup (safe for concurrent installs), `shared_http_client()` with connection pooling + `tcp_nodelay`, wave-based bounded parallel download (`DEFAULT_DOWNLOAD_CONCURRENCY = 6`) + parallel extraction (`EXTRACT_CONCURRENCY = 4`, falling back to sequential on case-insensitive folder collisions) + in-memory `InstalledCache` across `install_with_deps`, `install_pack`, and `install_mods_parallel`. Optimized `list_installed` (`DirEntry::file_type()`, zero-alloc ASCII case-insensitive sort), `with_dependencies` (single manifest pass + reverse name map), `conflicts_for`, and `disable_duplicates`. Added async `spawn_blocking` wrappers (`list_installed_async`, `set_enabled_async`, `uninstall_async`).
  - **Streaming Backups & Fast Crash Analysis (`saves.rs`):** Streamed `backup_to` and `restore_from` directly to/from disk with 64 KB buffers (constant O(64 KB) RAM instead of full archive buffering) and atomic temp+rename backup creation. Eliminated `.label` disk reads during `prune`, switched `list_in` to single-pass `.label` set lookup and `Profiles::list` to `file_type()` filtering. Replaced full-log line splitting in `last_crash`/`analyze` with direct `str::find` scans that skip `list_installed` and manifest scans on clean logs or tokenless crashes, plus O(1) `HashMap` suspect resolution.
  - **Config, Steam Detection, Lovely & Lua Tables (`config.rs`, `game.rs`, `lovely.rs`, `luatable.rs`):** Atomic buffered temp+rename saves in `Settings::save_to` and `lovely::save_version`; short-circuiting Steam root/VDF detection in `game::detect` avoiding unnecessary `canonicalize`/VDF reads; `HEAD`-first redirect lookup in `lovely::latest_version`, early-exit streaming `lovely::unpack`, and `spawn_blocking` offload in `lovely::install`; zero-alloc borrowed `&str` identifiers, fast ASCII integer parsing, single-copy unescaped string slicing, and pre-sized chunked `to_source` formatting in `luatable.rs`.
- **Before → After (`--release` benchmarks on `a203303` → `rust-install`):**
  - `install_pack` (8 mods @ 35 ms RTT): 782.41 ms → **196.92 ms** (3.97×)
  - `install_with_deps` (8 mods @ 35 ms RTT): 781.40 ms → **269.63 ms** (2.90×)
  - `conflicts_for` / `with_dependencies` / `list_installed` / `disable_duplicates` (80 mods): 43.27 → **14.70 ms** (2.94×), 55.19 → **21.51 ms** (2.57×), 18.16 → **8.90 ms** (2.04×), 40.85 → **24.33 ms** (1.68×)
  - `install_zip` (350 files ~1.4 MB): 352.18 ms → **272.18 ms** (1.29×)
  - `saves::last_crash` (5 MB log, 60 mods): clean 22.43 → **4.38 ms** (5.12×), crash hit 30.50 → **18.44 ms** (1.65×)
  - `saves::backup_to` / `restore_from` (1.5 MB saves): 16.19 → **6.35 ms** (2.55×), 46.75 → **31.86 ms** (1.47×)
  - `lovely::unpack` (1.75 MB zip w/ 256 KB dll): 8.01 ms → **5.32 ms** (1.51×)
  - `luatable::parse` / `to_source` (47 KB Lua table): 0.777 → **0.378 ms** (2.06×), 0.893 → **0.111 ms** (8.05×)

---

### 2.3 Tauri Backend — Async IPC Hygiene, Caching & Batched Startup (`tauri-ipc`)

- **Merge commit:** `059b0f3`  
- **Commits:** `b65f320`, `5fa1aad`, `bc8fb82`, `19cc8eb`  
- **Files modified (1):**
  - `src-tauri/src/lib.rs`
- **What & why:**
  - **Zero-Blocking Command Layer:** Converted all 25 blocking sync commands and 9 blocking calls on Tokio async workers to `tauri::async_runtime::spawn_blocking` via `run_blocking`/`run_blocking_result` (keeping pure-memory `get_settings` lock-fast via `Arc<Settings>`). Added dedicated `settings_save_lock` to serialize concurrent `save_settings` disk writes + in-memory updates.
  - **Shared In-Memory Caches & Selective Invalidation:** Added `Arc<Settings>`, generation-guarded `paths_cache` (`paths_gen` + `paths_detect_lock`, 5 s negative-hit TTL, auto-redetect if cached game exe disappears), O(1) `CachedIndex` (`HashMap<String, usize>` preserving first-match order), bounded 256-entry `(mod_id, version)` description cache, 15-min `lovely_latest` cache, and `last_backup_at` timestamp cache skipping directory scans within the 10-min auto-backup cooldown. Selective invalidation in `apply_saved_settings` ensures favorite/auto-update changes never flush paths, index, or descriptions.
  - **Batched Startup & Pre-warming:** Added additive `bootstrap` (parallel blocking-pool `status`, `settings`, `installed`, `profiles`, `crash`, `cached_index`, `index_fresh` in 1 IPC call, 0 network wait) and `load_cached_index` commands alongside `.setup()` background pre-warming of Steam paths and on-disk index cache. Added `index_fetch_lock` singleflight dedup, `index_disk_lock`, and background `save_cache` with `Arc::ptr_eq` staleness check. All 34 existing commands stay 100% backwards-compatible.
- **Before → After (`cargo test -p balatro-mod-menu` benchmarks):**
  - Blocking sync commands / Tokio worker blocking calls: 25 / 9 → **0 / 0**
  - Startup local IPC calls / `game::detect` calls: 6 / 3 → **1 / 1** (0 when pre-warmed)
  - `paths()` ×100: 34.423 ms → **26.5 µs** (1,299×)
  - `ModIndex` lookup ×10,000 (1,000 mods): 34.597 ms → **2.275 ms** (15.2×)
  - `settings()` ×10,000 (100 favorites): 102.264 ms → **565.1 µs** (181×)
  - Startup data assembly ×20 (20 mods + 1k index): 85.727 ms → **51.294 ms** (-40.2%)
  - Auto-backup recency check ×100: 68.585 ms → **6.1 µs** (11,243×)
  - `save_cache` JSON serialize (1,000 mods / 422 KB): 15.306 ms → **0 ms** on `load_index` return path

---

### 2.4 Frontend — Startup Code-Splitting, Svelte 5 Reactivity & IPC Hygiene (`fe-state`)

- **Merge commit:** `f073ee7` (fast-forward)  
- **Commits:** `14c09e9`, `ff733c6`, `3f361ff`, `01ef3fc`, `f073ee7`  
- **Files modified (7):**
  - `src/lib/markdown.ts`
  - `src/lib/types.ts`
  - `src/lib/api.ts`
  - `src/lib/mock.ts`
  - `src/lib/state.svelte.ts`
  - `src/lib/updater.svelte.ts`
  - `src/routes/+page.svelte`
- **What & why:**
  - **Code-Splitting & Deferred Non-Critical Work (`+page.svelte`, `markdown.ts`, `updater.svelte.ts`):** Removed static imports of `marked` (57.45 kB) and `dompurify` (30.46 kB) from startup (`preloadMarkdown()` + `renderMarkdownAsync()` + backwards-compatible sync `renderMarkdown()` + 48-entry LRU cache). Lazy-loaded `InstalledView`, `ModpacksView`, `SettingsView`, `ModDetail` (in parallel with `preloadMarkdown()`), `DeepLinkDialog`, `CrashBanner`, `UpdateBanner`, and `LovelyCard` using `$state.raw` component refs with hover/focus tab prefetching. Deferred `updater.scheduleCheck()` and deep-link plugin registration until after first paint / idle.
  - **Svelte 5 `$state.raw`, Batched Startup & Pre-Indexed Selectors (`state.svelte.ts`, `api.ts`, `types.ts`, `mock.ts`):** Switched large immutable snapshots (`index`, `installed`, `status`, `settings`, `profiles`, `crash`, `toasts`, `updater.update`) to `$state.raw` (keeping `busy` deeply reactive for per-mod button granularity). Cached dynamic `@tauri-apps/api/core` / `mock` imports, added in-flight IPC deduplication, 64-entry `getDescription` LRU cache, and cloned `getSettings` cache (`primeSettingsCache`). Wired single-IPC `bootstrap` with stale-while-revalidate background `loadIndex` (monotonic `#indexReqId` guard) and fallback to `Promise.all`. Eliminated redundant full-folder `list_installed`/`profiles_list` refetches on `setEnabled`, `uninstall`, `createProfile`, and `updateAll` (N+1 instead of 2N). Built `IndexCache` (lazy O(1) `findByModId`, pre-normalized `searchText`, cached pre-sorted buckets, memoized `filterMods`), hoisted `Intl.NumberFormat` in `compact()` and `TIME_UNITS` in `timeAgo()`.
- **Before → After:**
  - **Combined `pnpm build` on `7c19ba4`:** `nodes/2.js` 149.72 → **19.73 kB** raw (48.93 → **7.45 kB** gz); total initial startup JS 239.41 → **129.58 kB** raw (**-45.9%**) / 84.26 → **50.66 kB** gz (**-39.9%**); initial CSS 19.50 → **8.36 kB** raw (**-57.1%**) / 4.56 → **2.84 kB** gz (**-37.7%**); **129.04 kB raw / 46.50 kB gz** deferred into lazy chunks.
  - **JS microbenchmarks (1,500 synthetic mods, 100% result parity):** `buildIndexCache` 0.712 ms one-time; `filter+sort` default 0.301 ms (1.661 ms w/ Proxy) → **0.0001 ms**; `query='joker' sort=name` 0.412 ms (1.116 ms w/ Proxy) → **0.052 ms**; `findByModId` ×20: 2.077 ms → **0.0038 ms** (543.7×); `compact()` ×1,500: 53.175 ms → **1.370 ms** (38.8×).

---

### 2.5 Frontend — Virtualized Mod Lists, Card Render Cost & Thumbnail Caching (`fe-render`)

- **Merge commit:** `66b02fd`  
- **Commits:** `d688bdd`, `2dc2df4`, `72096d9`, `eed3d82`  
- **Files modified (6):**
  - `src/lib/Thumb.svelte`
  - `src/lib/BrowseView.svelte`
  - `src/lib/InstalledView.svelte`
  - `src/lib/ModCard.svelte`
  - `src/lib/ModButton.svelte`
  - `src/lib/ModDetail.svelte`
- **What & why:**
  - **True Grid & List Virtualization (`BrowseView.svelte`, `InstalledView.svelte`):** Implemented window-scrolling responsive grid virtualization in `BrowseView` using `ResizeObserver` (`cols = floor((W + 14) / 244)` matching `minmax(230px, 1fr)` / `14px` gap), rAF-throttled viewport sync, primitive `$derived` `startRow`/`endRow` (0 DOM work on intermediate scroll frames within a row), per-row measured height cache + `window.scrollBy` delta compensation (zero visual jump), `OVERSCAN = 2` rows each side, clean scroll/height reset on filter changes, pre-sorted buckets + `WeakMap` search text cache, and keyed `{#each}`. Added automatic window virtualization in `InstalledView` above 60 mods (`OVERSCAN = 6`, clamped bottom window when list shrinks, zero overhead for ≤60 mods).
  - **Shared Thumbnail Observer, Queue & LRU Cache (`Thumb.svelte`):** Replaced per-card observers with 1 shared `IntersectionObserver` (`rootMargin: "300px 0px"`), a 2,000-entry module-level LRU `urlStatus` (`"ok"`/`"fail"`) + `hueCache` (eliminating placeholder flashes on virtual scroll-back and repeat 404 requests), a bounded `MAX_ACTIVE = 6` viewport-closest-first fetch queue with automatic cleanup on exit/unmount, `{#key src}` + event-URL guards, `decoding="async"`, `fetchpriority`, and `contain: layout style paint`.
  - **Per-Card & Detail Optimizations (`ModCard.svelte`, `ModButton.svelte`, `ModDetail.svelte`):** Collapsed 3× `app.favorites.has(mod.id)` reads into 1 boolean `$derived(fav)` in `ModCard` (favorite toggles touch 0 sibling cards), memoized `compact()`/`timeAgo()`, added `contain: layout style paint`, switched `ModButton` to reactive `class:` directives, added index-epoch-scoped 64-entry LRU rendered-HTML cache in `ModDetail`, early-exited `clashes` when `mod.conflicts` is empty, and optimized `deps` dedup with `Set`.
- **Before → After (template DOM-node & behavior analysis):**
  - `BrowseView` at 1280×800 (15 elements/card): initial 60 cards (~900 nodes) → **25 cards (~375 nodes, -58%)**; scrolled through 500 mods: 500 cards (~7,500 nodes) → **35 cards (~525 nodes, -93.0%)**; scrolled through 1,000 mods: 1,000 cards (~15,000 nodes) → **35 cards (~525 nodes, -96.5%)** (at 1920×1080: 56 cards / ~840 nodes, -94.4%).
  - `InstalledView` (300 mods): 300 `<li>` (~3,000 nodes) → **~25 `<li>` (~250 nodes, -91.7%)**.
  - `Thumb`: O(N) observers → **1 shared observer**; unbounded burst → **max 6 concurrent**; cached `"ok"` remounts synchronously (0 flash), cached `"fail"` skips `<img>` (0 repeated 404s).

---

## 3. Verification & Peer-Review Findings Fixed

### Verifier Peer-Review Edge Cases Caught & Resolved Before Merge

1. **`fe-state` (#18 → fixed in `f073ee7`):**
   - `setEnabled`: replaced full-array `prev` snapshot rollback on error (which could clobber concurrent toggles) with `await this.refreshInstalled()`.
   - `createProfile`: mirrored backend `save_current` by updating the previously active profile's `enabled` array in-memory alongside inserting the new profile.
   - `filterMods`: passed `favs ?? EMPTY_FAVS` to `filterIndexedMods` so `view !== "favorites"` never subscribes callers to `this.favorites`.
   - `loadIndex`: added monotonic `#indexReqId` guard so overlapping background/forced refreshes cannot overwrite newer data or clear `loadingIndex` prematurely.
2. **`tauri-ipc` (#32 → fixed in `19cc8eb`):**
   - `save_settings`: added dedicated `settings_save_lock: Mutex<()>` held across `settings.save()?; st.apply_saved_settings(settings);` to prevent concurrent blocking-pool write races / Windows sharing violations on rapid favorite toggles.
   - `CachedIndex::new`: switched to `by_id.entry(m.id.clone()).or_insert(i)` with duplicate-ID test coverage to preserve `ModIndex::get`'s first-match semantics.
3. **`fe-render` (#33 → fixed in `eed3d82`):**
   - `Thumb.svelte`: wrapped `<img>` in `{#key src}` and captured `e.currentTarget.getAttribute("src")` in `onload`/`onerror` so changing `mod` inside `ModDetail` while an image is in-flight cannot poison `urlStatus`/`failedUrl` for the new URL.
   - `InstalledView.svelte`: clamped `clampedTop` and `startIdx <= endIdx` so shrinking a >60-mod list while scrolled to the bottom never renders an empty window with huge top padding.
   - `ModDetail.svelte`: scoped `descHtmlCache` to the current `app.index` reference (`syncCacheEpoch`) so `app.loadIndex(true)` invalidates `"main"`-version mods cleanly.
4. **`rust-install` (#54 → fixed in `4f2ff8e`):**
   - `install.rs` (`extract_wave`): added `folders_distinct_case_insensitive` using `f.to_lowercase()` so case-colliding folders on Windows/macOS extract sequentially instead of racing on `remove_dir_all`/`rename`.
   - `install.rs` (`download_wave`): moved all error-path `std::fs::remove_file` calls into the `spawn_blocking` cleanup closure so Tokio async workers perform zero blocking FS I/O.

### CI & Guardrail Verification

All 5 CI checks pass cleanly on `swarm/perf`:

- `pnpm install --frozen-lockfile` — **PASS** (lockfile untouched)
- `pnpm check` — **PASS** (204 files, 0 errors, 0 warnings)
- `pnpm build` — **PASS** (client 468 ms, total 4.21 s; static adapter output clean)
- `cargo test --workspace` — **PASS** (**67 passed, 0 failed**, +5 `#[ignore]` release benchmarks: `balatro-mod-menu` 9/9, `mm-core` 58/58; up from 37 baseline tests = **+30 new unit tests**)
- `cargo clippy --workspace --all-targets -- -D warnings` — **PASS** (0 warnings, 0 errors)
- **Guardrail audit (`a203303..7c19ba4`):** Exactly 26 owned source files modified (+ `SWARM_REPORT.md`). Zero changes to `.github/workflows/release.yml`, `src-tauri/tauri.conf.json`, signing keys, updater endpoints, app version numbers, `Cargo.toml`, `Cargo.lock`, `package.json`, or `pnpm-lock.yaml`. Zero new network hosts or telemetry.

---

## 4. Risks, Tradeoffs & Future Opportunities Left Undone

- **No live WebView2 desktop window timing:** Benchmarks cover real production Vite bundles, Rust `--release` benchmarks (including local loopback HTTP servers for ETag/304 and parallel download/extract pipelines), and JS microbenchmarks, but no interactive Tauri WebView2 GUI process was launched to time wall-clock first paint or scroll FPS in a live desktop window. Manual smoke-testing in `pnpm tauri dev` (scrolling 1,000 mods, resizing the window, switching tabs, installing a multi-dep mod/modpack, and opening `ModDetail`) is recommended before release.
- **Unwired cross-module fast paths (optional follow-up):** Because workers operated in isolated file-ownership slices to stay conflict-free, a few complementary helpers remain available for a small follow-up pass:
  - `BrowseView.svelte` keeps its own fast pre-sorted + `WeakMap` search cache alongside `state.svelte.ts`'s `app.filterMods()` / `app.browseMods` / `app.topCategories`; both are sub-millisecond and identical in output, and can be deduplicated onto `app.filterMods()` later. Similarly, `InstalledView.svelte` can use `app.enabledCount` and `ModDetail.svelte` can use `app.enabledNormNames` and `renderMarkdownAsync`.
  - `src-tauri/src/lib.rs` can optionally adopt `mm-core`'s new `IndexedModIndex` (replacing its local `CachedIndex`), pass `cached_index` into `index::fetch_all_conditional` (avoiding a disk read on `304 Not Modified`), and expose a batched `update_all` command backed by `install::install_mods_parallel`.
- **Single-shot `install_plan` vs `install_plan_with_lookup`:** `install_plan` lazily builds a `HashMap` after 6 lookups (`lookups > 6`), which helps deep graphs but makes 100 repeated single-shot calls slower (1.94 ms) than prebuilding `ModLookup` once (`ModLookup::new` 14.8 µs + `install_plan_with_lookup` 0.21 ms). Batch callers should prefer `ModLookup` + `install_plan_with_lookup`.
- **Memory footprint tradeoff:** In-memory caches added for responsiveness are all strictly bounded (`Thumb` 2,000 URLs, `api.ts` 64 descriptions, `markdown.ts` 48 rendered entries, `ModDetail` 64 rendered entries scoped to `app.index`, `src-tauri` 256 descriptions) so peak memory stays small and predictable.
