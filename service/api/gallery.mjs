import { randomUUID } from "node:crypto";
import { publication } from "../core/gallery.mjs";
import { list, exists, save } from "../db/gallery.mjs";
export async function handler(event) {
  const reply = (statusCode, data = {}) => ({
    statusCode,
    headers: {
      "Content-Type": "application/json",
      "Cache-Control":
        statusCode === 200 ? "public, max-age=0, s-maxage=3600" : "no-store",
    },
    body: JSON.stringify(data),
  });
  const work = event.pathParameters?.id;
  if (work !== undefined && !/^\d{13}-[a-f0-9-]{36}$/.test(work))
    return reply(400);
  const pk = work || "works";
  if (event.requestContext.http.method === "GET")
    return reply(200, await list(pk));
  const claims = event.requestContext.authorizer?.jwt?.claims;
  if (!claims?.sub || claims.token_use !== "access") return reply(401);
  let payload;
  try {
    if (event.isBase64Encoded || event.body.length > 50000) return reply(400);
    payload = publication(JSON.parse(event.body), work);
  } catch {
    return reply(400);
  }
  if (work && !(await exists(work))) return reply(404);
  const id = Date.now() + "-" + randomUUID();
  await save(pk, id, claims.sub, payload);
  return reply(201, { id });
}
