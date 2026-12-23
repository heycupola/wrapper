//! Offline check of generated pages, including cross-site links. Both
//! generators emit quoted attributes. No HTTP server or external requests.

use anyhow::{Context, Result, ensure};
use std::collections::{HashMap, HashSet};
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

/// Keep the copied guides in the same local preview as the downloads. Leave
/// mdBook's production output, code examples and canonical metadata alone.
pub fn link_preview(root: &Path) -> Result<()> {
    let web = root.join("apps/web/public");
    ensure!(
        fs::read_to_string(web.join("robots.txt"))?
            .lines()
            .any(|line| line == "Disallow: /"),
        "build a local preview first"
    );
    let mut html = HashMap::new();
    pages(&web.join("docs"), &mut html)?;
    for (file, page) in html {
        let mut page = page
            .replace("href=\"https://wrapper.sh/", "href=\"/")
            .replace("href=\"https://docs.wrapper.sh/", "href=\"/docs/");
        if !page.contains("name=\"robots\"") {
            page = page.replacen(
                "<head>",
                "<head>\n<meta name=\"robots\" content=\"noindex\">",
                1,
            );
        }
        fs::write(file, page)?;
    }
    Ok(())
}

pub fn check(root: &Path) -> Result<()> {
    let web = root.join("apps/web/public");
    let docs = root.join("apps/docs/book");
    let scripts = root.join("apps/cli/scripts");
    for (name, source) in [
        ("install", "install.sh"),
        ("install.sh", "install.sh"),
        ("install.ps1", "install.ps1"),
    ] {
        ensure!(
            fs::read(web.join(name))? == fs::read(scripts.join(source))?,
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
    // Fonts referenced only from CSS aren't covered by the HTML link check.
    for name in crate::brand::WEB_FONTS {
        let asset = Path::new("fonts").join(name);
        ensure!(
            fs::read(web.join(&asset))? == fs::read(docs.join(&asset))?,
            "{name} differs between the sites; run cargo xtask brand and rebuild"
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
                let Some(dest) = local(&url, &web, &docs) else {
                    ensure!(key == " href=\"", "external resource on {base}: {raw}");
                    continue;
                };
                target(&url, &dest, &html).with_context(|| format!("on {base}"))?;
                verified += 1;
            }
        }
    }
    let indexed = metadata(&html, &web, "wrapper.sh")? + metadata(&html, &docs, "docs.wrapper.sh")?;
    // Language models follow the links in the Markdown twins and llms.txt.
    let mut twins = 0;
    for name in ["index.md", "llms.txt"] {
        ensure!(web.join(name).is_file(), "{name} is missing");
    }
    for entry in fs::read_dir(&web)? {
        let file = entry?.path();
        let name = file.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if !name.ends_with(".md") && name != "llms.txt" {
            continue;
        }
        twins += 1;
        for link in fs::read_to_string(&file)?.split("](").skip(1) {
            let Some((raw, _)) = link.split_once(')') else {
                continue;
            };
            if raw.contains(char::is_whitespace) {
                continue;
            }
            let url =
                Url::parse(raw).with_context(|| format!("{name} has a relative link: {raw}"))?;
            if let Some(dest) = local(&url, &web, &docs) {
                target(&url, &dest, &html).with_context(|| format!("in {name}"))?;
                verified += 1;
            }
        }
    }
    println!(
        "{} pages · {indexed} in search · {twins} Markdown twins · {verified} local targets · fonts, shell and PowerShell installers match",
        html.len()
    );
    Ok(())
}

/// The text between `start` and the next quote or tag, when `page` has it.
fn value<'a>(page: &'a str, start: &str) -> Option<&'a str> {
    let (_, rest) = page.split_once(start)?;
    rest.split(['"', '<']).next()
}

/// Checks what a search engine reads: each indexable page needs a title, its own
/// description and a canonical URL, and the sitemap lists exactly those URLs.
fn metadata(html: &HashMap<PathBuf, String>, dir: &Path, domain: &str) -> Result<usize> {
    let sitemap = fs::read_to_string(dir.join("sitemap.xml"))
        .with_context(|| format!("{domain} has no sitemap.xml"))?;
    let mut missing: HashSet<&str> = sitemap
        .split("<loc>")
        .skip(1)
        .filter_map(|loc| loc.split_once("</loc>").map(|(url, _)| url))
        .collect();
    let listed = missing.clone();
    let mut descriptions = HashMap::new();
    let mut count = 0;
    for (file, page) in html.iter().filter(|(file, _)| file.starts_with(dir)) {
        // mdBook writes a small page for each redirect in book.toml.
        if page.contains("name=\"robots\" content=\"noindex\"")
            || page.contains("http-equiv=\"refresh\"")
        {
            continue;
        }
        let name = file.display();
        let canonical = value(page, "<link rel=\"canonical\" href=\"")
            .with_context(|| format!("no canonical URL: {name}"))?;
        ensure!(
            listed.contains(canonical),
            "{canonical} is not in the sitemap of {domain}: {name}"
        );
        missing.remove(canonical);
        ensure!(
            value(page, "<title>").is_some_and(|title| !title.is_empty()),
            "no title: {name}"
        );
        let description = value(page, "<meta name=\"description\" content=\"")
            .filter(|text| !text.is_empty())
            .with_context(|| format!("no description: {name}"))?;
        // Two files may share a description only when they are one page.
        let first = descriptions.entry(description).or_insert(canonical);
        ensure!(
            *first == canonical,
            "{first} and {canonical} have the same description"
        );
        count += 1;
    }
    ensure!(
        missing.is_empty(),
        "the sitemap of {domain} lists missing pages: {missing:?}"
    );
    Ok(count)
}

/// The built file a URL on either site points to, or `None` for another host.
fn local(url: &Url, web: &Path, docs: &Path) -> Option<PathBuf> {
    let dir = match url.host_str() {
        Some("wrapper.sh" | "www.wrapper.sh") => web,
        Some("docs.wrapper.sh") => docs,
        _ => return None,
    };
    let mut dest = dir.join(url.path().trim_start_matches('/'));
    if dest.is_dir() {
        dest.push("index.html");
    }
    Some(dest)
}

/// Checks that `dest` exists and, for a page, that it has the URL's anchor.
fn target(url: &Url, dest: &Path, html: &HashMap<PathBuf, String>) -> Result<()> {
    ensure!(dest.is_file(), "a link to missing {url}");
    if let Some(id) = url.fragment().filter(|s| !s.is_empty())
        && let Some(contents) = html.get(dest)
    {
        ensure!(
            contents.contains(&format!("id=\"{id}\""))
                || contents.contains(&format!("name=\"{id}\"")),
            "a link to missing anchor {url}"
        );
    }
    Ok(())
}
