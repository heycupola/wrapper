import { answer, body } from "../src/list/http.js";
import * as apns from "../src/push/apns.js";
import * as fcm from "../src/push/fcm.js";

const services = { apns, fcm };

/**
 * Passes one sealed notification from a computer to Apple or Google
 * (GATEWAY.md section 4.5). Nothing is stored, and the token and the sealed
 * bytes are never logged.
 */
export async function POST(request: Request) {
  // A gateway is not a browser. A page gets no further.
  if (request.headers.has("origin") || request.headers.has("sec-fetch-site")) return answer(403);
  if (!request.headers.get("content-type")?.startsWith("application/json")) return answer(415);
  const { v, service, token, sandbox, data } = await body(request);
  if (
    v !== 1 ||
    (service !== "apns" && service !== "fcm") ||
    typeof token !== "string" ||
    !/^[A-Za-z0-9_:.-]{1,1024}$/.test(token) ||
    typeof data !== "string" ||
    // A nonce and a tag at least, 1024 bytes at most.
    !/^[A-Za-z0-9_-]{38,1366}$/.test(data) ||
    (sandbox !== undefined && typeof sandbox !== "boolean")
  ) {
    return answer(400);
  }
  if (!services[service].ready()) return answer(503);
  try {
    return answer(service === "apns" ? await apns.send(token, data, sandbox === true) : await fcm.send(token, data));
  } catch (error) {
    console.error(error instanceof Error ? error.message : "Unknown error");
    return answer(502);
  }
}
