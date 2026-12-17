import { describe, expect, test } from "bun:test";
import { qrModules, renderTerminalQr } from "../src/qr/terminal-qr";

// oxlint-disable-next-line no-control-regex
const SGR = /\u001b\[[0-9;]*m/g;

const URI =
  "wrapper://pair?v=1&k=q0Hm7d1WbH0m0E5bQ9CzS8m7pPZpXn3z1Fh0tq2W5Xk&c=7K3M9QXR&n=Can%E2%80%99s%20MacBook&a=ws%3A%2F%2F192.168.1.20%3A9727&a=wss%3A%2F%2Fquick-brown-fox.trycloudflare.com";

/** Turn half-block output back into a module grid (true = glyph ink). */
function decode(rendered: string): boolean[][] {
  const rows: boolean[][] = [];
  for (const line of rendered.replace(SGR, "").split("\n")) {
    const top: boolean[] = [];
    const bottom: boolean[] = [];
    for (const ch of line) {
      top.push(ch === "█" || ch === "▀");
      bottom.push(ch === "█" || ch === "▄");
    }
    rows.push(top, bottom);
  }
  return rows;
}

describe("terminal QR", () => {
  test("half blocks reproduce the module matrix exactly, with a light quiet zone", () => {
    const modules = qrModules(URI);
    const quiet = 2;
    const grid = decode(renderTerminalQr(URI, { quietZone: quiet }));
    const size = modules.length + quiet * 2;
    expect(grid[0]).toHaveLength(size);
    for (let y = 0; y < size; y++) {
      for (let x = 0; x < size; x++) {
        const expected = modules[y - quiet]?.[x - quiet] === true;
        expect(grid[y]![x]).toBe(expected);
      }
    }
  });

  test("paints explicit black on white so it works on any theme", () => {
    const lines = renderTerminalQr(URI).split("\n");
    for (const line of lines) {
      expect(line.startsWith("\u001b[38;5;16;48;5;231m")).toBe(true);
      expect(line.endsWith("\u001b[0m")).toBe(true);
    }
    expect([...lines[0]!.replace(SGR, "")].length).toBeLessThanOrEqual(80);
  });

  test("no-colour output can be inverted for dark terminals", () => {
    const plain = decode(renderTerminalQr(URI, { color: false }));
    const inverted = decode(renderTerminalQr(URI, { color: false, invert: true }));
    expect(renderTerminalQr(URI, { color: false })).not.toContain("\u001b");
    const n = qrModules(URI).length + 4;
    for (let y = 0; y < n; y++) {
      for (let x = 0; x < n; x++) expect(inverted[y]![x]).toBe(!plain[y]![x]);
    }
  });
});
