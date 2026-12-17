import { afterEach, describe, expect, test } from "bun:test";
import { chmodSync, existsSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import {
  CloudflaredDownloadError,
  cachedCloudflaredPath,
  cloudflaredPlatform,
  downloadCloudflared,
  resolveCloudflared,
} from "../src/tunnel/cloudflared-binary";
import type { CloudflaredAsset } from "../src/tunnel/cloudflared-release";
import { CloudflareQuickTunnel, type TunnelState } from "../src/tunnel/tunnel";
import { isPidAlive } from "../src/util/runtime";
import { tempDir, waitFor } from "./helpers";

let dir: string;
let tunnel: CloudflareQuickTunnel | null = null;
afterEach(async () => {
  await tunnel?.stop();
  tunnel = null;
  rmSync(dir, { recursive: true, force: true });
});

/** A stand-in for cloudflared that logs its args and pid and prints what cloudflared prints. */
function fakeCloudflared(body: string): string {
  const path = join(dir, "cloudflared");
  writeFileSync(
    path,
    `#!/bin/sh
echo "$$ $*" >> "${dir}/calls"
${body}
`,
  );
  chmodSync(path, 0o700);
  return path;
}

const calls = () =>
  existsSync(join(dir, "calls")) ? readFileSync(join(dir, "calls"), "utf8").trim().split("\n") : [];

const BANNER = `echo "INF Requesting new quick Tunnel on trycloudflare.com..." >&2
echo "INF |  https://quick-brown-fox.trycloudflare.com                                |" >&2`;

describe("cloudflare quick tunnel", () => {
  test("parses the URL, reports running after registration, and kills the process on stop", async () => {
    dir = tempDir();
    const bin = fakeCloudflared(`${BANNER}
echo "INF Registered tunnel connection connIndex=0 location=ams01" >&2
exec sleep 30`);
    tunnel = new CloudflareQuickTunnel({ binaryPath: bin });
    const states: TunnelState[] = [];
    tunnel.onChange((s) => states.push(s));
    tunnel.start(9727);
    await waitFor(() => tunnel!.state().status === "running");
    expect(tunnel.state().url).toBe("wss://quick-brown-fox.trycloudflare.com");
    expect(states.map((s) => s.status)).toEqual(["starting", "running"]);
    const [call] = calls();
    const [pid, ...args] = call!.split(" ");
    expect(args).toEqual(["tunnel", "--no-autoupdate", "--url", "http://127.0.0.1:9727"]);
    expect(isPidAlive(Number(pid))).toBe(true);
    await tunnel.stop();
    expect(tunnel.state()).toEqual({ status: "off", url: null, error: null });
    await waitFor(() => !isPidAlive(Number(pid)), { label: "cloudflared killed" });
  });

  test("falls back to the grace period when no registration line appears", async () => {
    dir = tempDir();
    const bin = fakeCloudflared(`${BANNER}\nexec sleep 30`);
    tunnel = new CloudflareQuickTunnel({ binaryPath: bin, registrationGraceMs: 50 });
    tunnel.start(1);
    await waitFor(() => tunnel!.state().status === "running");
  });

  test("restarts with growing backoff when cloudflared dies", async () => {
    dir = tempDir();
    const bin = fakeCloudflared("exit 3");
    tunnel = new CloudflareQuickTunnel({ binaryPath: bin, initialBackoffMs: 20, maxBackoffMs: 80 });
    tunnel.start(1);
    await waitFor(() => calls().length >= 4, { timeoutMs: 3000 });
    expect(tunnel.state().status === "error" || tunnel.state().status === "restarting").toBe(true);
    expect(tunnel.state().url).toBeNull();
    await tunnel.stop();
    const n = calls().length;
    await Bun.sleep(200);
    expect(calls().length).toBe(n);
  });

  test("a missing binary is an error state, not a crash", async () => {
    dir = tempDir();
    tunnel = new CloudflareQuickTunnel({ binaryPath: join(dir, "nope"), initialBackoffMs: 10_000 });
    tunnel.start(1);
    await waitFor(() => tunnel!.state().status === "error");
    expect(tunnel.state().error).toContain("cloudflared");
  });

  test("a cloudflared that ignores SIGTERM is killed with SIGKILL", async () => {
    dir = tempDir();
    const bin = fakeCloudflared(`trap '' TERM\n${BANNER}\nwhile true; do sleep 1; done`);
    tunnel = new CloudflareQuickTunnel({ binaryPath: bin, registrationGraceMs: 10 });
    tunnel.start(1);
    await waitFor(() => tunnel!.state().status === "running");
    const pid = Number(calls()[0]!.split(" ")[0]);
    await tunnel.stop();
    expect(isPidAlive(pid)).toBe(false);
  }, 10_000);
});

describe("cloudflared binary", () => {
  const payload = new TextEncoder().encode("#!/bin/sh\necho fake cloudflared\n");
  const sha = (b: Uint8Array) => new Bun.CryptoHasher("sha256").update(b).digest("hex");
  const asset = (over: Partial<CloudflaredAsset> = {}): CloudflaredAsset => ({
    url: "https://example.invalid/cloudflared",
    assetSha256: sha(payload),
    binarySha256: sha(payload),
    archive: "none",
    maxBytes: 1024,
    ...over,
  });
  const fakeFetch = (body: Uint8Array, status = 200) =>
    (async () => new Response(body, { status })) as unknown as typeof fetch;

  test("platform mapping", () => {
    expect(cloudflaredPlatform("darwin", "arm64")).toBe("darwin-arm64");
    expect(cloudflaredPlatform("linux", "x64")).toBe("linux-x64");
    expect(cloudflaredPlatform("win32", "x64")).toBeNull();
    expect(cloudflaredPlatform("linux", "ia32")).toBeNull();
  });

  test("nothing is resolved before an explicit download; the download is verified and executable", async () => {
    dir = tempDir();
    const cacheDir = join(dir, "cache");
    expect(await resolveCloudflared({ cacheDir, ignorePath: true, asset: asset() })).toBeNull();
    const path = await downloadCloudflared({ cacheDir, asset: asset(), fetch: fakeFetch(payload) });
    expect(path).toBe(cachedCloudflaredPath(cacheDir));
    expect(statSync(path).mode & 0o777).toBe(0o700);
    expect(statSync(cacheDir).mode & 0o777).toBe(0o700);
    expect(await resolveCloudflared({ cacheDir, ignorePath: true, asset: asset() })).toEqual({
      path,
      source: "cache",
    });
  });

  test("a tampered cached binary is not resolved", async () => {
    dir = tempDir();
    const cacheDir = join(dir, "cache");
    const path = await downloadCloudflared({ cacheDir, asset: asset(), fetch: fakeFetch(payload) });
    writeFileSync(path, "#!/bin/sh\necho evil\n");
    expect(await resolveCloudflared({ cacheDir, ignorePath: true, asset: asset() })).toBeNull();
  });

  test("checksum mismatch, oversize and HTTP errors are refused and leave nothing behind", async () => {
    dir = tempDir();
    const cacheDir = join(dir, "cache");
    const evil = new TextEncoder().encode("#!/bin/sh\necho evil\n");
    await expect(
      downloadCloudflared({ cacheDir, asset: asset(), fetch: fakeFetch(evil) }),
    ).rejects.toThrow("checksum mismatch");
    await expect(
      downloadCloudflared({ cacheDir, asset: asset({ maxBytes: 8 }), fetch: fakeFetch(payload) }),
    ).rejects.toThrow("too large");
    await expect(
      downloadCloudflared({ cacheDir, asset: asset(), fetch: fakeFetch(payload, 404) }),
    ).rejects.toBeInstanceOf(CloudflaredDownloadError);
    expect(existsSync(cachedCloudflaredPath(cacheDir))).toBe(false);
    expect([...new Bun.Glob(".download-*").scanSync({ cwd: cacheDir, dot: true })]).toEqual([]);
  });
});
