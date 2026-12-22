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
    lower.includes("soundcloud.com") ||
    lower.includes("bandcamp.com")
  );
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
