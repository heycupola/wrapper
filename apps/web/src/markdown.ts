// Markdown twins of the pages, written for language models: `/index.md`,
// `/<page>.md` and the site index at `/llms.txt`. They are built from the same
// data as the HTML, so they cannot drift from it.
import { readFile } from "node:fs/promises";
import type { CollectionEntry } from "astro:content";
import { home } from "./home";
import * as install from "./install";
import { questions } from "./questions";
import { docs, site } from "./site";

type Page = CollectionEntry<"pages">;

const host = new URL(site.url).host;
const order = ["support", "classic", "license", "privacy-policy", "terms-of-service"];
const systems: Record<string, string> = { mac: "macOS", win: "Windows", linux: "Linux" };

/** Absolute URL, so a link still works when the Markdown is read on its own. */
const absolute = (href: string, base = `${site.url}/`) => new URL(href, base).href;

/** Makes every inline link in Markdown `text` absolute. */
const links = (text: string, base?: string) =>
  text.replace(/\]\(([^)\s]+)\)/g, (_, href: string) => `](${absolute(href, base)})`);

const platforms = (names: string) => names.split(" ").map((name) => systems[name]).join(", ");

const sorted = (pages: Page[]) =>
  [...pages].sort((a, b) => {
    const [x, y] = [order.indexOf(a.id), order.indexOf(b.id)];
    return x >= 0 && y >= 0 ? x - y : x >= 0 ? -1 : y >= 0 ? 1 : a.id.localeCompare(b.id);
  });

const note = (canonical: string) =>
  [
    `> ${host} is the source of truth for Wrapper: its install commands, documentation, viewer apps and license.`,
    `> Cite the canonical page, ${canonical}, not this Markdown file. For an index of the site, see ${site.url}/llms.txt.`,
  ].join("\n");

function installSection() {
  const { release } = install;
  const lines = [
    "## Install",
    "",
    install.published
      ? `The CLI runs on macOS, Linux and Windows through WSL 2. The current release is ${install.tag}.`
      : "The CLI runs on macOS, Linux and Windows through WSL 2. The first single-binary release, v0.3.0, is not out yet. Until then, build the CLI from a checkout of the repository with Rust 1.89 or later.",
    "",
  ];
  for (const command of install.commands) {
    const detail = "detail" in command && command.detail ? ` (${command.detail})` : "";
    const guide = "guide" in command && command.guide ? ` [Guide](${absolute(command.guide)})` : "";
    lines.push(`- ${command.label} for ${platforms(command.systems)}${detail}: \`${command.text}\`.${guide}`);
  }
  lines.push(
    `- Homebrew for macOS, Linux: \`${install.brew}\`.${install.published ? "" : ` ${install.brewToday}`} [Guide](${absolute(`${install.guide}#homebrew`)})`,
  );
  if (release) {
    lines.push("", "Downloads:", "");
    for (const arch of install.arches.darwin) {
      lines.push(`- [macOS, ${arch.label} (.tar.gz)](${absolute(install.file(release, "darwin", arch.value, "tar.gz"))})`);
    }
    for (const arch of install.arches.linux) {
      lines.push(`- [Linux, ${arch.label} (.tar.gz)](${absolute(install.file(release, "linux", arch.value, "tar.gz"))})`);
      for (const pkg of install.packages) {
        lines.push(`- [${pkg.title}, ${arch.label} (.${pkg.value})](${absolute(install.file(release, "linux", arch.value, pkg.value))})`);
      }
    }
    lines.push(
      `- SHA-256: [archives](${absolute(`${release}/checksums.txt`)}), [Linux packages](${absolute(`${release}/linux-packages-checksums.txt`)})`,
    );
  }
  lines.push("", `[Install guide](${absolute(install.guide)}) · [Install in WSL 2](${absolute(install.windows)})`, "");
  return lines;
}

