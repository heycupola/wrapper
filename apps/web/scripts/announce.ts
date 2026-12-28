// Runs after each production build on Vercel. See "Mailing list" in README.md.
import { readFile } from "node:fs/promises";
import { announce, announcements } from "../src/list/announce.js";
import { list } from "../src/list/config.js";
import { site } from "../src/site.js";

if (process.env.VERCEL_ENV === "production" && process.env.RESEND_API_KEY && list.postalAddress) {
  try {
    const changelog = await readFile(new URL("../../../CHANGELOG.md", import.meta.url), "utf8");
    for (const line of await announce(announcements(site, changelog))) console.log(line);
  } catch (error) {
    // The site still goes live. The next production build tries again.
    console.error(`Announcement failed: ${error instanceof Error ? error.message : error}`);
  }
}
