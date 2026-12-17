import {
  GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
  WrapperMessageSchema,
  encodeMessage,
  type WrapperMessage,
} from "@repo/protocol";

const utf8 = new TextEncoder();
/** Frames from the session host are trusted more, but still bounded. */
export const MAX_UPSTREAM_FRAME_BYTES = 1024 * 1024;

/** Parse a frame from the loopback session host. Null when invalid or oversized. */
export function parseUpstreamFrame(raw: string | ArrayBuffer | Uint8Array): WrapperMessage | null {
  const text = typeof raw === "string" ? raw : new TextDecoder().decode(raw);
  if (text.length > MAX_UPSTREAM_FRAME_BYTES) return null;
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    return null;
  }
  const parsed = WrapperMessageSchema.safeParse(json);
  return parsed.success ? parsed.data : null;
}

/**
 * Encode a session frame as one or more logical messages that each fit the
 * section 3.2 limit. Only `output` can be oversized in practice (64K
 * characters of escape-heavy terminal data can JSON-escape past 128 KiB), so
 * it is split by halving its data at a code point boundary; any other frame
 * that does not fit is dropped (returns []).
 */
export function encodeFrameForDevice(
  frame: WrapperMessage,
  maxBytes = GATEWAY_MAX_LOGICAL_MESSAGE_BYTES,
): Uint8Array[] {
  const bytes = utf8.encode(encodeMessage(frame));
  if (bytes.length <= maxBytes) return [bytes];
  if (frame.type !== "output" || frame.data.length < 2) return [];
  let mid = Math.floor(frame.data.length / 2);
  const code = frame.data.charCodeAt(mid - 1);
  if (code >= 0xd800 && code <= 0xdbff) mid += 1;
  return [
    ...encodeFrameForDevice({ ...frame, data: frame.data.slice(0, mid) }, maxBytes),
    ...encodeFrameForDevice({ ...frame, data: frame.data.slice(mid) }, maxBytes),
  ];
}
