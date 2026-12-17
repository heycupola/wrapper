import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, test } from "node:test";
import {
  copyInstallScript,
  INSTALL_SCRIPT_ROUTES,
  INSTALL_SCRIPT_SOURCE,
} from "../scripts/install-script";

describe("static installer", () => {
  test("is copied byte for byte under /install and /install.sh", () => {
    const dir = mkdtempSync(join(tmpdir(), "wrapper-web-install-"));
    try {
      const written = copyInstallScript(join(dir, "public"));
      assert.deepEqual(
        written,
        INSTALL_SCRIPT_ROUTES.map((route) => join(dir, "public", route)),
      );
      const source = readFileSync(INSTALL_SCRIPT_SOURCE);
      for (const target of written) {
        assert.ok(readFileSync(target).equals(source), `${target} differs from the CLI installer`);
      }
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  test("points at a shell script", () => {
    assert.match(readFileSync(INSTALL_SCRIPT_SOURCE, "utf8"), /^#!/);
  });
});
