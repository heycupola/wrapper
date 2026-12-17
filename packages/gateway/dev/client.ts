/**
 * Reference device client: pairs with a gateway from a pairing URI, then
 * behaves like the phone app would. Useful against `bun run dev` to check a
 * gateway end to end, and as a readable example of the client flow.
 *
 *   bun ./dev/client.ts '<wrapper://pair?... URI>' [--type "ls"] [--address ws://...]
 *
 * Pairs (single use), lists and watches sessions, opens the first one,
 * types a line, waits for the echo, then reconnects with the stored
 * credentials to prove `auth` works.
 */
import { parseArgs } from "node:util";
import { parsePairingUri, type WrapperMessage } from "@repo/protocol";
import { connectGateway } from "../index";

const { values, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    type: { type: "string", default: "hello from the reference client" },
    address: { type: "string", multiple: true },
    session: { type: "string" },
  },
});

const uri = positionals[0];
const parsed = uri ? parsePairingUri(uri) : null;
if (!parsed) {
  process.stderr.write("usage: bun ./dev/client.ts '<wrapper://pair?... URI>' [--type text]\n");
  process.exit(2);
}
const pairing = parsed;
const addresses = values.address ?? pairing.addresses;
const step = (msg: string) => process.stdout.write(`→ ${msg}\n`);
const ok = (msg: string) => process.stdout.write(`✓ ${msg}\n`);

async function main() {
  step(`pairing with "${pairing.name}" via ${addresses.join(", ")}`);
  const paired = await connectGateway({
    addresses,
    publicKey: pairing.publicKey,
    pair: { code: pairing.code, device: { name: "Reference client", platform: "cli", app: "dev" } },
  });
  const creds = paired.credentials!;
  ok(`paired as ${paired.role} over ${paired.address}; device id ${creds.deviceId}`);
  paired.close();

  step("reconnecting with auth");
  const conn = await connectGateway({ addresses, publicKey: pairing.publicKey, auth: creds });
  ok(
    `authenticated as ${conn.role} over ${conn.address}; gateway ${conn.gateway.name} ${conn.gateway.version}`,
  );
  conn.onAddresses((a) => step(`addresses pushed: ${a.join(", ")}`));

  const sessions = await conn.listSessions();
  ok(
    `${sessions.length} shared session(s): ${sessions.map((s) => `${s.id} "${s.title}"`).join(", ")}`,
  );
  await conn.watchSessions((list) => step(`sessions pushed: ${list.map((s) => s.id).join(", ")}`));
  const target = values.session ?? sessions[0]?.id;
  if (!target) {
    process.stderr.write("nothing to open\n");
    process.exit(1);
  }

  const frames: WrapperMessage[] = [];
  conn.onFrame((f) => frames.push(f));
  const { access } = await conn.openSession(target);
  ok(`opened ${target} with access "${access}"`);
  await waitUntil(() => frames.some((f) => f.type === "session.opened"), "session.opened");
  const output = () => frames.map((f) => (f.type === "output" ? f.data : "")).join("");
  ok(`replay received (${output().length} chars)`);

  conn.resize(100, 30);
  if (access === "rw") {
    conn.sendInput(`${values.type}\r`);
    await waitUntil(() => output().includes(`you typed: ${values.type}`), "echo");
    ok("typed a line and saw the echo");
  } else {
    step("view-only: skipping input (it would be dropped by the gateway)");
  }
  const rtt = await timed(() => conn.ping());
  ok(`ping ${rtt} ms`);

  conn.close();
  ok("done");
}

main().then(
  () => process.exit(0),
  (err: unknown) => {
    process.stderr.write(`✗ ${err instanceof Error ? err.message : String(err)}\n`);
    process.exit(1);
  },
);

async function waitUntil(fn: () => boolean, label: string, timeoutMs = 10_000) {
  const deadline = Date.now() + timeoutMs;
  while (!fn()) {
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${label}`);
    await Bun.sleep(20);
  }
}

async function timed(fn: () => Promise<unknown>): Promise<number> {
  const start = performance.now();
  await fn();
  return Math.round(performance.now() - start);
}