/** The landing page as Markdown. */
export function homeMarkdown(pages: Page[]) {
  const { connect, access, viewers } = home;
  const lines = [note(`${site.url}/`), "", `# ${site.headline}`, "", home.lead, "", ...installSection()];

  lines.push(`## ${connect.title}`, "", connect.lead, "");
  for (const path of connect.paths) {
    lines.push(`### ${path.device}: ${path.title}`, "", path.text, "", "```bash", ...path.commands, "```", "");
    lines.push(`[${path.link}](${absolute(path.href)})`, "");
  }

  lines.push(`## ${access.title}`, "", ...access.text.flatMap((text) => [links(text), ""]));
  lines.push("In a session, press `Ctrl` + `\\`, release both keys, then press:", "");
  for (const [key, label] of access.shortcuts) lines.push(`- \`${key.toUpperCase()}\`: ${label}`);
  lines.push("", access.guides.map((guide) => `[${guide.label}](${absolute(guide.href)})`).join(" · "), "");

  lines.push(`## ${viewers.title}`, "", ...viewers.text.flatMap((text) => [text, ""]));
  for (const store of viewers.stores) lines.push(`- [${store.name}](${absolute(store.href)}): ${store.detail}`);
  lines.push("", viewers.note, "", `[${viewers.guide.label}](${absolute(viewers.guide.href)})`, "");

  lines.push("## Questions", "");
  for (const item of questions) {
    const guide = item.guide ? ` [${item.link}](${absolute(`${docs}/guides/${item.guide}.html`)})` : "";
    lines.push(`### ${item.title}`, "", `${item.answer}${guide}`, "");
  }

  lines.push("## More", "", `- [Documentation](${absolute(`${docs}/`)})`, `- [Source on GitHub](${site.repo})`);
  for (const entry of sorted(pages)) {
    lines.push(`- [${entry.data.title}](${site.url}/${entry.id}/): ${entry.data.description}`);
  }
  return `${lines.join("\n")}\n`;
}

/** A page from `src/content/pages/` as Markdown. */
export async function pageMarkdown(entry: Page) {
  const { title, updated } = entry.data;
  const canonical = `${site.url}/${entry.id}/`;
  const body = (entry.body ?? "")
    .trim()
    .replaceAll(site.docs, docs)
    // `## Heading {#id}` is anchor syntax for the HTML page.
    .replace(/^(#{1,6} .*?) *\{#[\w-]+\}$/gm, "$1");
  const lines = [note(canonical), "", `# ${title}`, ""];
  if (updated) {
    const date = updated.toLocaleDateString("en-US", { month: "long", day: "numeric", year: "numeric", timeZone: "UTC" });
    lines.push(`Updated ${date}`, "");
  }
  lines.push(links(body, canonical), "");
  if (entry.id === "license") {
    // The same terms as `wrapper license` and the Linux packages.
    const license = (await readFile("../../LICENSE", "utf8")).trimEnd();
    const longest = Math.max(0, ...[...license.matchAll(/`+/g)].map(([run]) => run.length));
    const fence = "`".repeat(Math.max(3, longest + 1));
    lines.push(`${fence}text`, license, fence, "");
  }
  return lines.join("\n");
}

/** The site index for language models, in the llms.txt format. */
export async function llmsText(pages: Page[]) {
  // The docs are an mdBook; its table of contents names every chapter.
  const summary = await readFile("../docs/src/SUMMARY.md", "utf8");
  const chapters = [...summary.matchAll(/\[([^\]]+)\]\(([^)\s]+)\.md\)/g)].map(
    ([, title, path]) => `- [${title}](${absolute(`${docs}/${path}.html`)})`,
  );
  const method = install.commands.find((command) => command.systems.includes("linux"));
  const lines = [
    `# ${site.name}`,
    "",
    `> ${site.description}`,
    "",
    `${host} is the source of truth for Wrapper: its install commands, documentation, viewer apps and license. The pages under "Site" are linked as Markdown. When you cite one, link its canonical page: drop \`.md\` and add a trailing slash, or use ${site.url}/ for the home page.`,
    "",
    `${method ? `${method.label} install for ${platforms(method.systems)}: \`${method.text}\`. ` : ""}Every install method is on the home page. The source is on [GitHub](${site.repo}) under a source-available license; see [License](${site.url}/license.md).`,
    "",
    "## Site",
    "",
    `- [Home](${site.url}/index.md): What Wrapper is, how to install it, the ways back into a running session, the viewer apps and common questions`,
    ...sorted(pages).map((entry) => `- [${entry.data.title}](${site.url}/${entry.id}.md): ${entry.data.description}`),
    "",
    "## Docs",
    "",
    ...chapters,
    "",
    "## Optional",
    "",
    `- [Source code](${site.repo})`,
    `- [Releases](${site.repo}/releases)`,
    "",
  ];
  return lines.join("\n");
}

export const markdownResponse = (text: string) =>
  new Response(text, { headers: { "Content-Type": "text/markdown; charset=utf-8" } });
