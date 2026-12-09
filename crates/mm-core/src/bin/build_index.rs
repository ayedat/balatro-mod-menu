//! Builds `index.json` from a local checkout of the community mod index.
//! Run by CI: `build-index <index-checkout> <owner/repo> <out.json> [thumbs.txt]`
//! `thumbs.txt` lists paths like `mods/A@B/thumbnail.jpg`, for checkouts that skip images.

use std::collections::HashSet;

use mm_core::index;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if !(4..=5).contains(&args.len()) {
        eprintln!("usage: build-index <index-checkout> <owner/repo> <out.json> [thumbs.txt]");
        std::process::exit(2);
    }
    let thumbs: HashSet<String> = args
        .get(4)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("mods/")?.strip_suffix("/thumbnail.jpg").map(String::from))
        .collect();
    let mods = match index::build_from_bmi_dir(std::path::Path::new(&args[1]), &args[2], &thumbs) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("failed: {e}");
            std::process::exit(1);
        }
    };
    let idx = index::combine(vec![mods, index::builtin_entries()]);
    let json = serde_json::to_vec(&idx).expect("serialize");
    std::fs::write(&args[3], json).expect("write output");
    println!("wrote {} mods to {}", idx.mods.len(), args[3]);
}
