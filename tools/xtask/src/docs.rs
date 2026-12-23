//! What mdBook cannot say about a page: its own search title and description,
//! its canonical address, and the site's `sitemap.xml` and `robots.txt`. Runs
//! on the output of `mdbook build apps/docs`.

use anyhow::{Context, Result, ensure};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

const SITE: &str = "https://docs.wrapper.sh/";
/// mdBook serves the first chapter a second time as `index.html`.
const FIRST: &str = "introduction";

pub fn write(root: &Path) -> Result<()> {
    let source = root.join("apps/docs/src");
    let book = root.join("apps/docs/book");
    let summary = fs::read_to_string(source.join("SUMMARY.md"))?;
    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    for chapter in chapters(&summary) {
        let markdown = fs::read_to_string(source.join(format!("{chapter}.md")))?;
        let description = field(&markdown, "description")
            .with_context(|| format!("{chapter}.md has no description comment"))?;
        ensure!(
            seen.insert(description.to_string()),
            "{chapter}.md repeats another page's description"
        );
        let title = field(&markdown, "title");
        let first = chapter == FIRST;
        let url = if first {
            SITE.to_string()
        } else {
            format!("{SITE}{chapter}.html")
        };
        let mut files = vec![book.join(format!("{chapter}.html"))];
        if first {
            files.push(book.join("index.html"));
        }
        for file in files {
            let page = fs::read_to_string(&file)
                .with_context(|| format!("build the docs first: {}", file.display()))?;
            let page = head(&page, title, description, &url)
                .with_context(|| file.display().to_string())?;
            fs::write(file, page)?;
        }
        urls.push(url);
    }
    ensure!(!urls.is_empty(), "SUMMARY.md lists no chapters");
    fs::write(book.join("sitemap.xml"), sitemap(&urls))?;
    fs::write(
        book.join("robots.txt"),
        format!("User-agent: *\nAllow: /\n\nSitemap: {SITE}sitemap.xml\n"),
    )?;
    println!("{} pages described · sitemap.xml · robots.txt", urls.len());
    Ok(())
}

/// The chapters of a `SUMMARY.md` in order, as paths without `.md`.
fn chapters(summary: &str) -> impl Iterator<Item = &str> {
    summary
        .split("](")
        .skip(1)
        .filter_map(|link| link.split_once(')')?.0.strip_suffix(".md"))
}

/// The value of a `<!-- name: value -->` line above the page's heading.
fn field<'a>(markdown: &'a str, name: &str) -> Option<&'a str> {
    markdown
        .lines()
        .take_while(|line| !line.starts_with('#'))
        .find_map(|line| {
            line.strip_prefix("<!-- ")?
                .strip_suffix(" -->")?
                .strip_prefix(name)?
                .strip_prefix(": ")
        })
}

fn head(page: &str, title: Option<&str>, description: &str, url: &str) -> Result<String> {
    ensure!(
        !page.contains("rel=\"canonical\""),
        "already has a canonical address; run mdbook build again"
    );
    let mut page = page.to_string();
    if let Some(title) = title {
        let title = escape(&format!("{title} - Wrapper docs"));
        page = between(&page, "<title>", "</title>", &title)?;
        for key in ["property=\"og:title\"", "name=\"twitter:title\""] {
            page = between(&page, &format!("<meta {key} content=\""), "\">", &title)?;
        }
    }
    let description = escape(description);
    for key in [
        "name=\"description\"",
        "property=\"og:description\"",
        "name=\"twitter:description\"",
    ] {
        page = between(
            &page,
            &format!("<meta {key} content=\""),
            "\">",
            &description,
        )?;
    }
    let links = format!(
        "<link rel=\"canonical\" href=\"{url}\">\n        <meta property=\"og:url\" content=\"{url}\">\n    </head>"
    );
    ensure!(page.contains("</head>"), "no </head>");
    Ok(page.replacen("</head>", &links, 1))
}

/// Replaces the text between the first `start` and the `end` after it.
fn between(page: &str, start: &str, end: &str, text: &str) -> Result<String> {
    let (before, rest) = page
        .split_once(start)
        .with_context(|| format!("no {start}"))?;
    let (_, after) = rest
        .split_once(end)
        .with_context(|| format!("no {end} after {start}"))?;
    Ok(format!("{before}{start}{text}{end}{after}"))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn sitemap(urls: &[String]) -> String {
    let body: String = urls
        .iter()
        .map(|url| format!("  <url>\n    <loc>{url}</loc>\n  </url>\n"))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n{body}</urlset>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r#"<head><title>Old</title>
<meta name="description" content="Book">
<meta property="og:title" content="Old">
<meta property="og:description" content="Book">
<meta name="twitter:title" content="Old">
<meta name="twitter:description" content="Book">
    </head><title>kept</title>"#;

    #[test]
    fn reads_fields_above_the_heading_only() {
        let page = "<!-- description: What it does. -->\n\n# Page\n<!-- title: Not this -->\n";
        assert_eq!(field(page, "description"), Some("What it does."));
        assert_eq!(field(page, "title"), None);
    }

    #[test]
    fn describes_a_page_once() {
        let url = "https://docs.wrapper.sh/a.html";
        let page = head(PAGE, Some("A & B"), "Say \"hi\"", url).unwrap();
        assert!(page.contains("<title>A &amp; B - Wrapper docs</title>"));
        assert!(page.contains("name=\"twitter:title\" content=\"A &amp; B - Wrapper docs\""));
        assert_eq!(page.matches("content=\"Say &quot;hi&quot;\"").count(), 3);
        assert!(page.contains(&format!("<link rel=\"canonical\" href=\"{url}\">")));
        assert!(page.ends_with("<title>kept</title>"));
        assert!(head(&page, None, "Again", url).is_err());
    }

    #[test]
    fn lists_chapters_in_order() {
        let summary = "[First](introduction.md)\n- [CLI](reference/cli.md)\n- [Web](https://x.y)\n";
        assert_eq!(
            chapters(summary).collect::<Vec<_>>(),
            ["introduction", "reference/cli"]
        );
    }
}
