#!/usr/bin/env node

import crypto from "node:crypto";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import process from "node:process";

const root = path.resolve(import.meta.dirname, "..");
const temporaryRoot = fs.mkdtempSync(
  path.join(os.tmpdir(), "debrix-release-manifest-"),
);

function fixture(name, contents) {
  const filePath = path.join(temporaryRoot, name);
  fs.writeFileSync(filePath, contents, { mode: 0o600 });
  return filePath;
}

function sha256(filePath) {
  return crypto.createHash("sha256").update(fs.readFileSync(filePath)).digest("hex");
}

try {
  const output = path.join(temporaryRoot, "output");
  const dmg = fixture("Debrix.dmg", "bounded-dmg-fixture");
  const updater = fixture("Debrix.app.tar.gz", "bounded-updater-fixture");
  const signature = fixture(
    "Debrix.app.tar.gz.sig",
    "untrusted comment: fixture signature\nRWT0000000000000000000000000000000000000000000000000000000000000000",
  );
  const sourceAcceptance = fixture(
    "debrix-source-acceptance.json",
    '{"schemaVersion":1,"phase":"SOURCE","overall":"PASS"}\n',
  );
  const artifactAcceptance = fixture(
    "debrix-artifact-acceptance.json",
    '{"schemaVersion":1,"phase":"ARTIFACT","overall":"PASS"}\n',
  );

  execFileSync(
    process.execPath,
    [path.join(root, "scripts/build-desktop-release-manifest.mjs")],
    {
      cwd: root,
      env: {
        ...process.env,
        DEBRIX_RELEASE_VERSION: "0.1.0",
        DEBRIX_RELEASE_TAG: "desktop-v0.1.0",
        DEBRIX_COMMIT_SHA: "a".repeat(40),
        DEBRIX_SIGNING_MODE: "ADHOC",
        DEBRIX_ARTIFACT_DIR: output,
        DEBRIX_DMG_PATH: dmg,
        DEBRIX_UPDATER_PATH: updater,
        DEBRIX_SIGNATURE_PATH: signature,
        DEBRIX_SOURCE_ACCEPTANCE_PATH: sourceAcceptance,
        DEBRIX_ARTIFACT_ACCEPTANCE_PATH: artifactAcceptance,
      },
      stdio: "pipe",
    },
  );

  const manifestPath = path.join(output, "manifest.json");
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  if (
    manifest.schemaVersion !== 1
    || manifest.bundleIdentifier !== "io.debrix.app"
    || manifest.signingMode !== "ADHOC"
  ) {
    throw new Error("MANIFEST_IDENTITY_INVALID");
  }
  const expectedKeys = [
    "dmg",
    "updater",
    "updaterSignature",
    "privateCohortGuide",
    "privateCohortOperations",
    "privateCohortAcceptance",
    "privateCohortKnownLimitations",
    "sourceAcceptance",
    "artifactAcceptance",
    "releaseRequest",
  ];
  for (const key of expectedKeys) {
    const entry = manifest.artifacts[key];
    const packagedPath = path.join(output, entry?.fileName ?? "");
    if (
      !entry
      || !fs.statSync(packagedPath).isFile()
      || entry.bytes !== fs.statSync(packagedPath).size
      || entry.sha256 !== sha256(packagedPath)
      || !entry.objectKey.startsWith("drafts/desktop/0.1.0/")
    ) {
      throw new Error(`MANIFEST_ENTRY_INVALID_${key}`);
    }
  }
  if ("manifest" in manifest.artifacts) {
    throw new Error("MANIFEST_MUST_NOT_SELF_HASH");
  }
  const releaseRequest = JSON.parse(
    fs.readFileSync(path.join(output, "release-request.json"), "utf8"),
  );
  if (
    releaseRequest.dmgObjectKey !== manifest.artifacts.dmg.objectKey
    || releaseRequest.dmgSha256 !== manifest.artifacts.dmg.sha256
    || releaseRequest.dmgSizeBytes !== manifest.artifacts.dmg.bytes
  ) {
    throw new Error("RELEASE_REQUEST_DMG_METADATA_INVALID");
  }
  const packagedFiles = fs
    .readdirSync(output)
    .filter((name) => name !== "manifest.json")
    .sort();
  const mappedFiles = Object.values(manifest.artifacts)
    .map((entry) => entry.fileName)
    .sort();
  if (JSON.stringify(packagedFiles) !== JSON.stringify(mappedFiles)) {
    throw new Error("MANIFEST_MUST_HASH_EVERY_PACKAGED_FILE");
  }

  console.log("Desktop private release manifest packaging is valid");
} finally {
  fs.rmSync(temporaryRoot, { recursive: true, force: true });
}
