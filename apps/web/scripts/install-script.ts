import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const APP_DIR = resolve(dirname(fileURLToPath(import.meta.url)), "..");

/** The reviewed CLI installer. The site serves it verbatim and never edits it. */
export const INSTALL_SCRIPT_SOURCE = resolve(APP_DIR, "../cli/scripts/install.sh");

/** `curl -fsSL https://www.wrapper.sh/install | bash` and the `.sh` spelling of the same URL. */
export const INSTALL_SCRIPT_ROUTES = ["install", "install.sh"] as const;

/**
 * Copies the installer into `publicDir` under every route name, so the static
 * export serves it as plain files. Returns the paths written.
 */
export function copyInstallScript(
  publicDir = join(APP_DIR, "public"),
  source = INSTALL_SCRIPT_SOURCE,
): string[] {
  mkdirSync(publicDir, { recursive: true });
  return INSTALL_SCRIPT_ROUTES.map((route) => {
    const target = join(publicDir, route);
    copyFileSync(source, target);
    return target;
  });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  for (const target of copyInstallScript()) {
    console.log(`installer -> ${target}`);
  }
}
