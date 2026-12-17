import { chmodSync, mkdtempSync, renameSync, rmSync } from "node:fs";
import { join } from "node:path";
import { ensureSecureDir, safeUnlink } from "../store/secure-files";
import {
  CLOUDFLARED_ASSETS,
  CLOUDFLARED_VERSION,
  type CloudflaredAsset,
  type CloudflaredPlatform,
} from "./cloudflared-release";

export function cloudflaredPlatform(
  platform: string = process.platform,
  arch: string = process.arch,
): CloudflaredPlatform | null {
  if (platform !== "darwin" && platform !== "linux") return null;
  if (arch === "arm64") return `${platform}-arm64`;
  if (arch === "x64") return `${platform}-x64`;
  return null;
}

export function cachedCloudflaredPath(cacheDir: string): string {
  return join(cacheDir, `cloudflared-${CLOUDFLARED_VERSION}`);
}

export type CloudflaredLocation = { path: string; source: "path" | "cache" };

async function sha256File(path: string): Promise<string> {
  const hasher = new Bun.CryptoHasher("sha256");
  for await (const chunk of Bun.file(path).stream()) hasher.update(chunk);
  return hasher.digest("hex");
}

/**
 * Find a usable cloudflared without touching the network: one on PATH (the
 * user installed and trusts it), else the pinned binary in `cacheDir`,
 * re-verified against its pinned hash on every call so a tampered cache is
 * never executed. Returns null when neither exists; the caller then asks the
 * user before calling `downloadCloudflared`.
 */
export async function resolveCloudflared(opts: {
  cacheDir: string;
  /** Skip the PATH lookup (tests). */
  ignorePath?: boolean;
  platform?: CloudflaredPlatform | null;
  /** Overrides the pinned asset (tests only). */
  asset?: CloudflaredAsset;
}): Promise<CloudflaredLocation | null> {
  if (!opts.ignorePath) {
    const onPath = Bun.which("cloudflared");
    if (onPath) return { path: onPath, source: "path" };
  }
  const platform = opts.platform === undefined ? cloudflaredPlatform() : opts.platform;
  const asset = opts.asset ?? (platform ? CLOUDFLARED_ASSETS[platform] : null);
  if (!asset) return null;
  const path = cachedCloudflaredPath(opts.cacheDir);
  if (!(await Bun.file(path).exists())) return null;
  if ((await sha256File(path)) !== asset.binarySha256) return null;
  return { path, source: "cache" };
}

export class CloudflaredDownloadError extends Error {
  override name = "CloudflaredDownloadError";
}

export interface DownloadOptions {
  cacheDir: string;
  platform?: CloudflaredPlatform | null;
  /** Injected for tests; defaults to global fetch. */
  fetch?: typeof fetch;
  /** Overrides the pinned asset (tests only). */
  asset?: CloudflaredAsset;
  signal?: AbortSignal;
  onProgress?: (received: number, total: number | null) => void;
}

/**
 * Download the pinned cloudflared into `cacheDir` and verify it. This is the
 * only function in the package that downloads anything, and nothing calls it
 * implicitly: the CLI must gate it behind explicit user consent.
 *
 * Both the archive and the extracted executable are checked against pinned
 * SHA-256 values before the file is made executable and moved into place.
 */
export async function downloadCloudflared(opts: DownloadOptions): Promise<string> {
  const platform = opts.platform === undefined ? cloudflaredPlatform() : opts.platform;
  if (!platform && !opts.asset) {
    throw new CloudflaredDownloadError(
      `no pinned cloudflared for ${process.platform}/${process.arch}`,
    );
  }
  const asset = opts.asset ?? CLOUDFLARED_ASSETS[platform!];
  ensureSecureDir(opts.cacheDir);
  const work = mkdtempSync(join(opts.cacheDir, ".download-"));
  try {
    const response = await (opts.fetch ?? fetch)(asset.url, {
      redirect: "follow",
      signal: opts.signal,
    });
    if (!response.ok || !response.body) {
      throw new CloudflaredDownloadError(`download failed: HTTP ${response.status}`);
    }
    const declared = Number(response.headers.get("content-length"));
    const total = Number.isFinite(declared) && declared > 0 ? declared : null;
    if (total !== null && total > asset.maxBytes)
      throw new CloudflaredDownloadError("download too large");

    const assetPath = join(work, "asset");
    const sink = Bun.file(assetPath).writer();
    const hasher = new Bun.CryptoHasher("sha256");
    let received = 0;
    try {
      for await (const chunk of response.body) {
        received += chunk.byteLength;
        if (received > asset.maxBytes) throw new CloudflaredDownloadError("download too large");
        hasher.update(chunk);
        sink.write(chunk);
        opts.onProgress?.(received, total);
      }
    } finally {
      await sink.end();
    }
    if (hasher.digest("hex") !== asset.assetSha256) {
      throw new CloudflaredDownloadError("checksum mismatch; refusing to use the download");
    }

    let binaryPath = assetPath;
    if (asset.archive === "tgz") {
      const out = join(work, "x");
      ensureSecureDir(out);
      // Extract only the one member we need; tar refuses absolute/.. paths by default.
      const tar = Bun.spawnSync(["tar", "-xzf", assetPath, "-C", out, "cloudflared"], {
        stdio: ["ignore", "ignore", "pipe"],
      });
      if (tar.exitCode !== 0) throw new CloudflaredDownloadError("could not extract cloudflared");
      binaryPath = join(out, "cloudflared");
    }
    if ((await sha256File(binaryPath)) !== asset.binarySha256) {
      throw new CloudflaredDownloadError("extracted binary checksum mismatch");
    }
    chmodSync(binaryPath, 0o700);
    const target = cachedCloudflaredPath(opts.cacheDir);
    safeUnlink(target);
    renameSync(binaryPath, target);
    return target;
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}
