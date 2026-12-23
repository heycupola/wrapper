import type { APIRoute } from "astro";
import { agentMarkdown, markdownResponse } from "../markdown";

export const GET: APIRoute = () => markdownResponse(agentMarkdown());
