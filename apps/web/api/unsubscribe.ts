import { answer, attempt, body, ready } from "../src/list/http.js";
import { leave } from "../src/list/members.js";
import { open } from "../src/list/token.js";

/** From the page, with the token in the body, or from a mail app, with it in the query. */
export async function POST(request: Request) {
  if (!ready()) return answer(503);
  const token = new URL(request.url).searchParams.get("token") ?? (await body(request)).token;
  const email = open("unsubscribe", token);
  if (!email) return answer(410);
  return attempt(() => leave(email));
}
