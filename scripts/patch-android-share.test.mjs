#!/usr/bin/env node
/**
 * Self-contained tests for `scripts/patch-android-share.mjs`.
 * Verifies initial patching, idempotency across repeated runs, and edge cases
 * (missing launchMode, edge-to-edge template preservation).
 */

import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const PATCH_SCRIPT = resolve(__dirname, "patch-android-share.mjs");

const MOCK_TAURI_MANIFEST = `<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android">
    <uses-permission android:name="android.permission.INTERNET" />

    <!-- AndroidTV support -->
    <uses-feature android:name="android.software.leanback" android:required="false" />

    <application
        android:icon="@mipmap/ic_launcher"
        android:label="@string/app_name"
        android:theme="@style/Theme.snapstream"
        android:usesCleartextTraffic="\${usesCleartextTraffic}">
        <activity
            android:configChanges="orientation|keyboardHidden|keyboard|screenSize|locale|smallestScreenSize|screenLayout|uiMode"
            android:launchMode="standard"
            android:label="@string/main_activity_title"
            android:name=".MainActivity"
            android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>

        <provider
          android:name="androidx.core.content.FileProvider"
          android:authorities="\${applicationId}.fileprovider"
          android:exported="false"
          android:grantUriPermissions="true">
          <meta-data
            android:name="android.support.FILE_PROVIDER_PATHS"
            android:resource="@xml/file_paths" />
        </provider>
    </application>
</manifest>
`;

const MOCK_MAIN_ACTIVITY = `package com.emabilibili.snapstream

class MainActivity : TauriActivity()
`;

const MOCK_MANIFEST_NO_LAUNCH_MODE = `<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android">
    <uses-permission android:name="android.permission.INTERNET" />
    <application android:label="@string/app_name">
        <activity
            android:name=".MainActivity"
            android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
`;

const MOCK_MAIN_ACTIVITY_EDGE_TO_EDGE = `package com.emabilibili.snapstream

import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }
}
`;

function createMockAndroidProject(manifestXml, mainActivityKt) {
  const root = mkdtempSync(join(tmpdir(), "snapstream-android-patch-test-"));
  const manifestDir = join(root, "app", "src", "main");
  const javaDir = join(manifestDir, "java", "com", "emabilibili", "snapstream");
  mkdirSync(javaDir, { recursive: true });
  const manifestPath = join(manifestDir, "AndroidManifest.xml");
  const mainActivityPath = join(javaDir, "MainActivity.kt");
  writeFileSync(manifestPath, manifestXml, "utf8");
  writeFileSync(mainActivityPath, mainActivityKt, "utf8");
  return { root, manifestPath, mainActivityPath };
}

function runPatchCli(targetDir) {
  return execFileSync(process.execPath, [PATCH_SCRIPT, targetDir], {
    encoding: "utf8",
  });
}

