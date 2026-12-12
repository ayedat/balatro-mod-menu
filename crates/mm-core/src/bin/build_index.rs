//! Builds the `index.json` the app downloads. Run by CI every few hours.
//!
//! 1. reads a checkout of the community Balatro Mod Index
//! 2. carries over what earlier runs learned (from `--previous`)
//! 3. re-checks the stalest mods on github for new versions + manifest deps
//! 4. finds balatro mods on github that the index doesn't have
//!
//! Github calls need `GITHUB_TOKEN` in the env and stop before the rate limit
//! runs out; whatever isn't refreshed this run gets refreshed next time.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;

use futures::StreamExt;
use mm_core::github::{self, Github};
use mm_core::index;
use mm_core::model::{ModEntry, ModIndex, Source};

struct Args {
    bmi: PathBuf,
    bmi_repo: String,
    out: PathBuf,
    thumbs: Option<PathBuf>,
    previous: Option<PathBuf>,
    refresh: usize,
    discover: usize,
    since: String,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        bmi: PathBuf::new(),
        bmi_repo: "skyline69/balatro-mod-index".into(),
        out: PathBuf::from("index.json"),
        thumbs: None,
        previous: None,
        refresh: 0,
        discover: 0,
        since: "2024-06-01".into(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut val = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--bmi" => a.bmi = val()?.into(),
            "--bmi-repo" => a.bmi_repo = val()?,
            "--out" => a.out = val()?.into(),
            "--thumbs" => a.thumbs = Some(val()?.into()),
            "--previous" => a.previous = Some(val()?.into()),
            "--refresh" => a.refresh = val()?.parse().map_err(|_| "--refresh takes a number")?,
            "--discover" => a.discover = val()?.parse().map_err(|_| "--discover takes a number")?,
            "--since" => a.since = val()?,
            _ => return Err(format!("unknown flag {flag}")),
        }
    }
    if a.bmi.as_os_str().is_empty() {
        return Err(
            "usage: build-index --bmi <checkout> [--bmi-repo o/r] [--out f] [--thumbs f] \
                    [--previous f] [--refresh N] [--discover N] [--since YYYY-MM-DD]"
                .into(),
        );
    }
    Ok(a)
}

/// Fields learned from github that the index checkout doesn't have.
fn carry_over(e: &mut ModEntry, prev: &ModEntry) {
    if prev.checked_at.is_none() {
        return;
    }
    e.version = prev.version.clone();
    e.download_url = prev.download_url.clone();
    e.updated_at = prev.updated_at.or(e.updated_at);
    e.deps = prev.deps.clone();
    e.conflicts = prev.conflicts.clone();
    e.checked_at = prev.checked_at;
    for id in &prev.mod_ids {
        if !e.mod_ids.contains(id) {
            e.mod_ids.push(id.clone());
        }
    }
}

/// Indices into `mods.chain(found)` ordered by refresh priority: Steamodded
/// first, then never-checked / stalest first, capped at `limit`.
fn refresh_order(mods: &[ModEntry], found: &[ModEntry], limit: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..mods.len() + found.len()).collect();
    let checked = |i: usize| {
        if i < mods.len() {
            mods[i].checked_at
        } else {
            found[i - mods.len()].checked_at
        }
    };
    let is_core = |i: usize| i < mods.len() && mods[i].id == index::STEAMODDED_ID;
    order.sort_by_key(|&i| (!is_core(i), checked(i).unwrap_or(0)));
    order.truncate(limit);
    order
}

