/**
 * Pinned cloudflared release used when no `cloudflared` is on PATH.
 *
 * Verified 2026-12-17 by downloading each asset and hashing it locally; the
 * `assetSha256` values equal the `digest` GitHub publishes for each asset
 * (https://api.github.com/repos/cloudflare/cloudflared/releases/tags/2026.12.0).
 * Do not copy the darwin hashes from the release notes: the notes list the
 * pre-notarisation archives and differ from the published assets.
 *
 * To update:
 *   1. Pick a release at least a week old from
 *      https://github.com/cloudflare/cloudflared/releases.
 *   2. For each asset below: `curl -sSL -o f <url> && shasum -a 256 f`, and
 *      check the result against the asset `digest` in the GitHub API.
 *   3. For the darwin `.tgz` assets also `tar -xzf f` and hash the extracted
 *      `cloudflared` (`binarySha256`); for linux the asset is the binary.
 *   4. Run the tunnel tests and one live tunnel through the dev harness.
 */
export const CLOUDFLARED_VERSION = "2026.12.0";

export type CloudflaredPlatform = "darwin-arm64" | "darwin-x64" | "linux-arm64" | "linux-x64";

export interface CloudflaredAsset {
  url: string;
  /** SHA-256 of the downloaded asset. */
  assetSha256: string;
  /** SHA-256 of the executable (equals `assetSha256` when the asset is the binary). */
  binarySha256: string;
  archive: "tgz" | "none";
  /** Upper bound on the download, to stop a hostile mirror from filling the disk. */
  maxBytes: number;
}

const BASE = `https://github.com/cloudflare/cloudflared/releases/download/${CLOUDFLARED_VERSION}`;

export const CLOUDFLARED_ASSETS: Record<CloudflaredPlatform, CloudflaredAsset> = {
  "darwin-arm64": {
    url: `${BASE}/cloudflared-darwin-arm64.tgz`,
    assetSha256: "898c3fbb9660b56c1badc03e9cb978e9c503c206dc9ce611126da681de726d60",
    binarySha256: "95b34a85e06aa1d11e3b62fc305fa41078f33db0774f9c6ef5a298f52b1ba9dc",
    archive: "tgz",
    maxBytes: 64 * 1024 * 1024,
  },
  "darwin-x64": {
    url: `${BASE}/cloudflared-darwin-amd64.tgz`,
    assetSha256: "09d1bf18ac1659e14d008e4111be2e312b0227173ace39f96219c8e1fa3bf5a7",
    binarySha256: "0a36e20797f48bf8db09baa95a99a5f1293ebdc027b46ad9bc82b3166e0d791b",
    archive: "tgz",
    maxBytes: 64 * 1024 * 1024,
  },
  "linux-arm64": {
    url: `${BASE}/cloudflared-linux-arm64`,
    assetSha256: "113022beb797eb4bb1fa4a32f451aac7ea013dbfad1a55ee22b59c424bf2d373",
    binarySha256: "113022beb797eb4bb1fa4a32f451aac7ea013dbfad1a55ee22b59c424bf2d373",
    archive: "none",
    maxBytes: 96 * 1024 * 1024,
  },
  "linux-x64": {
    url: `${BASE}/cloudflared-linux-amd64`,
    assetSha256: "55a73f40dfac9bee4a3bde83d8e8ff9364ba35816c4921adca949dc4fb9ba3ef",
    binarySha256: "55a73f40dfac9bee4a3bde83d8e8ff9364ba35816c4921adca949dc4fb9ba3ef",
    archive: "none",
    maxBytes: 96 * 1024 * 1024,
  },
};
