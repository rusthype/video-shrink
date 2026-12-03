#!/usr/bin/env node
/**
 * Tauri updater uchun `latest.json` fragmentini yasaydi.
 *
 * Har bir CI runner o'z platformasi uchun bitta fragment yozadi:
 *   node scripts/make-latest-json.mjs --platform darwin-aarch64 --out latest-darwin.json
 *
 * Kerakli env:
 *   GITHUB_REPOSITORY  — masalan "aziz/video-shrink"
 *   GITHUB_REF_NAME    — masalan "v0.1.1"
 */
import { readFileSync, readdirSync, renameSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import process from "node:process";

const args = process.argv.slice(2);
const getArg = (name, fallback = null) => {
  const i = args.indexOf(name);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
};

const platform = getArg("--platform");
const outFile = getArg("--out", `latest-${platform || "unknown"}.json`);
const bundleRoot = getArg("--root", path.join(process.cwd(), "target", "release", "bundle"));

const repo = process.env.GITHUB_REPOSITORY || "OWNER/REPO";
const tag = process.env.GITHUB_REF_NAME || "v0.0.0";
const notes = process.env.RELEASE_NOTES || "";

const config = JSON.parse(readFileSync(path.join(process.cwd(), "src-tauri", "tauri.conf.json"), "utf8"));
const version = config.version;

const SIGNATURE_EXT = ".sig";
// Tauri 2 formatlari: macOS .app.tar.gz, Linux .AppImage, Windows -setup.exe / .msi
const PREFERRED = [".app.tar.gz", ".AppImage", "-setup.exe", ".msi"];

function walk(dir) {
  const found = [];
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    if (statSync(full).isDirectory()) found.push(...walk(full));
    else found.push(full);
  }
  return found;
}

if (!platform) {
  console.error("--platform kerak (masalan darwin-aarch64)");
  process.exit(1);
}

const files = walk(bundleRoot);
const sigs = files.filter((f) => f.endsWith(SIGNATURE_EXT));
if (!sigs.length) {
  console.error("Updater imzosi (.sig) topilmadi. TAURI_SIGNING_PRIVATE_KEY o'rnatilganini tekshiring.");
  process.exit(1);
}

const candidates = sigs.map((sigPath) => sigPath.slice(0, -SIGNATURE_EXT.length));
let archive = null;
for (const suffix of PREFERRED) {
  archive = candidates.find((c) => c.endsWith(suffix));
  if (archive) break;
}
if (!archive) {
  console.error("Updater arxivi topilmadi. Mavjud:", candidates.map((c) => path.basename(c)).join(", "));
  process.exit(1);
}

const signature = readFileSync(`${archive}${SIGNATURE_EXT}`, "utf8").trim();
let assetName = path.basename(archive);
// Ikkala Mac arxitekturasi ham "VideoShrink.app.tar.gz" beradi — release'da to'qnashmasin.
if (assetName.endsWith(".app.tar.gz")) {
  assetName = assetName.replace(/\.app\.tar\.gz$/, `_${platform}.app.tar.gz`);
  const renamed = path.join(path.dirname(archive), assetName);
  renameSync(archive, renamed);
  renameSync(`${archive}${SIGNATURE_EXT}`, `${renamed}${SIGNATURE_EXT}`);
  archive = renamed;
}
const url = `https://github.com/${repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(assetName)}`;

const payload = {
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    [platform]: { signature, url },
  },
};

writeFileSync(outFile, JSON.stringify(payload, null, 2));
console.log(`✓ ${outFile}`);
console.log(`  platform: ${platform}`);
console.log(`  asset:    ${assetName}`);
console.log(`  version:  ${version}`);
