import type { APIRoute, GetStaticPaths } from "astro";
import { getCollection } from "astro:content";
import { readyLocales } from "../../i18n/copy";
import type { LocaleId } from "../../i18n/locales";
import { homeMarkdown, markdownResponse } from "../../markdown";

export const getStaticPaths = (() =>
  readyLocales().filter((lang) => lang !== "en").map((lang) => ({ params: { lang } }))) satisfies GetStaticPaths;

export const GET: APIRoute = async ({ params }) =>
  markdownResponse(homeMarkdown(await getCollection("pages"), params.lang as LocaleId));
