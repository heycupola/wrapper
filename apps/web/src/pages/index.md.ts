import type { APIRoute } from "astro";
import { getCollection } from "astro:content";
import { homeMarkdown, markdownResponse } from "../markdown";

export const GET: APIRoute = async () => markdownResponse(homeMarkdown(await getCollection("pages")));