#[tokio::main]
async fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };

    let thumbs: HashSet<String> = args
        .thumbs
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            l.strip_prefix("mods/")?
                .strip_suffix("/thumbnail.jpg")
                .map(String::from)
        })
        .collect();
    let mut mods =
        index::build_from_bmi_dir(&args.bmi, &args.bmi_repo, &thumbs).unwrap_or_else(|e| {
            eprintln!("can't read the index checkout: {e}");
            std::process::exit(1);
        });
    println!("{} mods from the index checkout", mods.len());

    // what earlier runs learned
    let previous: Vec<ModEntry> = args
        .previous
        .as_ref()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<ModIndex>(&b).ok())
        .map(|i| i.mods)
        .unwrap_or_default();
    let prev_by_id: HashMap<&str, &ModEntry> =
        previous.iter().map(|m| (m.id.as_str(), m)).collect();
    for e in &mut mods {
        if let Some(p) = prev_by_id.get(e.id.as_str()) {
            carry_over(e, p);
        }
    }
    // keep earlier github finds, unless the index has since picked them up
    let builtins = index::builtin_entries();
    let in_index: HashSet<String> = mods
        .iter()
        .chain(builtins.iter())
        .flat_map(|m| [Some(m.download_url.as_str()), m.repo.as_deref()])
        .flatten()
        .filter_map(github::repo_key)
        .collect();
    let mut found: Vec<ModEntry> = previous
        .iter()
        .filter(|m| m.source == Source::Github)
        .filter(|m| {
            m.repo
                .as_deref()
                .and_then(github::repo_key)
                .is_none_or(|k| !in_index.contains(&k))
        })
        .cloned()
        .collect();
    println!(
        "{} carried over from the last run, {} github finds kept",
        prev_by_id.len(),
        found.len()
    );

    let token = std::env::var("GITHUB_TOKEN")
        .ok()
        .filter(|t| !t.trim().is_empty());
    if token.is_none() && (args.refresh > 0 || args.discover > 0) {
        eprintln!("no GITHUB_TOKEN set, skipping github checks");
    }
    if let Some(token) = token {
        let gh = Github::new(Some(token));

        if args.discover > 0 && gh.budget_left() {
            let mut known: HashSet<String> = in_index.clone();
            for m in &found {
                for url in [Some(m.download_url.as_str()), m.repo.as_deref()]
                    .into_iter()
                    .flatten()
                {
                    if let Some(k) = github::repo_key(url) {
                        known.insert(k);
                    }
                }
            }
            let new = github::discover(&gh, &known, args.discover, &args.since).await;
            println!("found {} new mods on github", new.len());
            found.extend(new);
        }

        // refresh the ones checked longest ago (never-checked first, Steamodded always)
        let order = refresh_order(&mods, &found, args.refresh);
        let mut refs: Vec<Option<&mut ModEntry>> =
            mods.iter_mut().chain(found.iter_mut()).map(Some).collect();
        let targets: Vec<&mut ModEntry> = order
            .into_iter()
            .filter_map(|i| refs.get_mut(i).and_then(Option::take))
            .collect();
        let refreshed = futures::stream::iter(targets)
            .map(|e| {
                let gh = &gh;
                async move { gh.budget_left() && github::refresh_entry(gh, e).await.is_ok() }
            })
            .buffer_unordered(6)
            .filter(|ok| std::future::ready(*ok))
            .count()
            .await;
        println!("refreshed {refreshed} mods from github");
    }

    let idx = index::combine(vec![mods, found, builtins]);
    if let Some(parent) = args.out.parent()
        && !parent.as_os_str().is_empty()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        eprintln!("can't create output directory {}: {e}", parent.display());
        std::process::exit(1);
    }
    // Stream to a sibling temp file, then rename, so a crash cannot truncate a previous index.
    let tmp_name = args
        .out
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("index.json");
    let parent = args
        .out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let tmp = parent.join(format!(".{tmp_name}.{}.tmp", std::process::id()));
    let write_res = (|| -> std::io::Result<()> {
        let file = std::fs::File::create(&tmp)?;
        let mut writer = std::io::BufWriter::with_capacity(64 * 1024, file);
        serde_json::to_writer(&mut writer, &idx).map_err(std::io::Error::other)?;
        writer.flush()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        eprintln!("can't write {}: {e}", args.out.display());
        std::process::exit(1);
    }
    if let Err(e) = std::fs::rename(&tmp, &args.out) {
        let _ = std::fs::remove_file(&tmp);
        eprintln!("can't write {}: {e}", args.out.display());
        std::process::exit(1);
    }
    println!("wrote {} mods to {}", idx.mods.len(), args.out.display());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carry_over_preserves_conflicts_deps_and_mod_ids() {
        let mut fresh = ModEntry {
            id: "bmi:a@b".into(),
            version: "1.0".into(),
            download_url: "https://example.com/old.zip".into(),
            mod_ids: vec!["Base".into()],
            ..Default::default()
        };
        let prev = ModEntry {
            id: "bmi:a@b".into(),
            version: "2.0".into(),
            download_url: "https://example.com/new.zip".into(),
            updated_at: Some(1234),
            deps: vec!["Steamodded".into()],
            conflicts: vec!["BadMod".into()],
            mod_ids: vec!["Base".into(), "Alias".into()],
            checked_at: Some(9999),
            ..Default::default()
        };
        carry_over(&mut fresh, &prev);
        assert_eq!(fresh.version, "2.0");
        assert_eq!(fresh.deps, vec!["Steamodded"]);
        assert_eq!(fresh.conflicts, vec!["BadMod"]);
        assert_eq!(fresh.mod_ids, vec!["Base", "Alias"]);
        assert_eq!(fresh.checked_at, Some(9999));
    }

    #[test]
    fn refresh_order_prioritizes_steamodded_then_stalest() {
        let mk = |id: &str, checked_at: Option<i64>| ModEntry {
            id: id.into(),
            checked_at,
            ..Default::default()
        };
        let mods = vec![
            mk("bmi:a@recent", Some(500)),
            mk("bmi:b@stale", Some(100)),
            mk(index::STEAMODDED_ID, Some(999)),
        ];
        let found = vec![mk("gh:x/never", None)];
        assert_eq!(refresh_order(&mods, &found, 3), vec![2, 3, 1]);
    }
}
