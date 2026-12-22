#!/usr/bin/env node
/**
 * Downloads the standalone yt-dlp sidecar binary required by Tauri v2
 * `bundle.externalBin` for the current platform (or specified target triple)
 * and verifies its SHA-256 checksum against the official `SHA2-256SUMS` file.
 *
 * Usage:
 *   node scripts/fetch-sidecars.mjs
 *   node scripts/fetch-sidecars.mjs --target x86_64-unknown-linux-gnu
 *   node scripts/fetch-sidecars.mjs --target x86_64-pc-windows-msvc
 *   node scripts/fetch-sidecars.mjs --all
 */

import { createHash } from "node:crypto";
import { chmodSync, mkdirSync, renameSync, unlinkSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const BINARIES_DIR = resolve(__dirname, "..", "src-tauri", "binaries");
const BASE_URL = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";

const TARGETS = {
  "x86_64-unknown-linux-gnu": {
    asset: "yt-dlp_linux",
    output: "yt-dlp-x86_64-unknown-linux-gnu",
    executable: true,
  },
  "x86_64-pc-windows-msvc": {
    asset: "yt-dlp.exe",
    output: "yt-dlp-x86_64-pc-windows-msvc.exe",
    executable: false,
  },
};

function detectHostTarget() {
  if (process.platform === "linux" && process.arch === "x64") {
    return "x86_64-unknown-linux-gnu";
  }
  if (process.platform === "win32" && process.arch === "x64") {
    return "x86_64-pc-windows-msvc";
  }
  throw new Error(
    `Unsupported host platform/arch: ${process.platform}/${process.arch}. Pass --target explicitly.`,
  );
}

function parseSelectedTargets(argv) {
  if (argv.includes("--all")) {
    return Object.keys(TARGETS);
  }
  const idx = argv.indexOf("--target");
  if (idx !== -1) {
    const value = argv[idx + 1];
    if (!value || !TARGETS[value]) {
      throw new Error(
        `Invalid or missing --target value "${value ?? ""}". Supported: ${Object.keys(TARGETS).join(", ")}`,
      );
    }
    return [value];
  }
  return [detectHostTarget()];
}

async function fetchBuffer(url) {
  const res = await fetch(url, {
    redirect: "follow",
    headers: { "User-Agent": "SnapStream-Sidecar-Fetcher" },
  });
  if (!res.ok) {
    throw new Error(`HTTP ${res.status} while downloading ${url}`);
  }
  const arrayBuffer = await res.arrayBuffer();
  return Buffer.from(arrayBuffer);
}

function parseChecksums(text) {
  const map = new Map();
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    const match = line.match(/^([a-fA-F0-9]{64})\s+\*?(.+)$/);
    if (match) {
      map.set(match[2].trim(), match[1].toLowerCase());
    }
  }
  return map;
}

function sha256Hex(buffer) {
  return createHash("sha256").update(buffer).digest("hex");
}

async function main() {
  const selectedTargets = parseSelectedTargets(process.argv.slice(2));
  mkdirSync(BINARIES_DIR, { recursive: true });

  console.log("Fetching official yt-dlp SHA2-256SUMS...");
  const sumsBuffer = await fetchBuffer(`${BASE_URL}/SHA2-256SUMS`);
  const checksums = parseChecksums(sumsBuffer.toString("utf8"));

  for (const triple of selectedTargets) {
    const spec = TARGETS[triple];
    const expectedHash = checksums.get(spec.asset);
    if (!expectedHash) {
      throw new Error(`Checksum for ${spec.asset} not found in SHA2-256SUMS.`);
    }

    const url = `${BASE_URL}/${spec.asset}`;
    console.log(`Downloading ${spec.asset} -> src-tauri/binaries/${spec.output}...`);
    const binary = await fetchBuffer(url);
    const actualHash = sha256Hex(binary);

    if (actualHash !== expectedHash) {
      throw new Error(
        `SHA-256 mismatch for ${spec.asset}: expected ${expectedHash}, got ${actualHash}`,
      );
    }

    const destPath = join(BINARIES_DIR, spec.output);
    const tmpPath = `${destPath}.tmp`;
    try {
      writeFileSync(tmpPath, binary);
      if (spec.executable && process.platform !== "win32") {
        chmodSync(tmpPath, 0o755);
      }
      renameSync(tmpPath, destPath);
    } catch (err) {
      try {
        unlinkSync(tmpPath);
      } catch {
        // Ignore cleanup failure
      }
      throw err;
    }

    console.log(
      `Verified & installed ${spec.output} (${(binary.length / (1024 * 1024)).toFixed(1)} MB, sha256: ${actualHash.slice(0, 12)}...)`,
    );
  }
}

main().catch((err) => {
  console.error(`Error: ${err instanceof Error ? err.message : String(err)}`);
  process.exit(1);
});
