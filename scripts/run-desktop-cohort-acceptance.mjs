#!/usr/bin/env node

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const root = path.resolve(import.meta.dirname, "..");
const mode = process.argv[2];
const outputPath = process.env.DEBRIX_ACCEPTANCE_OUTPUT;
const checks = [];

function requireValue(value, code) {
  if (!value) throw new Error(code);
  return value;
}

function pass(id) {
  checks.push({ id, outcome: "PASS" });
}

function assertContract(condition, code) {
  if (!condition) throw new Error(code);
  pass(code);
}

function read(relativePath) {
  return fs.readFileSync(path.join(root, relativePath), "utf8");
}

function nonempty(filePath, code) {
  const stat = fs.statSync(filePath);
  assertContract(stat.isFile() && stat.size > 0, code);
}

function writeResult(overall, failureCode = null) {
  const result = {
    schemaVersion: 1,
    phase: mode === "artifact" ? "ARTIFACT" : "SOURCE",
    commitSha: process.env.DEBRIX_COMMIT_SHA,
    overall,
    checks,
    ...(failureCode ? { failureCode } : {}),
  };
  fs.mkdirSync(path.dirname(outputPath), { recursive: true });
  fs.writeFileSync(outputPath, `${JSON.stringify(result, null, 2)}\n`, {
    mode: 0o600,
  });
}

function sourceAcceptance() {
  assertContract(
    /^[0-9a-f]{40}$/.test(process.env.DEBRIX_COMMIT_SHA ?? ""),
    "EXACT_COMMIT_RECORDED",
  );
  execFileSync(process.execPath, [
    path.join(root, "scripts/validate-desktop-cohort-workflow.mjs"),
  ]);
  pass("PROTECTED_COHORT_WORKFLOW_VALID");
  execFileSync(process.execPath, [
    path.join(root, "scripts/test-desktop-release-manifest.mjs"),
  ]);
  pass("PRIVATE_RELEASE_PACKAGE_VALID");

  const settings = read("apps/desktop/src-tauri/src/settings.rs");
  const service = read("apps/desktop/src-tauri/src/services/settings.rs");
  const onboarding = read("apps/desktop/src/components/DesktopOnboarding.tsx");
  const support = read("apps/desktop/src/components/SupportCenter.tsx");
  assertContract(
    settings.includes("CURRENT_ONBOARDING_VERSION")
      && service.includes("ONBOARDING_TRANSITION_INVALID")
      && service.includes("ONBOARDING_NOT_READY")
      && settings.includes("product_analytics_enabled")
      && settings.includes("crash_reporting_enabled"),
    "VERSIONED_RESUMABLE_ONBOARDING_PRESENT",
  );
  for (const step of [
    "PRIVACY",
    "PYTHON_SDK",
    "MCP",
    "DIAGNOSTICS",
    "READY",
  ]) {
    assertContract(onboarding.includes(`"${step}"`), `ONBOARDING_${step}_PRESENT`);
  }
  assertContract(
    support.includes("updaterKeyFingerprint")
      && support.includes("Export audited diagnostics")
      && support.includes("Verify recovery backup"),
    "SANITIZED_SUPPORT_CENTER_PRESENT",
  );
  for (const document of [
    "docs/private-cohort-guide.md",
    "docs/private-cohort-operations.md",
    "docs/private-cohort-acceptance.md",
    "docs/private-cohort-known-limitations.md",
  ]) {
    assertContract(read(document).length > 400, "PRIVATE_RELEASE_GUIDE_PRESENT");
  }
}

function artifactAcceptance() {
  const appPath = requireValue(process.env.DEBRIX_APP_PATH, "APP_PATH_REQUIRED");
  const dmgPath = requireValue(process.env.DEBRIX_DMG_PATH, "DMG_PATH_REQUIRED");
  const updaterPath = requireValue(
    process.env.DEBRIX_UPDATER_PATH,
    "UPDATER_PATH_REQUIRED",
  );
  const signaturePath = requireValue(
    process.env.DEBRIX_SIGNATURE_PATH,
    "SIGNATURE_PATH_REQUIRED",
  );
  const signingMode = requireValue(
    process.env.DEBRIX_SIGNING_MODE,
    "SIGNING_MODE_REQUIRED",
  );

  assertContract(fs.statSync(appPath).isDirectory(), "APP_BUNDLE_PRESENT");
  nonempty(dmgPath, "DMG_PRESENT");
  nonempty(updaterPath, "UPDATER_ARCHIVE_PRESENT");
  nonempty(signaturePath, "UPDATER_SIGNATURE_PRESENT");
  assertContract(
    ["ADHOC", "DEVELOPER_ID"].includes(signingMode),
    "SIGNING_MODE_RECOGNIZED",
  );

  execFileSync("codesign", ["--verify", "--deep", "--strict", appPath], {
    stdio: "pipe",
  });
  pass("APP_SIGNATURE_STRICTLY_VERIFIED");
  const bundleIdentifier = execFileSync(
    "plutil",
    [
      "-extract",
      "CFBundleIdentifier",
      "raw",
      "-o",
      "-",
      path.join(appPath, "Contents/Info.plist"),
    ],
    { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] },
  ).trim();
  assertContract(bundleIdentifier === "io.debrix.app", "BUNDLE_ID_VERIFIED");

  const signature = fs.readFileSync(signaturePath, "utf8").trim();
  assertContract(
    signature.length >= 32 && signature.length <= 8192,
    "UPDATER_SIGNATURE_BOUNDED",
  );
}

try {
  requireValue(outputPath, "ACCEPTANCE_OUTPUT_REQUIRED");
  if (mode === "source") sourceAcceptance();
  else if (mode === "artifact") artifactAcceptance();
  else throw new Error("ACCEPTANCE_PHASE_INVALID");
  writeResult("PASS");
  console.log(`Desktop cohort ${mode} acceptance passed`);
} catch (error) {
  if (outputPath) {
    const code =
      error instanceof Error && /^[A-Z0-9_]+$/.test(error.message)
        ? error.message
        : "ACCEPTANCE_CHECK_FAILED";
    writeResult("FAIL", code);
    console.error(`Desktop cohort ${mode ?? "unknown"} acceptance failed: ${code}`);
  }
  process.exit(1);
}
