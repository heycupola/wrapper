import type { APIRoute, GetStaticPaths } from "astro";
import { getCollection } from "astro:content";
import { markdownResponse, pageMarkdown } from "../markdown";

export const getStaticPaths = (async () =>
  (await getCollection("pages")).map((entry) => ({ params: { page: entry.id }, props: { entry } }))) satisfies GetStaticPaths;

export const GET: APIRoute = async ({ props }) => markdownResponse(await pageMarkdown(props.entry));
