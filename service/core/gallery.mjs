export function publication(input, comment) {
  function field(key, max) {
    const value = input?.[key];
    if (typeof value !== "string" || !value.trim() || value.length > max)
      throw new Error(key);
    return value;
  }
  if (comment) return { text: field("text", 800) };
  const source = new URL(field("source", 500));
  if (source.protocol !== "https:" || source.username || source.password)
    throw new Error("source");
  const theme = field("theme", 20);
  if (!["ink", "paper", "forest"].includes(theme)) throw new Error("theme");
  return {
    title: field("title", 80),
    source: source.href,
    credit: field("credit", 200),
    code: field("code", 6000),
    note: field("note", 800),
    theme,
  };
}
