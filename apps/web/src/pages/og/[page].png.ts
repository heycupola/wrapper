import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { Resvg, type ResvgRenderOptions } from "@resvg/resvg-js";
import type { APIRoute, GetStaticPaths } from "astro";
import { getCollection } from "astro:content";

// Same canvas, colors, and type as the home page's og.png from `cargo xtask brand`.
const DARK = "#0f0d0a";
const INK = "#f3ede0";
const MUTED = "#a39a88";
const AMBER = "#ffb224";

export const getStaticPaths = (async () =>
  (await getCollection("pages")).map((entry) => ({
    params: { page: entry.id },
    props: { title: entry.data.title, description: entry.data.description },
  }))) satisfies GetStaticPaths;

// Astro builds from apps/web; bundled endpoints can't resolve paths from import.meta.url.
const asset = (name: string) => join(process.cwd(), "static", name);
const options: ResvgRenderOptions = {
  font: {
    fontFiles: [asset("fonts/Geist-Regular.ttf"), asset("fonts/Geist-SemiBold.ttf")],
    loadSystemFonts: false,
    defaultFontFamily: "Geist",
  },
};

const escape = (text: string) => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/** Greedy word wrap; Geist averages about half an em per character. */
function wrap(text: string, perLine: number) {
  const lines: string[] = [];
  for (const word of text.split(" ")) {
    const last = lines.at(-1);
    if (last && `${last} ${word}`.length <= perLine) lines[lines.length - 1] = `${last} ${word}`;
    else lines.push(word);
  }
  return lines;
}

const svg = (body: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="630" viewBox="0 0 1200 630">${body}</svg>`;

/** Rightmost painted column; resvg's bounding boxes leave text out. */
function inkRight(body: string) {
  const { pixels, width, height } = new Resvg(svg(body), options).render();
  for (let x = width - 1; x >= 0; x--) {
    for (let y = 0; y < height; y++) if (pixels[(y * width + x) * 4 + 3]) return x + 1;
  }
  return 0;
}

export const GET: APIRoute = async ({ props }) => {
  const { title, description } = props as { title: string; description: string };
  const lockup = await readFile(asset("lockup.svg"), "utf8");
  const [, viewBox, paths] = lockup.match(/viewBox="([^"]+)"[^>]*>(.*)<\/svg>/s) ?? [];
  const lines = wrap(description, 52);
  if (lines.length > 3) lines.splice(2, Infinity, `${lines[2]}…`);
  // A third line of supporting text lifts the heading instead of crowding the bottom edge.
  const lift = Math.max(0, lines.length - 2) * 48;
  const baseline = 414 - lift;
  // Short titles fill the card. A guide's longer title takes two smaller lines.
  const long = title.length > 18;
  const size = long ? 68 : 110;
  const titles = long ? wrap(title, 28) : [title];
  const text = (line: string, y: number) =>
    `<text x="76" y="${y}" font-family="Geist" font-weight="600" font-size="${size}" letter-spacing="${-size / 27.5}" fill="${INK}">${escape(line)}</text>`;
  const above = titles.slice(0, -1).map((line, i) => text(line, baseline - (titles.length - 1 - i) * size * 1.1)).join("");
  const heading = text(titles.at(-1) ?? title, baseline);
  const cursor = size * 0.736;
  const supporting = lines.map((line, i) => `<tspan x="80" dy="${i ? 48 : 0}">${escape(line)}</tspan>`).join("");
  const image = svg(`
    <rect width="1200" height="630" fill="${DARK}"/>
    <svg x="80" y="73.5" width="254.65" height="50" viewBox="${viewBox}" fill="${INK}">${paths}</svg>
    ${above}${heading}
    <rect x="${inkRight(heading) + size * 0.164}" y="${baseline - cursor}" width="${size * 0.41}" height="${cursor}" fill="${AMBER}"/>
    <text y="${510 - lift}" font-family="Geist" font-size="36" letter-spacing="-0.6" fill="${MUTED}">${supporting}</text>
  `);
  const png = new Resvg(image, options).render().asPng();
  return new Response(new Uint8Array(png), { headers: { "Content-Type": "image/png" } });
};
