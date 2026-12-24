export interface PairingBuildInput {
  lan?: string | null;
  pub?: string | null;
  ts?: string | null;
  token: string;
}

export interface ParsedPairingUri {
  localIp: string;
  publicUrl: string;
  tailscaleIp: string;
  token: string;
}

const PAIRING_PREFIX_RE = /^snapstream:\/\/pair\?(.+)$/i;
const SAFE_VALUE_RE = /^[\x21-\x7e]+$/;
const SAFE_HOST_RE = /^[a-zA-Z0-9._:/\-[\]]+$/;

function cleanHost(value: string | null | undefined): string {
  return (value ?? "").trim().replace(/\/+$/, "");
}

function isValidHostOrIp(value: string): boolean {
  if (!value || value.length > 253) return false;
  if (!SAFE_HOST_RE.test(value)) return false;
  if (/^(?:javascript|data|file|vbscript):/i.test(value)) return false;
  if (/^https?:\/\//i.test(value)) {
    try {
      const parsed = new URL(value);
      return (parsed.protocol === "http:" || parsed.protocol === "https:") && Boolean(parsed.hostname);
    } catch {
      return false;
    }
  }
  return !value.includes("://");
}

function isValidPublicUrl(value: string): boolean {
  if (!value || value.length > 512) return false;
  if (!SAFE_VALUE_RE.test(value)) return false;
  try {
    const parsed = new URL(value);
    return (parsed.protocol === "https:" || parsed.protocol === "http:") && Boolean(parsed.hostname);
  } catch {
    return false;
  }
}

function isValidToken(value: string): boolean {
  return value.length >= 4 && value.length <= 256 && SAFE_VALUE_RE.test(value);
}

/**
 * Builds a single SnapStream pairing URI encoding available routes and Bearer token:
 * `snapstream://pair?lan=...&pub=...&ts=...&t=...`
 */
export function buildPairingUri(input: PairingBuildInput): string {
  const params = new URLSearchParams();
  const lan = cleanHost(input.lan);
  const pub = cleanHost(input.pub);
  const ts = cleanHost(input.ts);
  const token = input.token.trim();

  if (lan) params.set("lan", lan);
  if (pub) params.set("pub", pub);
  if (ts) params.set("ts", ts);
  if (token) params.set("t", token);

  const query = params.toString();
  return query ? `snapstream://pair?${query}` : "";
}

/**
 * Parses and strictly validates a `snapstream://pair?...` pairing URI.
 * Returns null if the URI is malformed, missing a valid token, or has no valid routes.
 */
export function parsePairingUri(raw: string): ParsedPairingUri | null {
  const trimmed = raw.trim();
  const match = PAIRING_PREFIX_RE.exec(trimmed);
  if (!match) return null;

  const params = new URLSearchParams(match[1]);
  const localIp = cleanHost(params.get("lan"));
  const publicUrl = cleanHost(params.get("pub"));
  const tailscaleIp = cleanHost(params.get("ts"));
  const token = (params.get("t") ?? "").trim();

  if (!isValidToken(token)) return null;
  if (!localIp && !publicUrl && !tailscaleIp) return null;

  if (localIp && !isValidHostOrIp(localIp)) return null;
  if (publicUrl && !isValidPublicUrl(publicUrl)) return null;
  if (tailscaleIp && !isValidHostOrIp(tailscaleIp)) return null;

  return {
    localIp,
    publicUrl,
    tailscaleIp,
    token
  };
}
