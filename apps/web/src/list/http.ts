export const answer = (status: number) =>
  new Response(null, { status, headers: { "Cache-Control": "no-store" } });

export const ready = () => Boolean(process.env.RESEND_API_KEY);

/** The JSON body, or an empty object. */
export async function body(request: Request): Promise<Record<string, unknown>> {
  try {
    const text = await request.text();
    const value = text.length <= 4096 && JSON.parse(text);
    return value && typeof value === "object" ? value : {};
  } catch {
    return {};
  }
}

/** Runs the work and answers with what it gives, if anything. A failure is logged without the address. */
export async function attempt(work: () => Promise<object | void>) {
  try {
    const result = await work();
    return result ? Response.json(result, { headers: { "Cache-Control": "no-store" } }) : answer(204);
  } catch (error) {
    console.error(error instanceof Error ? error.message : "Unknown error");
    return answer(502);
  }
}
