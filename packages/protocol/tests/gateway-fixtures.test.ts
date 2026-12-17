import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import {
  GATEWAY_CLOSE_CODES,
  GATEWAY_ERROR_CODES,
  GATEWAY_PROTOCOL_VERSION,
  classifyDeviceMessage,
  classifyGatewayAddress,
  classifyGatewayMessage,
  formatPairingCode,
  normalizeGatewayAddress,
  normalizePairingCode,
  parsePairingUri,
} from "../index";

/**
 * Checks the non-cryptographic sections of `gateway-v1.json` against this
 * package. The Noise sections are replayed by `@repo/gateway`, which also
 * owns the generator and fails when this file is stale.
 */
const fixtures = JSON.parse(
  readFileSync(new URL("../fixtures/gateway-v1.json", import.meta.url), "utf8"),
);
const utf8 = new TextEncoder();

describe("gateway-v1.json (protocol sections)", () => {
  test("header and constants match this package", () => {
    expect(fixtures.fixtureFormatVersion).toBe(1);
    expect(fixtures.protocolVersion).toBe(GATEWAY_PROTOCOL_VERSION);
    expect(fixtures.constants.closeCodes).toEqual(GATEWAY_CLOSE_CODES);
    expect(fixtures.constants.errorCodes).toEqual([...GATEWAY_ERROR_CODES]);
  });

  test("case names are unique per section", () => {
    for (const list of [
      fixtures.controlMessages.valid,
      fixtures.controlMessages.invalid,
      fixtures.pairingUris.valid,
      fixtures.pairingUris.invalid,
      fixtures.negative,
      fixtures.framing,
    ]) {
      const names = list.map((c: { name: string }) => c.name);
      expect(new Set(names).size).toBe(names.length);
    }
  });

  const classify = (direction: string, json: string) =>
    direction === "device-to-gateway"
      ? classifyDeviceMessage(utf8.encode(json))
      : classifyGatewayMessage(utf8.encode(json));

  for (const c of fixtures.controlMessages.valid) {
    test(`control message parses: ${c.name}`, () => {
      const result = classify(c.direction, c.json);
      expect(result.kind).toBe("control");
      if (result.kind === "control") expect(result.message).toEqual(c.parsed);
    });
  }

  for (const c of fixtures.controlMessages.invalid) {
    test(`control message rejected: ${c.name}`, () => {
      expect(classify(c.direction, c.json).kind).toBe(c.expect);
    });
  }

  for (const c of fixtures.pairingUris.valid) {
    test(`pairing URI parses: ${c.name}`, () => {
      expect(parsePairingUri(c.uri)).toEqual(c.parsed);
    });
  }

  for (const c of fixtures.pairingUris.invalid) {
    test(`pairing URI rejected: ${c.name}`, () => {
      expect(parsePairingUri(c.uri)).toBeNull();
    });
  }

  test("pairing code normalisation and formatting", () => {
    for (const c of fixtures.pairingUris.codes) {
      expect(normalizePairingCode(c.input)).toBe(c.normalized);
      if (c.formatted) expect(formatPairingCode(c.input)).toBe(c.formatted);
    }
  });

  test("address normalisation and classification", () => {
    for (const c of fixtures.addresses.valid) {
      expect(normalizeGatewayAddress(c.input)).toBe(c.normalized);
      expect(classifyGatewayAddress(c.input)).toBe(c.class);
    }
    for (const input of fixtures.addresses.invalid) {
      expect(normalizeGatewayAddress(input)).toBeNull();
    }
  });
});
