import { encode } from "uqr";

export interface TerminalQrOptions {
  /** Light modules around the code. QR asks for 4; 2 scans reliably on a screen. Default 2. */
  quietZone?: number;
  /**
   * Paint explicit black-on-white (256-colour) so the code scans on light and
   * dark terminal themes alike. Default true; turn off for NO_COLOR or when
   * output is not a terminal.
   */
  color?: boolean;
  /**
   * Without colour, glyphs are drawn for dark modules, which suits dark text
   * on a light background. `invert` draws the light modules instead, for
   * light-on-dark terminals.
   */
  invert?: boolean;
}

const FG_BLACK_BG_WHITE = "\u001b[38;5;16;48;5;231m";
const RESET = "\u001b[0m";

/**
 * Render `text` as a QR code using half-block characters, two modules per
 * character cell vertically, so a ~200 character pairing URI fits in about
 * 60 columns.
 */
export function renderTerminalQr(text: string, opts: TerminalQrOptions = {}): string {
  const quiet = Math.max(0, Math.floor(opts.quietZone ?? 2));
  const color = opts.color ?? true;
  const { data } = encode(text, { ecc: "M", border: 0 });
  const size = data.length + quiet * 2;
  // Whether a glyph's ink stands for a dark module (black foreground) or a light one.
  const inkIsDark = color || opts.invert !== true;
  const dark = (x: number, y: number): boolean => {
    const row = data[y - quiet];
    return row?.[x - quiet] === true;
  };
  const ink = (x: number, y: number): boolean => (y < size ? dark(x, y) : false) === inkIsDark;

  const lines: string[] = [];
  for (let y = 0; y < size; y += 2) {
    let line = "";
    for (let x = 0; x < size; x++) {
      const top = ink(x, y);
      const bottom = ink(x, y + 1);
      line += top ? (bottom ? "█" : "▀") : bottom ? "▄" : " ";
    }
    lines.push(color ? `${FG_BLACK_BG_WHITE}${line}${RESET}` : line);
  }
  return lines.join("\n");
}

/** Module matrix (true = dark), for tests and non-terminal renderers. */
export function qrModules(text: string): boolean[][] {
  return encode(text, { ecc: "M", border: 0 }).data;
}
