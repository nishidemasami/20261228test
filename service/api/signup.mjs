export async function handler(event) {
  const email = event.request.userAttributes.email?.trim().toLowerCase();
  const allowed = process.env.ALLOWED.split(",")
    .map((x) => x.trim().toLowerCase())
    .filter(Boolean);
  if (!email || !allowed.includes(email))
    throw new Error("Registration restricted");
  return event;
}
