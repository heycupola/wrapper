"use client";

import { useCallback, useEffect, useRef, useState } from "react";

/**
 * The pairing-code card, on a real clock. A pairing window from `wrapper pair`
 * lasts five minutes, so the meter here drains over five actual minutes rather
 * than a stylised loop: a visitor who waits sees the same code expire that the
 * copy describes. The clock is wall time, not frames, so it keeps counting
 * while the tab is hidden and shows the truth on return. A fresh code is shown
 * once the spent one has sat there long enough to read.
 */

/** Mirrors the pairing window in `packages/protocol/GATEWAY.md` (section 6). */
export const PAIRING_WINDOW_S = 300;
const EXPIRED_HOLD_MS = 2400;
/** The meter warms for the last stretch so the expiry is felt before it lands. */
const URGENT_S = 30;
/** The meter stops short of the clock that sits at its end. */
const METER_LENGTH = 40;
const METER_PATH = `M50 58h${METER_LENGTH}`;
/** The pairing-code alphabet: no I, L, O or U to misread. */
const CODE_ALPHABET = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const FIRST_CODE = "7N4K-WQ2M";

interface PairingCode {
  code: string;
  expiresAt: number;
}

export function PairingCodeArt() {
  const ref = useRef<SVGSVGElement>(null);
  const [visible, setVisible] = useState(false);
  const [pairing, setPairing] = useState<PairingCode | null>(null);
  const [remaining, setRemaining] = useState(PAIRING_WINDOW_S);
  // Both in one batch so a fresh code never paints a frame as expired.
  const reopen = useCallback((code?: string) => {
    setPairing(open(code));
    setRemaining(PAIRING_WINDOW_S);
  }, []);

  // Only run the clock while the card can be seen.
  useEffect(() => {
    const node = ref.current;
    if (!node || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(
      ([entry]) => setVisible(Boolean(entry?.isIntersecting)),
      { threshold: 0.4 },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  // The first window opens the first time the card is seen, so the five
  // minutes start when the visitor can watch them, not at page load.
  useEffect(() => {
    if (visible && pairing === null) reopen(FIRST_CODE);
  }, [visible, pairing, reopen]);

  useEffect(() => {
    if (!pairing || !visible) return;
    const tick = () => setRemaining(secondsLeft(pairing));
    tick();
    const interval = window.setInterval(tick, 250);
    return () => window.clearInterval(interval);
  }, [pairing, visible]);

  useEffect(() => {
    if (!pairing || !visible || remaining > 0) return;
    const handle = window.setTimeout(() => reopen(), EXPIRED_HOLD_MS);
    return () => window.clearTimeout(handle);
  }, [pairing, visible, remaining, reopen]);

  const code = pairing?.code ?? FIRST_CODE;
  const expired = pairing !== null && remaining === 0;
  const phase = expired ? "expired" : remaining <= URGENT_S ? "urgent" : "live";
  const drained = METER_LENGTH * (1 - remaining / PAIRING_WINDOW_S);

  return (
    <svg ref={ref} className="cardArt" viewBox="0 0 200 100" data-live aria-hidden="true">
      {/* Keyed by code so a fresh one drops in rather than morphing. */}
      <g key={code} className="artTicket" data-phase={phase}>
        <g filter="url(#artDrop)">
          <path
            className="artFace"
            d="M44 22h112a7 7 0 0 1 7 7v13a9 9 0 0 0 0 18v13a7 7 0 0 1-7 7H44a7 7 0 0 1-7-7V60a9 9 0 0 0 0-18V29a7 7 0 0 1 7-7Z"
          />
        </g>
        <path className="artPerf" d="M126 29v42" />
        <text className="artMono artTicketSerial" x="50" y="46">
          {code}
        </text>
        {/* The clock sits at the end of the meter it counts down, not beside
            the code: the two would overlap on that line. */}
        <path className="artMeterTrack" d={METER_PATH} />
        <path className="artMeter" d={METER_PATH} strokeDashoffset={drained} />
        <text className="artMono artTicketClock" x="112" y="61" textAnchor="end">
          {formatClock(remaining)}
        </text>
        {/* Kept short of x=154, where the notch bites into the stub. */}
        <g className="artBars">
          <path d="M132 40v22M136.5 40v22M141 40v22M145.5 40v22M150 40v22" />
        </g>
        {/* Now and then the stub is read, the way a phone scans the QR code. */}
        <path className="artScan" d="M130 37v28" />
        {/* Stamped over the print once the window has closed. */}
        <g className="artStamp">
          <rect x="50" y="39" width="62" height="24" rx="5" />
          <text x="81" y="55" textAnchor="middle">
            EXPIRED
          </text>
        </g>
      </g>
    </svg>
  );
}

function open(code = randomCode()): PairingCode {
  return { code, expiresAt: Date.now() + PAIRING_WINDOW_S * 1000 };
}

function secondsLeft(pairing: PairingCode): number {
  return Math.max(0, Math.ceil((pairing.expiresAt - Date.now()) / 1000));
}

function formatClock(seconds: number): string {
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}

function randomCode(): string {
  let code = "";
  for (let index = 0; index < 8; index += 1) {
    if (index === 4) code += "-";
    code += CODE_ALPHABET[Math.floor(Math.random() * CODE_ALPHABET.length)];
  }
  return code;
}
