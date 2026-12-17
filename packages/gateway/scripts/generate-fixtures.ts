import { writeFileSync } from "node:fs";
import { GATEWAY_FIXTURES_PATH, buildGatewayFixtures, serializeFixtures } from "./fixtures";

writeFileSync(GATEWAY_FIXTURES_PATH, serializeFixtures(buildGatewayFixtures()));
// The repo formatter owns the final layout; the staleness test compares parsed JSON.
const fmt = Bun.spawnSync(["bunx", "oxfmt", GATEWAY_FIXTURES_PATH], {
  stdio: ["ignore", "ignore", "inherit"],
});
if (fmt.exitCode !== 0) process.exit(fmt.exitCode ?? 1);
console.log(`wrote ${GATEWAY_FIXTURES_PATH}`);
