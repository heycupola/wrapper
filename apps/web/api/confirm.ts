import { answer, attempt, body, ready } from "../src/list/http.js";
import { join } from "../src/list/members.js";
import { open } from "../src/list/token.js";

export async function POST(request: Request) {
  if (!ready()) return answer(503);
  const email = open("confirm", (await body(request)).token);
  if (!email) return answer(410);
  return attempt(() => join(email));
}