function testStandardPatchAndIdempotency() {
  const { root, manifestPath, mainActivityPath } = createMockAndroidProject(
    MOCK_TAURI_MANIFEST,
    MOCK_MAIN_ACTIVITY,
  );

  try {
    // First run
    const out1 = runPatchCli(root);
    assert.match(out1, /manifest: updated/);
    assert.match(out1, /MainActivity\.kt: updated/);

    const manifestAfter1 = readFileSync(manifestPath, "utf8");
    const activityAfter1 = readFileSync(mainActivityPath, "utf8");

    // XML assertions
    assert.ok(
      manifestAfter1.includes('android:launchMode="singleTask"'),
      "Manifest must enforce android:launchMode=\"singleTask\"",
    );
    assert.ok(
      !manifestAfter1.includes('android:launchMode="standard"'),
      "Old launchMode must be replaced",
    );
    assert.ok(
      manifestAfter1.includes('android:name="android.intent.action.SEND"'),
      "Manifest must include ACTION_SEND intent-filter",
    );
    assert.ok(
      manifestAfter1.includes('android:mimeType="text/plain"'),
      "Manifest must include text/plain mimeType for ACTION_SEND",
    );
    assert.ok(
      manifestAfter1.includes('android:name="android.intent.action.VIEW"'),
      "Manifest must include ACTION_VIEW intent-filter for pairing deep link",
    );
    assert.ok(
      manifestAfter1.includes('android:category.BROWSABLE') ||
        manifestAfter1.includes('android.intent.category.BROWSABLE'),
      "Manifest must include BROWSABLE category",
    );
    assert.ok(
      manifestAfter1.includes('android:scheme="snapstream"') &&
        manifestAfter1.includes('android:host="pair"'),
      "Manifest must include snapstream://pair deep link data tag",
    );
    assert.ok(
      manifestAfter1.includes('android:name="android.permission.CAMERA"'),
      "Manifest must include CAMERA permission",
    );
    assert.ok(
      manifestAfter1.includes('android:name="android.hardware.camera" android:required="false"'),
      "Manifest must include optional camera hardware feature",
    );
    assert.ok(
      manifestAfter1.includes('android:name="android.intent.action.MAIN"'),
      "Manifest must preserve original MAIN launcher filter",
    );
    assert.ok(
      manifestAfter1.includes("androidx.core.content.FileProvider"),
      "Manifest must preserve original FileProvider",
    );

    // Kotlin assertions
    assert.ok(
      activityAfter1.startsWith("package com.emabilibili.snapstream\n"),
      "MainActivity.kt must preserve package declaration",
    );
    for (const token of [
      "import android.content.Intent",
      "import android.os.Bundle",
      "import android.webkit.JavascriptInterface",
      "import android.webkit.WebView",
      "import org.json.JSONObject",
      "override fun onCreate(savedInstanceState: Bundle?)",
      "override fun onNewIntent(intent: Intent)",
      "override fun onWebViewCreate(webView: WebView)",
      "@JavascriptInterface",
      '"__SNAPSTREAM_ANDROID__"',
      "fun consumePendingShare(): String",
      "fun consumePendingPairingUri(): String",
      "Intent.ACTION_SEND",
      "Intent.ACTION_VIEW",
      "snapstream-android-share",
      "snapstream-android-pair",
      "JSONObject.quote",
    ]) {
      assert.ok(
        activityAfter1.includes(token),
        `MainActivity.kt must contain ${token}`,
      );
    }

    // Second run (idempotency check)
    const out2 = runPatchCli(root);
    assert.match(out2, /manifest: unchanged/);
    assert.match(out2, /MainActivity\.kt: unchanged/);

    const manifestAfter2 = readFileSync(manifestPath, "utf8");
    const activityAfter2 = readFileSync(mainActivityPath, "utf8");

    assert.equal(
      manifestAfter2,
      manifestAfter1,
      "AndroidManifest.xml must be byte-for-byte identical on second run",
    );
    assert.equal(
      activityAfter2,
      activityAfter1,
      "MainActivity.kt must be byte-for-byte identical on second run",
    );

    // Verify no duplicated tags
    assert.equal(
      (manifestAfter2.match(/android\.intent\.action\.SEND/g) ?? []).length,
      1,
      "ACTION_SEND filter must appear exactly once",
    );
    assert.equal(
      (manifestAfter2.match(/android:scheme="snapstream"/g) ?? []).length,
      1,
      "snapstream deep link filter must appear exactly once",
    );
    assert.equal(
      (manifestAfter2.match(/android\.permission\.CAMERA/g) ?? []).length,
      1,
      "CAMERA permission must appear exactly once",
    );
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

function testMissingLaunchModeAndEdgeToEdge() {
  const { root, manifestPath, mainActivityPath } = createMockAndroidProject(
    MOCK_MANIFEST_NO_LAUNCH_MODE,
    MOCK_MAIN_ACTIVITY_EDGE_TO_EDGE,
  );

  try {
    runPatchCli(root);
    const manifest1 = readFileSync(manifestPath, "utf8");
    const activity1 = readFileSync(mainActivityPath, "utf8");

    assert.ok(
      manifest1.includes('android:launchMode="singleTask"'),
      "Manifest without launchMode must gain android:launchMode=\"singleTask\"",
    );
    assert.ok(
      activity1.includes("import androidx.activity.enableEdgeToEdge") &&
        activity1.includes("enableEdgeToEdge()"),
      "MainActivity.kt must preserve enableEdgeToEdge() when present in template",
    );

    // Re-run for idempotency
    runPatchCli(root);
    assert.equal(readFileSync(manifestPath, "utf8"), manifest1);
    assert.equal(readFileSync(mainActivityPath, "utf8"), activity1);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
}

testStandardPatchAndIdempotency();
testMissingLaunchModeAndEdgeToEdge();
console.log("All patch-android-share tests passed.");
