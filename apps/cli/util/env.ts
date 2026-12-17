/**
 * Wrapper runtime environment, read once at module load.
 *
 *   - `NODE_ENV`        → `development` (or `test`) selects isolated dev mode.
 *                         Any other value, including unset, is production.
 *                         Dev mode namespaces every on-disk path under
 *                         `wrapper-dev` and mirrors logs to stderr.
 *   - `CI`              → any non-empty value flips the CI flag.
 *   - `WRAPPER_HUD`     → `0`/`false`/`off` disables the window-title HUD.
 *   - `WRAPPER_NOTIFY`  → `0`/`false`/`off` disables the doorbell notification.
 *
 * Always switch via the env var, never via code:
 *
 *     NODE_ENV=development bun run index.ts shell-host
 *
 * The `dev:host` script in `apps/cli/package.json` already sets it.
 */

export function isDevelopmentNodeEnv(value: string | undefined): boolean {
  const normalized = (value ?? "").toLowerCase();
  return normalized === "development" || normalized === "test";
}

function isToggleOn(value: string | undefined): boolean {
  const normalized = (value ?? "").toLowerCase();
  return normalized !== "0" && normalized !== "false" && normalized !== "off";
}

const IS_DEV = isDevelopmentNodeEnv(process.env.NODE_ENV);

export const env = {
  /** Development mode toggle. */
  isDev: IS_DEV,
  /** CI/CD mode. Independent of dev — both can be true at once. */
  isCI: process.env.CI !== undefined && process.env.CI !== "",
  /** Short human label, useful for log lines and prompt headers. */
  label: IS_DEV ? "dev" : "prod",
  /**
   * App namespace used to scope on-disk paths. Anything user-visible should
   * treat dev and prod as separate apps.
   */
  namespace: IS_DEV ? "wrapper-dev" : "wrapper",
  /** CLI HUD toggle: on by default, set WRAPPER_HUD=off to disable. */
  hudEnabled: isToggleOn(process.env.WRAPPER_HUD),
  /**
   * Desktop notification when the wrapped process rings the terminal bell.
   * On by default; set WRAPPER_NOTIFY=off to disable.
   */
  notifyEnabled: isToggleOn(process.env.WRAPPER_NOTIFY),
} as const;
