import { describe, expect, test } from "bun:test";
import { formatControlsHint, formatSessionHud } from "../util/feedback";

describe("session HUD", () => {
  test("formats persistent host state", () => {
    expect(
      formatSessionHud({
        role: "host",
        sessionTag: "ABC123",
        status: "local",
      }),
    ).toBe("wrapper • host • ABC123 • local");
  });

  test("formats host prefix controls", () => {
    expect(
      formatSessionHud({
        role: "host",
        sessionTag: "ABC123",
        status: "shared",
        armed: true,
      }),
    ).toBe("● host • ABC123 • shared | s share • u unshare • w typing • ? status");
  });

  test("shows watch-only access while shared", () => {
    expect(
      formatSessionHud({
        role: "host",
        sessionTag: "ABC123",
        status: "shared",
        guestAccess: "view",
      }),
    ).toBe("wrapper • host • ABC123 • shared • view");
  });

  test("formats viewer prefix controls", () => {
    expect(
      formatSessionHud({
        role: "viewer",
        sessionTag: "XYZ789",
        status: "local",
        armed: true,
      }),
    ).toBe("● viewer • XYZ789 • local | d detach • ? status");
  });

  test("provides discoverability hints for both roles", () => {
    expect(formatControlsHint("host")).toContain("Ctrl+\\");
    expect(formatControlsHint("host", "Ctrl+G")).toContain("Ctrl+G");
    expect(formatControlsHint("host")).toContain("w typing");
    expect(formatControlsHint("viewer")).toContain("d detach");
  });
});
