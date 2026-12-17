//! Offline check of generated pages, including cross-site links. Both
//! generators emit quoted attributes. No HTTP server or external requests.

use anyhow::{Context, Result, ensure};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use url::Url;

fn pages(path: &Path, html: &mut HashMap<PathBuf, String>) -> Result<()> {
    for entry in fs::read_dir(path)? {
        let file = entry?.path();
        if file.is_dir() {
            pages(&file, html)?;
        } else if file.extension().is_some_and(|s| s == "html") {
            html.insert(file.clone(), fs::read_to_string(file)?);
        }
    }
    Ok(())
}

pub fn check(root: &Path) -> Result<()> {
    let web = root.join("apps/web/public");
    let docs = root.join("apps/docs/book");
    let installer = fs::read(root.join("apps/cli/scripts/install.sh"))?;
    for name in ["install", "install.sh"] {
        ensure!(
            fs::read(web.join(name))? == installer,
            "{name} differs from CLI script"
        );
    }
    for file in [web.join("og.png"), docs.join("og-docs.png")] {
        let bytes = fs::read(&file).with_context(|| file.display().to_string())?;
        ensure!(
            bytes.get(16..24) == Some(&[0, 0, 4, 176, 0, 0, 2, 118]),
            "expected 1200×630: {}",
            file.display()
        );
    }
    let mut html = HashMap::new();
    for dir in [&web, &docs] {
        ensure!(
            dir.join("index.html").is_file(),
            "build {} first",
            dir.display()
        );
        pages(dir, &mut html)?;
    }
    let mut verified = 0;
    for (file, page) in &html {
        let (dir, domain) = if file.starts_with(&web) {
            (&web, "wrapper.sh")
        } else {
            (&docs, "docs.wrapper.sh")
        };
        let mut base = Url::parse(&format!("https://{domain}/"))?;
        base.set_path(file.strip_prefix(dir)?.to_str().context("non-UTF-8 URL")?);
        for key in [" href=\"", " src=\"", " property=\"og:image\" content=\""] {
            for attr in page.split(key).skip(1) {
                let Some((raw, _)) = attr.split_once('"') else {
                    continue;
                };
                if raw.is_empty() || raw.starts_with("data:") {
                    continue;
                }
                let url = base.join(raw)?;
                let dir = match url.host_str() {
                    Some("wrapper.sh" | "www.wrapper.sh") => &web,
                    Some("docs.wrapper.sh") => &docs,
                    _ => {
                        ensure!(key == " href=\"", "external resource on {base}: {raw}");
                        continue;
                    }
                };
                let mut dest = dir.join(url.path().trim_start_matches('/'));
                if dest.is_dir() {
                    dest.push("index.html");
                }
                ensure!(dest.is_file(), "{base} links to missing {url}");
                if let Some(id) = url.fragment().filter(|s| !s.is_empty())
                    && let Some(contents) = html.get(&dest)
                {
                    ensure!(
                        contents.contains(&format!("id=\"{id}\""))
                            || contents.contains(&format!("name=\"{id}\"")),
                        "{base} links to missing anchor {url}"
                    );
                }
                verified += 1;
            }
        }
    }
    println!(
        "{} pages · {verified} local targets · both installer paths match",
        html.len()
    );
    Ok(())
}
