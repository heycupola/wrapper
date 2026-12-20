import type { APIRoute } from "astro";
import { preview, site } from "../site";

export const GET: APIRoute = () =>
  new Response(
    preview ? "User-agent: *\nDisallow: /\n" : `User-agent: *\nAllow: /\n\nSitemap: ${site.url}/sitemap.xml\n`,
    { headers: { "Content-Type": "text/plain; charset=utf-8" } },
  );
