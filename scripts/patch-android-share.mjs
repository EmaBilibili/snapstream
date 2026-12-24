#!/usr/bin/env node
/**
 * Idempotently patches the Tauri v2 generated Android project so SnapStream:
 *  - Accepts Android Share intents ("Compartir -> SnapStream", text/plain URLs)
 *  - Handles `snapstream://pair?...` deep links
 *  - Requests optional camera access for in-app QR pairing scanning
 *  - Exposes a thread-safe `window.__SNAPSTREAM_ANDROID__` JS bridge and
 *    dispatches `snapstream-android-share` / `snapstream-android-pair` events
 *    from `MainActivity.kt`.
 *
 * Usage:
 *   node scripts/patch-android-share.mjs [android-project-dir]
 *
 * Defaults to `src-tauri/gen/android`.
 */

import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const DEFAULT_ANDROID_DIR = resolve(__dirname, "..", "src-tauri", "gen", "android");

const CAMERA_PERMISSION_LINE =
  '    <uses-permission android:name="android.permission.CAMERA" />';
const CAMERA_FEATURE_LINE =
  '    <uses-feature android:name="android.hardware.camera" android:required="false" />';

const SEND_INTENT_FILTER = [
  "            <intent-filter>",
  '                <action android:name="android.intent.action.SEND" />',
  '                <category android:name="android.intent.category.DEFAULT" />',
  '                <data android:mimeType="text/plain" />',
  "            </intent-filter>",
].join("\n");

const PAIR_INTENT_FILTER = [
  "            <intent-filter>",
  '                <action android:name="android.intent.action.VIEW" />',
  '                <category android:name="android.intent.category.DEFAULT" />',
  '                <category android:name="android.intent.category.BROWSABLE" />',
  '                <data android:scheme="snapstream" android:host="pair" />',
  "            </intent-filter>",
].join("\n");

/**
 * Recursively locates `MainActivity.kt` under `app/src/main/java`.
 * @param {string} rootDir
 * @returns {string | null}
 */
export function findMainActivity(rootDir) {
  if (!existsSync(rootDir)) return null;
  const entries = readdirSync(rootDir, { withFileTypes: true });
  for (const entry of entries) {
    const fullPath = join(rootDir, entry.name);
    if (entry.isDirectory()) {
      const found = findMainActivity(fullPath);
      if (found) return found;
    } else if (entry.isFile() && entry.name === "MainActivity.kt") {
      return fullPath;
    }
  }
  return null;
}

/**
 * Patches `AndroidManifest.xml` content idempotently.
 * @param {string} xml
 * @returns {string}
 */
