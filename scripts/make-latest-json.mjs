#!/usr/bin/env node
/**
 * CI'ning release bosqichida: updater fayllarini imzolaydi va `latest.json` yasaydi.
 * Imzo kaliti faqat shu bosqichga beriladi — build bosqichlari (cargo build.rs,
 * npm install skriptlari) uni ko'rmaydi.
 *
 *   node scripts/make-latest-json.mjs --dir dist
 *
 * Kerakli env:
 *   TAURI_SIGNING_PRIVATE_KEY, TAURI_SIGNING_PRIVATE_KEY_PASSWORD
 *   GITHUB_REPOSITORY (masalan "aziz/video-shrink"), GITHUB_REF_NAME (masalan "v0.1.1")
 */
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import process from "node:process";

const dirFlag = process.argv.indexOf("--dir");
const dir = path.resolve(dirFlag >= 0 ? process.argv[dirFlag + 1] : "dist");

const { GITHUB_REPOSITORY: repo, GITHUB_REF_NAME: tag } = process.env;
if (!repo || !tag || !process.env.TAURI_SIGNING_PRIVATE_KEY) {
  console.error("GITHUB_REPOSITORY, GITHUB_REF_NAME va TAURI_SIGNING_PRIVATE_KEY kerak.");
  process.exit(1);
}

const { version } = JSON.parse(readFileSync(path.join("src-tauri", "tauri.conf.json"), "utf8"));
if (tag !== `v${version}`) {
  console.error(`Teg (${tag}) tauri.conf.json versiyasiga (v${version}) mos emas.`);
  process.exit(1);
}

const SIGNED = [".app.tar.gz", ".AppImage", "-setup.exe", ".msi", ".deb", ".rpm"];
const cli = path.join("node_modules", "@tauri-apps", "cli", "tauri.js");
const files = readdirSync(dir).filter((name) => SIGNED.some((suffix) => name.endsWith(suffix)));
for (const name of files) {
  execFileSync(process.execPath, [cli, "signer", "sign", path.join(dir, name)], { stdio: "inherit" });
}

// updater platformasi -> yuklab olinadigan fayl. Plagin avval o'rnatuvchi turli
// kalitni (`-deb`, `-rpm`, `-msi`) qidiradi, topilmasa umumiysiga o'tadi.
const UPDATES = {
  "darwin-aarch64": "_darwin-aarch64.app.tar.gz",
  "darwin-x86_64": "_darwin-x86_64.app.tar.gz",
  "linux-x86_64": ".AppImage",
  "linux-x86_64-deb": ".deb",
  "linux-x86_64-rpm": ".rpm",
  "windows-x86_64": "-setup.exe",
  "windows-x86_64-msi": ".msi",
};

const platforms = {};
for (const [platform, suffix] of Object.entries(UPDATES)) {
  const name = files.find((file) => file.endsWith(suffix));
  if (!name) {
    console.error(`${platform} uchun fayl topilmadi (*${suffix}). Mavjud: ${files.join(", ")}`);
    process.exit(1);
  }
  platforms[platform] = {
    signature: readFileSync(path.join(dir, `${name}.sig`), "utf8").trim(),
    url: `https://github.com/${repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(name)}`,
  };
}

const manifest = { version, notes: "", pub_date: new Date().toISOString(), platforms };
writeFileSync(path.join(dir, "latest.json"), JSON.stringify(manifest, null, 2));
console.log(`✓ latest.json: ${Object.keys(platforms).join(", ")}`);
