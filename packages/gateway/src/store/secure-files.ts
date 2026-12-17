/**
 * Owner-only files: 0700 directories, 0600 files, atomic replacement.
 * Every secret the gateway keeps (static key, token hashes, control token)
 * goes through here.
 */
import {
  chmodSync,
  closeSync,
  fsyncSync,
  linkSync,
  mkdirSync,
  openSync,
  readFileSync,
  renameSync,
  statSync,
  unlinkSync,
  writeSync,
} from "node:fs";
import { basename, dirname, join } from "node:path";
import { randomBytes } from "../crypto/primitives";
import { encodeHex } from "@repo/protocol";

export const DIR_MODE = 0o700;
export const FILE_MODE = 0o600;
/** Files this package reads are small; anything bigger is not ours. */
const MAX_READ_BYTES = 1024 * 1024;

/** Create `dir` (and parents) and force mode 0700 on `dir` itself. */
export function ensureSecureDir(dir: string): void {
  mkdirSync(dir, { recursive: true, mode: DIR_MODE });
  const st = statSync(dir);
  if (!st.isDirectory()) throw new Error(`${dir} is not a directory`);
  if (typeof process.getuid === "function" && st.uid !== process.getuid()) {
    throw new Error(`${dir} is not owned by the current user`);
  }
  if ((st.mode & 0o777) !== DIR_MODE) chmodSync(dir, DIR_MODE);
}

function writeTemp(path: string, contents: string): string {
  const tmp = join(dirname(path), `.${basename(path)}.${encodeHex(randomBytes(6))}.tmp`);
  const fd = openSync(tmp, "wx", FILE_MODE);
  try {
    writeSync(fd, contents);
    fsyncSync(fd);
  } catch (err) {
    closeSync(fd);
    safeUnlink(tmp);
    throw err;
  }
  closeSync(fd);
  return tmp;
}

/** Write via a sibling temp file and rename, so readers never see a torn file. */
export function writeFileAtomic(path: string, contents: string): void {
  ensureSecureDir(dirname(path));
  const tmp = writeTemp(path, contents);
  try {
    renameSync(tmp, path);
  } catch (err) {
    safeUnlink(tmp);
    throw err;
  }
}

/**
 * Atomically create `path` only if it does not exist (hard link of a fully
 * written temp file). Returns false when the file already exists.
 */
export function createFileExclusive(path: string, contents: string): boolean {
  ensureSecureDir(dirname(path));
  const tmp = writeTemp(path, contents);
  try {
    linkSync(tmp, path);
    return true;
  } catch (err) {
    if ((err as NodeJS.ErrnoException).code === "EEXIST") return false;
    throw err;
  } finally {
    safeUnlink(tmp);
  }
}

export type ReadResult =
  | { kind: "missing" }
  | { kind: "ok"; text: string }
  | { kind: "error"; error: Error };

/**
 * Read a small owner-only file. A file readable by group/other is tightened
 * to 0600 rather than trusted as-is or rejected, since we created it.
 */
export function readSecureFile(path: string): ReadResult {
  try {
    const st = statSync(path);
    if (!st.isFile()) return { kind: "error", error: new Error("not a regular file") };
    if (st.size > MAX_READ_BYTES) return { kind: "error", error: new Error("file too large") };
    if (typeof process.getuid === "function" && st.uid !== process.getuid()) {
      return { kind: "error", error: new Error("file not owned by the current user") };
    }
    if ((st.mode & 0o077) !== 0) chmodSync(path, FILE_MODE);
    return { kind: "ok", text: readFileSync(path, "utf8") };
  } catch (err) {
    if ((err as NodeJS.ErrnoException).code === "ENOENT") return { kind: "missing" };
    return { kind: "error", error: err as Error };
  }
}

export function safeUnlink(path: string): void {
  try {
    unlinkSync(path);
  } catch {
    // already gone
  }
}
