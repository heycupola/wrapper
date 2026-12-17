/**
 * `wrapper notify` — ring the wrapped terminal's bell. The session host turns
 * a bell into a desktop notification (`WRAPPER_NOTIFY`), so a long task can
 * end with `; wrapper notify`. Nothing leaves the machine.
 */
export async function runNotify(): Promise<void> {
  if (process.env.WRAPPER_WRAPPED !== "1") {
    process.stderr.write("wrapper: run `wrapper notify` inside a wrapped terminal.\n");
    process.exit(2);
  }
  process.stdout.write("\x07");
}
