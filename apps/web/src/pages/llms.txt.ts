import type { APIRoute } from "astro";
import { getCollection } from "astro:content";
import { llmsText } from "../markdown";

export const GET: APIRoute = async () =>
  new Response(await llmsText(await getCollection("pages")), {
    headers: { "Content-Type": "text/plain; charset=utf-8" },
  });
