import { mkdir } from "node:fs/promises";
import { samples } from "../src/samples.js";

// `dist` is ignored by git.
const out = new URL("../dist/", import.meta.url).pathname;
await mkdir(out, { recursive: true });
for (const [name, email] of Object.entries(samples)) {
  await Bun.write(`${out}${name}.html`, email.html);
  await Bun.write(`${out}${name}.txt`, email.text);
}
console.log(`Wrote ${Object.keys(samples).length} emails to ${out}`);