export function patchAndroidManifestContent(xml) {
  let updated = xml;

  // 1. Ensure CAMERA permission & optional camera hardware feature before <application>
  const appTagMatch = updated.match(/^[ \t]*<application\b/m);
  if (!appTagMatch || appTagMatch.index === undefined) {
    throw new Error("AndroidManifest.xml is missing an <application> element.");
  }

  const linesToInsert = [];
  if (!/<uses-permission\b[^>]*android:name="android\.permission\.CAMERA"[^>]*\/?>/.test(updated)) {
    linesToInsert.push(CAMERA_PERMISSION_LINE);
  }
  if (!/<uses-feature\b[^>]*android:name="android\.hardware\.camera"[^>]*\/?>/.test(updated)) {
    linesToInsert.push(CAMERA_FEATURE_LINE);
  }
  if (linesToInsert.length > 0) {
    const insertAt = appTagMatch.index;
    updated =
      updated.slice(0, insertAt) +
      linesToInsert.join("\n") +
      "\n\n" +
      updated.slice(insertAt);
  }

  // 2. Locate .MainActivity opening tag and enforce android:launchMode="singleTask"
  const activityOpenRegex = /<activity\b[^>]*android:name="[^"]*\.MainActivity"[^>]*>/;
  const openMatch = updated.match(activityOpenRegex);
  if (!openMatch || openMatch.index === undefined) {
    throw new Error('AndroidManifest.xml is missing a ".MainActivity" <activity> declaration.');
  }

  const originalOpenTag = openMatch[0];
  let patchedOpenTag = originalOpenTag;
  if (/\bandroid:launchMode="[^"]*"/.test(patchedOpenTag)) {
    patchedOpenTag = patchedOpenTag.replace(
      /\bandroid:launchMode="[^"]*"/,
      'android:launchMode="singleTask"',
    );
  } else if (patchedOpenTag.includes("\n")) {
    patchedOpenTag = patchedOpenTag.replace(
      />$/,
      '\n            android:launchMode="singleTask">',
    );
  } else {
    patchedOpenTag = patchedOpenTag.replace(/>$/, ' android:launchMode="singleTask">');
  }

  if (!/\bandroid:exported="[^"]*"/.test(patchedOpenTag)) {
    if (patchedOpenTag.includes("\n")) {
      patchedOpenTag = patchedOpenTag.replace(/>$/, '\n            android:exported="true">');
    } else {
      patchedOpenTag = patchedOpenTag.replace(/>$/, ' android:exported="true">');
    }
  }

  if (patchedOpenTag !== originalOpenTag) {
    updated =
      updated.slice(0, openMatch.index) +
      patchedOpenTag +
      updated.slice(openMatch.index + originalOpenTag.length);
  }

  // 3. Locate the closing </activity> for .MainActivity and add missing intent-filters
  const refreshedOpen = updated.match(activityOpenRegex);
  if (!refreshedOpen || refreshedOpen.index === undefined) {
    throw new Error("Failed to re-locate .MainActivity tag after patching attributes.");
  }
  const bodyStart = refreshedOpen.index + refreshedOpen[0].length;
  const closeIdx = updated.indexOf("</activity>", bodyStart);
  if (closeIdx === -1) {
    throw new Error("AndroidManifest.xml has an unclosed .MainActivity <activity> element.");
  }

  const activityBody = updated.slice(bodyStart, closeIdx);
  const filtersToInsert = [];

  if (!/android:name="android\.intent\.action\.SEND"/.test(activityBody)) {
    filtersToInsert.push(SEND_INTENT_FILTER);
  }
  if (
    !/android:scheme="snapstream"/.test(activityBody) ||
    !/android:host="pair"/.test(activityBody)
  ) {
    filtersToInsert.push(PAIR_INTENT_FILTER);
  }

  if (filtersToInsert.length > 0) {
    // Preserve indentation before </activity>
    const lineStart = updated.lastIndexOf("\n", closeIdx);
    const closingIndent =
      lineStart === -1 ? "" : updated.slice(lineStart + 1, closeIdx);
    const insertionPoint = lineStart === -1 ? closeIdx : lineStart + 1;
    const prefix =
      insertionPoint > 0 && updated[insertionPoint - 1] !== "\n" ? "\n" : "";
    updated =
      updated.slice(0, insertionPoint) +
      prefix +
      filtersToInsert.join("\n") +
      "\n" +
      closingIndent +
      updated.slice(closeIdx);
  }

  return updated;
}

/**
 * Generates the patched `MainActivity.kt` preserving the original package name
 * (and `enableEdgeToEdge()` if present in the generated template).
 * @param {string} originalSource
 * @returns {string}
 */
