#!/usr/bin/env node

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const requiredEnvironment = [
  "DEBRIX_RELEASE_VERSION",
  "DEBRIX_RELEASE_TAG",
  "DEBRIX_COMMIT_SHA",
  "DEBRIX_SIGNING_MODE",
  "DEBRIX_ARTIFACT_DIR",
  "DEBRIX_DMG_PATH",
  "DEBRIX_UPDATER_PATH",
  "DEBRIX_SIGNATURE_PATH",
  "DEBRIX_SOURCE_ACCEPTANCE_PATH",
  "DEBRIX_ARTIFACT_ACCEPTANCE_PATH",
];

for (const name of requiredEnvironment) {
  if (!process.env[name]) {
    throw new Error(`Missing required environment variable: ${name}`);
  }
}
if (!["ADHOC", "DEVELOPER_ID"].includes(process.env.DEBRIX_SIGNING_MODE)) {
  throw new Error("DEBRIX_SIGNING_MODE must be ADHOC or DEVELOPER_ID");
}

const root = path.resolve(import.meta.dirname, "..");
const metadata = JSON.parse(
  fs.readFileSync(path.join(root, "config/desktop-release.json"), "utf8"),
);
const outputDirectory = path.resolve(process.env.DEBRIX_ARTIFACT_DIR);
fs.mkdirSync(outputDirectory, { recursive: true });

function sha256(filePath) {
  return crypto.createHash("sha256").update(fs.readFileSync(filePath)).digest("hex");
}

function copyArtifact(sourcePath) {
  const destination = path.join(outputDirectory, path.basename(sourcePath));
  fs.copyFileSync(sourcePath, destination, fs.constants.COPYFILE_EXCL);
  const stat = fs.statSync(destination);
  if (!stat.isFile() || stat.size === 0) {
    throw new Error(`Artifact is missing or empty: ${destination}`);
  }
  return {
    fileName: path.basename(destination),
    bytes: stat.size,
    sha256: sha256(destination),
  };
}

const dmg = copyArtifact(process.env.DEBRIX_DMG_PATH);
const updater = copyArtifact(process.env.DEBRIX_UPDATER_PATH);
const signatureFile = copyArtifact(process.env.DEBRIX_SIGNATURE_PATH);
const guide = copyArtifact(path.join(root, "docs/private-cohort-guide.md"));
const operations = copyArtifact(
  path.join(root, "docs/private-cohort-operations.md"),
);
const acceptanceChecklist = copyArtifact(
  path.join(root, "docs/private-cohort-acceptance.md"),
);
const knownLimitations = copyArtifact(
  path.join(root, "docs/private-cohort-known-limitations.md"),
);
const sourceAcceptance = copyArtifact(
  process.env.DEBRIX_SOURCE_ACCEPTANCE_PATH,
);
const artifactAcceptance = copyArtifact(
  process.env.DEBRIX_ARTIFACT_ACCEPTANCE_PATH,
);
const updaterSignature = fs
  .readFileSync(process.env.DEBRIX_SIGNATURE_PATH, "utf8")
  .trim();
if (updaterSignature.length < 32 || updaterSignature.length > 8192) {
  throw new Error("Updater signature has an invalid length");
}

const prefix = `drafts/desktop/${process.env.DEBRIX_RELEASE_VERSION}/${process.env.DEBRIX_COMMIT_SHA}`;
const manifest = {
  schemaVersion: 1,
  version: process.env.DEBRIX_RELEASE_VERSION,
  tag: process.env.DEBRIX_RELEASE_TAG,
  commitSha: process.env.DEBRIX_COMMIT_SHA,
  bundleIdentifier: metadata.bundleIdentifier,
  releaseChannel: metadata.releaseChannel,
  platform: metadata.platform,
  architecture: metadata.architecture,
  signingMode: process.env.DEBRIX_SIGNING_MODE,
  updaterPublicKey: metadata.updaterPublicKey,
  artifacts: {
    dmg: { ...dmg, objectKey: `${prefix}/${dmg.fileName}` },
    updater: { ...updater, objectKey: `${prefix}/${updater.fileName}` },
    updaterSignature: {
      ...signatureFile,
      objectKey: `${prefix}/${signatureFile.fileName}`,
    },
    privateCohortGuide: {
      ...guide,
      objectKey: `${prefix}/${guide.fileName}`,
    },
    privateCohortOperations: {
      ...operations,
      objectKey: `${prefix}/${operations.fileName}`,
    },
    privateCohortAcceptance: {
      ...acceptanceChecklist,
      objectKey: `${prefix}/${acceptanceChecklist.fileName}`,
    },
    privateCohortKnownLimitations: {
      ...knownLimitations,
      objectKey: `${prefix}/${knownLimitations.fileName}`,
    },
    sourceAcceptance: {
      ...sourceAcceptance,
      objectKey: `${prefix}/${sourceAcceptance.fileName}`,
    },
    artifactAcceptance: {
      ...artifactAcceptance,
      objectKey: `${prefix}/${artifactAcceptance.fileName}`,
    },
  },
};

const releaseRequest = {
  version: process.env.DEBRIX_RELEASE_VERSION,
  channel: metadata.releaseChannel,
  platform: metadata.platform,
  architecture: metadata.architecture,
  signingMode: process.env.DEBRIX_SIGNING_MODE,
  artifactObjectKey: manifest.artifacts.updater.objectKey,
  sha256: manifest.artifacts.updater.sha256,
  dmgObjectKey: manifest.artifacts.dmg.objectKey,
  dmgSha256: manifest.artifacts.dmg.sha256,
  dmgSizeBytes: manifest.artifacts.dmg.bytes,
  updaterSignature,
  notes: `Built from ${process.env.DEBRIX_RELEASE_TAG} at ${process.env.DEBRIX_COMMIT_SHA}.`,
};
const releaseRequestPath = path.join(outputDirectory, "release-request.json");
fs.writeFileSync(
  releaseRequestPath,
  `${JSON.stringify(releaseRequest, null, 2)}\n`,
  { mode: 0o600 },
);
manifest.artifacts.releaseRequest = {
  fileName: "release-request.json",
  bytes: fs.statSync(releaseRequestPath).size,
  sha256: sha256(releaseRequestPath),
  objectKey: `${prefix}/release-request.json`,
};

const manifestPath = path.join(outputDirectory, "manifest.json");
fs.writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`, {
  mode: 0o600,
});
console.log(`Desktop release manifest created for ${process.env.DEBRIX_RELEASE_TAG}`);
