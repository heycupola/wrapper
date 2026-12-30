const encoder = new TextEncoder();
const base64url = (bytes: Uint8Array | string) =>
  Buffer.from(typeof bytes === "string" ? encoder.encode(bytes) : bytes).toString("base64url");

/** The key inside a PEM file, or `undefined` when it isn't one. */
function der(pem: string) {
  const body = pem.replace(/-----[A-Z ]+-----/g, "").replace(/\s+/g, "");
  return body ? Buffer.from(body, "base64") : undefined;
}

const kinds = {
  ES256: [{ name: "ECDSA", namedCurve: "P-256" }, { name: "ECDSA", hash: "SHA-256" }],
  RS256: [{ name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" }, { name: "RSASSA-PKCS1-v1_5" }],
} as const;

/** A signed token from a private key in PKCS #8 PEM form. */
export async function sign(
  alg: keyof typeof kinds,
  pem: string,
  header: Record<string, string>,
  claims: Record<string, unknown>,
) {
  const bytes = der(pem.replaceAll("\\n", "\n"));
  if (!bytes) throw new Error("The signing key is not a PEM file.");
  const [imported, signing] = kinds[alg];
  const key = await crypto.subtle.importKey("pkcs8", bytes, imported, false, ["sign"]);
  const text = `${base64url(JSON.stringify({ alg, ...header }))}.${base64url(JSON.stringify(claims))}`;
  const signature = await crypto.subtle.sign(signing, key, encoder.encode(text));
  return `${text}.${base64url(new Uint8Array(signature))}`;
}
