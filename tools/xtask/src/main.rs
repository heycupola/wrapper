//! Maintainer commands. All inputs are local; network access and publication
//! live in the release workflow, not here.

mod brand;
mod docs;
mod release;
mod sites;

use anyhow::{Context, Result, bail};
use std::env;
use std::path::Path;

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let args: Vec<_> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("brand") => brand::generate(&root, args.get(1)),
        Some("package") => {
            let binary = args
                .get(1)
                .context("supply the path to the native release binary")?;
            release::package(Path::new(binary), &root.join("dist"))
        }
        Some("checksums") => release::checksums(&root.join("dist")),
        Some("formula") => release::formula(&root.join("release-metadata")),
        Some("link-preview") => sites::link_preview(&root),
        Some("docs-meta") => docs::write(&root),
        Some("check-sites") => sites::check(&root),
        _ => bail!(
            "usage: cargo xtask brand [mobile-checkout] | package <binary> | checksums | formula | link-preview | docs-meta | check-sites"
        ),
    }
}
