function webUrl(text) {
  let u;
  try {
    u = new URL(String(text ?? "").trim());
  } catch {
    return null;
  }
  return u.protocol === "http:" || u.protocol === "https:" ? u : null;
}

export function relayOrigin(text) {
  const u = webUrl(text);
  return u && !u.username && !u.password ? u.origin : "";
}

export function webLink(text) {
  return webUrl(text)?.href ?? "";
}

export function pickRelay(asked, usual, here) {
  const o = relayOrigin(asked);
  if (!o || o === relayOrigin(usual)) return { relay: usual, override: "", foreign: false };
  return { relay: o, override: o, foreign: o !== relayOrigin(here) };
}

export function lobbyKeys(code, relay, usual) {
  const o = relayOrigin(relay);
  const keys = [`lobby:${code}@${o}`];
  if (o && o === relayOrigin(usual)) keys.push(`lobby:${code}`);
  return keys;
}
