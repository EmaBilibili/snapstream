const IMAGE_EXTENSION_RE = /\.(?:jpe?g|png|webp|gif|bmp|avif|tiff?)(?:\?.*)?$/i;

export function formatDuration(sec: number | null | undefined, fallback?: string | null): string {
  if (fallback && fallback.trim()) return fallback.trim();
  if (sec === null || sec === undefined || !Number.isFinite(sec) || sec <= 0) return "";
  const total = Math.floor(sec);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  if (hours > 0) {
    return `${hours}:${minutes.toString().padStart(2, "0")}:${seconds.toString().padStart(2, "0")}`;
  }
  return `${minutes}:${seconds.toString().padStart(2, "0")}`;
}

export function isHttpUrl(value: string): boolean {
  const trimmed = value.trim();
  if (!/^https?:\/\//i.test(trimmed)) return false;
  try {
    const parsed = new URL(trimmed);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export function isLikelyImageUrl(url: string): boolean {
  return IMAGE_EXTENSION_RE.test(url.trim());
}

export function isMusicPlatformUrl(url: string): boolean {
  const lower = url.toLowerCase();
  return (
    lower.includes("music.youtube.com") ||
    lower.includes("open.spotify.com") ||
    lower.includes("music.apple.com") ||
    lower.includes("deezer.com") ||
    lower.includes("soundcloud.com") ||
    lower.includes("bandcamp.com")
  );
}

export function isExplicitPlaylistUrl(rawUrl: string): boolean {
  const trimmed = rawUrl.trim();
  if (!trimmed) return false;
  try {
    const parsed = new URL(trimmed);
    const path = parsed.pathname.toLowerCase();
    if (path.includes("/playlist/") || path === "/playlist") {
      return true;
    }
    const listParam = parsed.searchParams.get("list")?.trim() ?? "";
    const videoParam = parsed.searchParams.get("v")?.trim() ?? "";
    return Boolean(listParam) && !videoParam;
  } catch {
    const lower = trimmed.toLowerCase();
    if (lower.includes("/playlist/") || /\/playlist(?:[/?#]|$)/.test(lower)) {
      return true;
    }
    return /[?&]list=[^&]+/.test(lower) && !/[?&]v=[^&]+/.test(lower);
  }
}

export function deriveProcessingStageLabel(speed: string): string {
  const lower = speed.trim().toLowerCase();
  if (!lower) return "Procesando";
  if (lower.includes("convirtiendo")) return "Convirtiendo";
  if (lower.includes("carátula") || lower.includes("caratula")) return "Carátula 1:1";
  if (lower.includes("letra") || lower.includes(".lrc")) return "Letras .lrc";
  if (lower.includes("replaygain")) return "ReplayGain";
  if (lower.includes("metadatos")) return "Metadatos";
  if (lower.includes("uniendo") || lower.includes("remux")) return "Uniendo";
  if (lower.includes("sponsorblock")) return "SponsorBlock";
  if (lower.includes("analizando")) return "Analizando";
  return "Procesando";
}

export function truncateText(text: string, maxLen: number): string {
  if (text.length <= maxLen) return text;
  return `${text.slice(0, Math.max(0, maxLen - 1))}…`;
}

export function formatReleaseDate(iso?: string | null): string {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleDateString("es-ES", {
    year: "numeric",
    month: "short",
    day: "numeric"
  });
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"] as const;
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  const decimals = idx === 0 ? 0 : val >= 100 ? 0 : val >= 10 ? 1 : 2;
  return `${val.toFixed(decimals)} ${units[idx]}`;
}

export function formatTimestampRelative(unixSec?: number | null): string {
  if (!unixSec || !Number.isFinite(unixSec) || unixSec <= 0) return "";
  const ms = unixSec > 1e12 ? unixSec : unixSec * 1000;
  const diffMin = Math.floor((Date.now() - ms) / 60_000);
  if (diffMin < 1) return "justo ahora";
  if (diffMin < 60) return `hace ${diffMin} min`;
  const diffHours = Math.floor(diffMin / 60);
  if (diffHours < 24) return `hace ${diffHours} h`;
  const date = new Date(ms);
  return date.toLocaleDateString("es-ES", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
}

export function extractErrorMessage(err: unknown): string {
  if (err instanceof Error && err.message) return err.message;
  if (typeof err === "string" && err.trim()) return err.trim();
  if (typeof err === "object" && err !== null) {
    const maybe = err as Record<string, unknown>;
    if (typeof maybe.message === "string" && maybe.message.trim()) {
      return maybe.message.trim();
    }
    if (typeof maybe.error === "string" && maybe.error.trim()) {
      return maybe.error.trim();
    }
    try {
      return JSON.stringify(err);
    } catch {
      return "Error desconocido";
    }
  }
  return "Error desconocido";
}

const NON_RETRYABLE_CODE_RE =
  /^(?:UNAUTHORIZED|AUTH_ERROR|FORBIDDEN|BAD_REQUEST|INVALID_INPUT|VALIDATION_ERROR|HTTP_4(?:00|01|03|04|22))$/i;

const NON_RETRYABLE_MSG_RE =
  /\b(?:401|403|400|404|422)\b|unauthorized|forbidden|token\s+inv|autentic|bad\s+request|invalid\s+url|url\s+no\s+v[aá]lida|unsupported\s+url/i;

const NETWORK_ERR_RE =
  /timeout|timed\s*out|tiempo\s+de\s+espera|network|offline|sin\s+conexi[oó]n|connection|conexi[oó]n|refused|rechazad|reset|unreachable|inalcanzable|dns|lookup|resolve|broken\s+pipe|\beof\b|failed\s+to\s+fetch|econn|enotfound|etimedout|ehostunreach|enetunreach|\b50[234]\b|error\s+sending\s+request|connect/i;

export function isNetworkOrTimeoutError(err: unknown): boolean {
  let code = "";
  if (typeof err === "object" && err !== null) {
    const rec = err as Record<string, unknown>;
    if (typeof rec.code === "string") code = rec.code;
  }
  const msg = extractErrorMessage(err);

  if (code && NON_RETRYABLE_CODE_RE.test(code)) return false;
  if (NON_RETRYABLE_MSG_RE.test(msg)) return false;
  return NETWORK_ERR_RE.test(code) || NETWORK_ERR_RE.test(msg);
}
