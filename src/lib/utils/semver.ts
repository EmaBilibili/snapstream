/**
 * Parses a semantic version string (e.g. "v0.2.1", "0.2.1-beta.1") into
 * comparable numeric segments and optional prerelease identifier.
 */
interface ParsedVersion {
  parts: [number, number, number];
  prerelease: string | null;
}

export function normalizeVersion(raw: string): string {
  return raw.trim().replace(/^v/i, "");
}

function parseVersion(raw: string): ParsedVersion | null {
  const cleaned = normalizeVersion(raw);
  const match = /^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/.exec(cleaned);
  if (!match) return null;
  return {
    parts: [Number(match[1]), Number(match[2]), Number(match[3])],
    prerelease: match[4] ?? null
  };
}

/**
 * Compares two semver strings:
 *  > 0 if `a > b`
 *  < 0 if `a < b`
 *  0   if equal (or unparseable)
 */
export function compareVersions(a: string, b: string): number {
  const pa = parseVersion(a);
  const pb = parseVersion(b);
  if (!pa || !pb) return 0;

  for (let i = 0; i < 3; i += 1) {
    if (pa.parts[i] !== pb.parts[i]) {
      return pa.parts[i] > pb.parts[i] ? 1 : -1;
    }
  }

  // Release > prerelease when core versions match
  if (pa.prerelease === pb.prerelease) return 0;
  if (pa.prerelease === null) return 1;
  if (pb.prerelease === null) return -1;

  const aIds = pa.prerelease.split(".");
  const bIds = pb.prerelease.split(".");
  const len = Math.max(aIds.length, bIds.length);
  for (let i = 0; i < len; i += 1) {
    const ai = aIds[i];
    const bi = bIds[i];
    if (ai === undefined) return -1;
    if (bi === undefined) return 1;
    const aNum = /^\d+$/.test(ai);
    const bNum = /^\d+$/.test(bi);
    if (aNum && bNum) {
      const diff = Number(ai) - Number(bi);
      if (diff !== 0) return diff > 0 ? 1 : -1;
    } else if (aNum !== bNum) {
      return aNum ? -1 : 1;
    } else if (ai !== bi) {
      return ai > bi ? 1 : -1;
    }
  }
  return 0;
}

export function isNewerVersion(candidate: string, current: string): boolean {
  return compareVersions(candidate, current) > 0;
}