export function buildMainActivityContent(originalSource) {
  const pkgMatch = originalSource.match(/^\s*package\s+([A-Za-z0-9_.]+)\s*$/m);
  if (!pkgMatch) {
    throw new Error("MainActivity.kt is missing a valid package declaration.");
  }
  const packageName = pkgMatch[1];
  const preserveEdgeToEdge = /\benableEdgeToEdge\s*\(\s*\)/.test(originalSource);

  const edgeToEdgeImport = preserveEdgeToEdge
    ? "import androidx.activity.enableEdgeToEdge\n"
    : "";
  const edgeToEdgeCall = preserveEdgeToEdge ? "    enableEdgeToEdge()\n" : "";

  return `package ${packageName}

import android.content.Intent
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebView
${edgeToEdgeImport}import org.json.JSONObject

class MainActivity : TauriActivity() {
  private val bridgeLock = Any()
  private var attachedWebView: WebView? = null
  private var pendingShareJson: String? = null
  private var pendingPairingUri: String? = null

  override fun onCreate(savedInstanceState: Bundle?) {
${edgeToEdgeCall}    super.onCreate(savedInstanceState)
    handleIncomingIntent(intent, dispatchToWebView = false)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    handleIncomingIntent(intent, dispatchToWebView = true)
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    attachedWebView = webView
    webView.addJavascriptInterface(SnapStreamAndroidBridge(), "__SNAPSTREAM_ANDROID__")
  }

  override fun onDestroy() {
    attachedWebView = null
    super.onDestroy()
  }

  inner class SnapStreamAndroidBridge {
    @JavascriptInterface
    fun consumePendingShare(): String {
      synchronized(bridgeLock) {
        val value = pendingShareJson ?: ""
        pendingShareJson = null
        return value
      }
    }

    @JavascriptInterface
    fun consumePendingPairingUri(): String {
      synchronized(bridgeLock) {
        val value = pendingPairingUri ?: ""
        pendingPairingUri = null
        return value
      }
    }
  }

  private fun handleIncomingIntent(intent: Intent?, dispatchToWebView: Boolean) {
    if (intent == null) return

    when (intent.action) {
      Intent.ACTION_SEND -> {
        val extraText = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
        val extraSubject = intent.getStringExtra(Intent.EXTRA_SUBJECT)?.trim().orEmpty()
        val extractedUrl = extractFirstUrl(extraText) ?: extractFirstUrl(extraSubject) ?: return

        val displayText = when {
          extraSubject.isNotEmpty() && extraText == extractedUrl -> extraSubject
          extraSubject.isNotEmpty() && extraText.isNotEmpty() && !extraText.contains(extraSubject) ->
            "$extraSubject — $extraText"
          extraText.isNotEmpty() -> extraText
          else -> extraSubject
        }

        val payloadJson = JSONObject().apply {
          put("url", extractedUrl)
          put("text", displayText)
        }.toString()

        if (dispatchToWebView && attachedWebView != null) {
          dispatchShareToWebView(payloadJson)
        } else {
          synchronized(bridgeLock) {
            pendingShareJson = payloadJson
          }
        }
      }

      Intent.ACTION_VIEW -> {
        val uri = intent.dataString?.trim().orEmpty()
        if (uri.startsWith("snapstream://pair", ignoreCase = true)) {
          if (dispatchToWebView && attachedWebView != null) {
            dispatchPairingToWebView(uri)
          } else {
            synchronized(bridgeLock) {
              pendingPairingUri = uri
            }
          }
        }
      }
    }
  }

  private fun dispatchShareToWebView(payloadJson: String) {
    val webView = attachedWebView ?: return
    val js = "window.dispatchEvent(new CustomEvent('snapstream-android-share', { detail: $payloadJson }));"
    webView.post {
      webView.evaluateJavascript(js, null)
    }
  }

  private fun dispatchPairingToWebView(uri: String) {
    val webView = attachedWebView ?: return
    val quotedUri = JSONObject.quote(uri)
    val js = "window.dispatchEvent(new CustomEvent('snapstream-android-pair', { detail: $quotedUri }));"
    webView.post {
      webView.evaluateJavascript(js, null)
    }
  }

  companion object {
    private val URL_REGEX = Regex("""https?://\\S+""")
    private val TRAILING_PUNCTUATION = setOf('.', ',', '"', '\\'', ';', '!', '?')

    private fun extractFirstUrl(raw: String): String? {
      if (raw.isBlank()) return null
      val match = URL_REGEX.find(raw) ?: return null
      var url = match.value
      while (url.isNotEmpty()) {
        val last = url.last()
        val shouldStrip = when (last) {
          ')' -> url.count { it == ')' } > url.count { it == '(' }
          ']' -> url.count { it == ']' } > url.count { it == '[' }
          else -> last in TRAILING_PUNCTUATION
        }
        if (!shouldStrip) break
        url = url.dropLast(1)
      }
      return if (url.startsWith("http://") || url.startsWith("https://")) url else null
    }
  }
}
`;
}

/**
 * Patches both `AndroidManifest.xml` and `MainActivity.kt` in `androidDir`.
 * @param {string} androidDir
 */
export function patchAndroidProject(androidDir) {
  const resolvedDir = resolve(androidDir);
  const manifestPath = join(resolvedDir, "app", "src", "main", "AndroidManifest.xml");
  if (!existsSync(manifestPath)) {
    throw new Error(`AndroidManifest.xml not found at ${manifestPath}`);
  }

  const javaRoot = join(resolvedDir, "app", "src", "main", "java");
  const mainActivityPath = findMainActivity(javaRoot);
  if (!mainActivityPath) {
    throw new Error(`MainActivity.kt not found under ${javaRoot}`);
  }

  const originalManifest = readFileSync(manifestPath, "utf8");
  const patchedManifest = patchAndroidManifestContent(originalManifest);
  if (patchedManifest !== originalManifest) {
    writeFileSync(manifestPath, patchedManifest, "utf8");
  }

  const originalActivity = readFileSync(mainActivityPath, "utf8");
  const patchedActivity = buildMainActivityContent(originalActivity);
  if (patchedActivity !== originalActivity) {
    writeFileSync(mainActivityPath, patchedActivity, "utf8");
  }

  return {
    manifestPath,
    mainActivityPath,
    manifestChanged: patchedManifest !== originalManifest,
    activityChanged: patchedActivity !== originalActivity,
  };
}

function main() {
  const targetDir = process.argv[2] ? resolve(process.argv[2]) : DEFAULT_ANDROID_DIR;
  const result = patchAndroidProject(targetDir);
  console.log(
    `Patched Android project at ${targetDir} ` +
      `(manifest: ${result.manifestChanged ? "updated" : "unchanged"}, ` +
      `MainActivity.kt: ${result.activityChanged ? "updated" : "unchanged"})`,
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try {
    main();
  } catch (err) {
    console.error(`Error: ${err instanceof Error ? err.message : String(err)}`);
    process.exit(1);
  }
}
