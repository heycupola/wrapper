import { describe, expect, test } from "bun:test";
import { isDevelopmentNodeEnv } from "../util/env";

describe("runtime environment defaults", () => {
  test("only explicit development and test modes use the dev namespace", () => {
    expect(isDevelopmentNodeEnv("development")).toBe(true);
    expect(isDevelopmentNodeEnv("TEST")).toBe(true);
    expect(isDevelopmentNodeEnv("production")).toBe(false);
    expect(isDevelopmentNodeEnv(undefined)).toBe(false);
  });
});
