import type { APIRoute } from "astro";
import { getCollection } from "astro:content";
import { readyLocales } from "../i18n/copy";
import { site } from "../site";

export const GET: APIRoute = async () => {
  const pages = (await getCollection("pages")).sort((a, b) => a.id.localeCompare(b.id));
  const urls = [
    { loc: `${site.url}/` },
    ...readyLocales().filter((id) => id !== "en").map((id) => ({ loc: `${site.url}/${id}/` })),
    ...pages.map((entry) => ({
      loc: `${site.url}/${entry.id}/`,
      lastmod: entry.data.updated?.toISOString().slice(0, 10),
    })),
  ];
  const body = urls
    .map(({ loc, lastmod }) => `  <url>\n    <loc>${loc}</loc>\n${lastmod ? `    <lastmod>${lastmod}</lastmod>\n` : ""}  </url>`)
    .join("\n");
  return new Response(
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${body}\n</urlset>\n`,
    { headers: { "Content-Type": "application/xml; charset=utf-8" } },
  );
};
