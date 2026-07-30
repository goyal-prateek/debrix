#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const root = path.resolve(import.meta.dirname, "..");
const tag = process.argv[2];

function fail(message) {
  console.error(`Desktop release contract failed: ${message}`);
  process.exit(1);
}

function readJson(relativePath) {
  return JSON.parse(fs.readFileSync(path.join(root, relativePath), "utf8"));
}

if (!tag) {
  fail("a desktop-vX.Y.Z[-rc.N] tag is required");
}
const match = /^desktop-v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(-rc\.(0|[1-9]\d*))?$/.exec(
  tag,
);
if (!match) {
  fail(`invalid immutable tag: ${tag}`);
}
const tagVersion = tag.slice("desktop-v".length);
const tauri = readJson("apps/desktop/src-tauri/tauri.conf.json");
const desktopPackage = readJson("apps/desktop/package.json");
const metadata = readJson("config/desktop-release.json");
const cargoToml = fs.readFileSync(
  path.join(root, "apps/desktop/src-tauri/Cargo.toml"),
  "utf8",
);
const cargoPackage = /^\[package\][\s\S]*?^version\s*=\s*"([^"]+)"/m.exec(
  cargoToml,
);
if (!cargoPackage) {
  fail("Cargo package version is missing");
}
const versions = new Map([
  ["tag", tagVersion],
  ["Tauri", tauri.version],
  ["Cargo", cargoPackage[1]],
  ["desktop package", desktopPackage.version],
]);
for (const [source, version] of versions) {
  if (version !== tauri.version) {
    fail(`${source} version ${version} disagrees with canonical Tauri ${tauri.version}`);
  }
}
if (tauri.identifier !== "io.debrix.app") {
  fail(`Tauri identifier must be io.debrix.app, received ${tauri.identifier}`);
}
if (metadata.bundleIdentifier !== tauri.identifier) {
  fail("release metadata bundle identifier disagrees with Tauri");
}
if (metadata.platform !== "MACOS" || metadata.architecture !== "ARM64") {
  fail("release metadata must target MACOS/ARM64");
}
if (metadata.releaseChannel !== "gate") {
  fail("release metadata must use the gate channel");
}
if (tauri.bundle?.createUpdaterArtifacts !== true) {
  fail("Tauri updater artifacts must be enabled");
}
const embeddedPublicKey = tauri.plugins?.updater?.pubkey;
if (
  typeof embeddedPublicKey !== "string" ||
  embeddedPublicKey.length < 80 ||
  embeddedPublicKey !== metadata.updaterPublicKey
) {
  fail("embedded updater public key disagrees with release metadata");
}
let decodedPublicKey;
try {
  decodedPublicKey = Buffer.from(embeddedPublicKey, "base64").toString("utf8");
} catch {
  fail("embedded updater public key is not valid base64");
}
if (
  !decodedPublicKey.startsWith("untrusted comment: minisign public key:") ||
  !decodedPublicKey.includes("\nRW")
) {
  fail("embedded updater public key is not a Tauri minisign public key");
}
const controlPlaneSource = fs.readFileSync(
  path.join(root, "apps/desktop/src-tauri/src/control_plane.rs"),
  "utf8",
);
if (!controlPlaneSource.includes(`${metadata.apiBase}/bootstrap`)) {
  fail("Rust production bootstrap URL disagrees with release metadata");
}
if (
  tauri.bundle?.macOS?.signingIdentity !== "-" ||
  tauri.bundle?.macOS?.hardenedRuntime !== true
) {
  fail("the checked-in macOS baseline must be ad-hoc signed with hardened runtime");
}
const releaseWorkflow = fs.readFileSync(
  path.join(root, ".github/workflows/desktop-release.yml"),
  "utf8",
);
for (const variable of [
  "APPLE_CERTIFICATE",
  "APPLE_CERTIFICATE_PASSWORD",
  "APPLE_TEAM_ID",
  "APPLE_API_KEY",
  "APPLE_API_ISSUER",
  "APPLE_API_PRIVATE_KEY",
]) {
  if (!releaseWorkflow.includes(`unset ${variable}`)) {
    fail(`ad-hoc release builds must unset ${variable}`);
  }
}
if (!releaseWorkflow.includes('export APPLE_SIGNING_IDENTITY="-"')) {
  fail("ad-hoc release builds must explicitly select signing identity -");
}

console.log(`Desktop release contract valid for ${tag}`);
