// Only public internet addresses may be written into DNS.
export function parseIPv4(s) {
  const m = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(String(s));
  if (!m) return null;
  const p = m.slice(1).map(Number);
  if (p.some((n) => n > 255)) return null;
  if (m.slice(1).some((x) => x.length > 1 && x.startsWith("0"))) return null;
  return p;
}

export function isPublicIPv4(s) {
  const p = parseIPv4(s);
  if (!p) return false;
  const [a, b, c] = p;
  if (a === 0 || a === 10 || a === 127 || a >= 224) return false;
  if (a === 100 && b >= 64 && b <= 127) return false;
  if (a === 169 && b === 254) return false;
  if (a === 172 && b >= 16 && b <= 31) return false;
  if (a === 192 && b === 0 && (c === 0 || c === 2)) return false;
  if (a === 192 && b === 168) return false;
  if (a === 198 && (b === 18 || b === 19)) return false;
  if (a === 198 && b === 51 && c === 100) return false;
  if (a === 203 && b === 0 && c === 113) return false;
  return true;
}

export function parseIPv6(s) {
  s = String(s);
  if (!/^[0-9a-fA-F:]+$/.test(s) || !s.includes(":")) return null;
  const halves = s.split("::");
  if (halves.length > 2) return null;
  const toGroups = (t) => (t === "" ? [] : t.split(":"));
  const head = toGroups(halves[0]);
  const tail = halves.length === 2 ? toGroups(halves[1]) : [];
  const all = [...head, ...tail];
  if (all.some((g) => !/^[0-9a-fA-F]{1,4}$/.test(g))) return null;
  if (halves.length === 1 && head.length !== 8) return null;
  if (halves.length === 2 && head.length + tail.length > 7) return null;
  const fill = halves.length === 2 ? new Array(8 - head.length - tail.length).fill("0") : [];
  return [...head, ...fill, ...tail].map((g) => parseInt(g, 16));
}

export function isPublicIPv6(s) {
  const g = parseIPv6(s);
  if (!g) return false;
  // Global unicast is 2000::/3. Documentation range 2001:db8::/32 is not public.
  if ((g[0] & 0xe000) !== 0x2000) return false;
  if (g[0] === 0x2001 && g[1] === 0x0db8) return false;
  return true;
}

// The "neighbourhood" of an address: the /24 for IPv4, the first 3 groups (/48) for IPv6.
export function netKey(ip) {
  const v4 = parseIPv4(ip);
  if (v4) return v4.slice(0, 3).join(".");
  const v6 = parseIPv6(ip);
  return v6 ? v6.slice(0, 3).join(":") : String(ip);
}

export const isPublicIp = (s) => isPublicIPv4(s) || isPublicIPv6(s);
export const recordType = (ip) => (ip.includes(":") ? "AAAA" : "A");
