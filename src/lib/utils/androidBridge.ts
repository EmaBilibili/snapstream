import type { AndroidSharePayload } from "$lib/types";
import { isHttpUrl } from "./format";

const URL_IN_TEXT_RE = /https?:\/\/[^\s"'<>]+/gi;
const TRAILING_PUNCT_RE = /[.,;!?)\]"']+$/;

function cleanExtractedUrl(raw: string): string {
  return raw.trim().replace(TRAILING_PUNCT_RE, "");
}

/**
 * Extracts all unique valid http(s) URLs from arbitrary pasted or shared text.
 */
export function extractHttpUrls(text: string): string[] {
  const matches = text.match(URL_IN_TEXT_RE);
  if (!matches) return [];
  const seen = new Set<string>();
  const result: string[] = [];
  for (const raw of matches) {
    const cleaned = cleanExtractedUrl(raw);
    if (isHttpUrl(cleaned) && !seen.has(cleaned)) {
      seen.add(cleaned);
      result.push(cleaned);
    }
  }
  return result;
}

function parseShareObject(obj: Record<string, unknown>): AndroidSharePayload | null {
  const rawUrl = typeof obj.url === "string" ? cleanExtractedUrl(obj.url) : "";
  const rawText =
    typeof obj.text === "string"
      ? obj.text.trim()
      : typeof obj.title === "string"
        ? obj.title.trim()
        : typeof obj.subject === "string"
          ? obj.subject.trim()
          : "";

  if (rawUrl && isHttpUrl(rawUrl)) {
    return { url: rawUrl, text: rawText };
  }

  if (rawText) {
    const urls = extractHttpUrls(rawText);
    if (urls.length > 0) {
      return { url: urls[0], text: rawText };
    }
  }

  return null;
}

export function parseAndroidShareInput(raw: unknown): AndroidSharePayload | null {
  if (typeof raw === "string") {
    const trimmed = raw.trim();
    if (!trimmed) return null;
    if (trimmed.startsWith("{")) {
      try {
        const parsed: unknown = JSON.parse(trimmed);
        if (typeof parsed === "object" && parsed !== null) {
          return parseShareObject(parsed as Record<string, unknown>);
        }
      } catch {
        // Fall through to URL extraction
      }
    }
    const urls = extractHttpUrls(trimmed);
    if (urls.length > 0) {
      return { url: urls[0], text: trimmed === urls[0] ? "" : trimmed };
    }
    return null;
  }

  if (typeof raw === "object" && raw !== null) {
    return parseShareObject(raw as Record<string, unknown>);
  }

  return null;
}

export function parseAndroidPairingInput(raw: unknown): string | null {
  if (typeof raw === "string") {
    const trimmed = raw.trim();
    if (/^snapstream:\/\/pair\?/i.test(trimmed)) return trimmed;
    if (trimmed.startsWith("{")) {
      try {
        const parsed: unknown = JSON.parse(trimmed);
        return parseAndroidPairingInput(parsed);
      } catch {
        return null;
      }
    }
    return null;
  }

  if (typeof raw === "object" && raw !== null) {
    const rec = raw as Record<string, unknown>;
    const candidate =
      typeof rec.uri === "string"
        ? rec.uri.trim()
        : typeof rec.url === "string"
          ? rec.url.trim()
          : "";
    if (/^snapstream:\/\/pair\?/i.test(candidate)) return candidate;
  }

  return null;
}

export function consumePendingAndroidShare(): AndroidSharePayload | null {
  if (typeof window === "undefined") return null;
  const bridge = window.__SNAPSTREAM_ANDROID__;
  if (!bridge || typeof bridge.consumePendingShare !== "function") return null;
  try {
    return parseAndroidShareInput(bridge.consumePendingShare());
  } catch {
    return null;
  }
}

export function consumePendingAndroidPairingUri(): string | null {
  if (typeof window === "undefined") return null;
  const bridge = window.__SNAPSTREAM_ANDROID__;
  if (!bridge || typeof bridge.consumePendingPairingUri !== "function") return null;
  try {
    return parseAndroidPairingInput(bridge.consumePendingPairingUri());
  } catch {
    return null;
  }
}

/**
 * Derives a clean human-readable fallback title from an Android share payload
 * when enqueueing immediately without waiting for metadata inspection.
 */
export function deriveSharedTitle(payload: AndroidSharePayload): string {
  const withoutUrl = payload.text
    .replace(payload.url, "")
    .replace(URL_IN_TEXT_RE, "")
    .replace(/\s+/g, " ")
    .trim();
  if (withoutUrl.length >= 2) {
    return withoutUrl.slice(0, 120);
  }
  try {
    const parsed = new URL(payload.url);
    return parsed.hostname.replace(/^www\./, "") || "Audio compartido";
  } catch {
    return "Audio compartido";
  }
}
