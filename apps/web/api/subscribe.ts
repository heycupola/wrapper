import { answer, attempt, body, ready } from "../src/list/http.js";
import { askToConfirm, normalize } from "../src/list/members.js";

export async function POST(request: Request) {
  if (!ready()) return answer(503);
  // Browsers send this with every request a page makes. Another site gets no
  // further, and neither does a form post, which can't send JSON.
  if (request.headers.get("sec-fetch-site") !== "same-origin") return answer(403);
  if (!request.headers.get("content-type")?.startsWith("application/json")) return answer(415);
  const { email, website } = await body(request);
  // Only a bot fills in the hidden field. It gets the same answer as a person.
  if (website) return answer(204);
  const address = normalize(email);
  if (!address) return answer(400);
  return attempt(() => askToConfirm(address));
}
