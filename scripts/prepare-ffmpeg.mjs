#!/usr/bin/env node
/**
 * ffmpeg va ffprobe binarlarini `src-tauri/binaries/` papkasiga ko'chiradi.
 * Har bir platformada (macOS/Windows/Linux) npm o'zining mos binarlarini beradi.
 *
 * Ishlatish: node scripts/prepare-ffmpeg.mjs
 * (npm run dev / npm run build oldidan avtomatik chaqiriladi)
 */
import { createRequire } from "node:module";
import { chmodSync, copyFileSync, mkdirSync, statSync } from "node:fs";
import path from "node:path";
import process from "node:process";

const require = createRequire(import.meta.url);

const ffmpegPath = require("ffmpeg-static");
const ffprobePath = require("@ffprobe-installer/ffprobe").path;

if (!ffmpegPath || !ffprobePath) {
  console.error("ffmpeg-static yoki @ffprobe-installer/ffprobe topilmadi. `npm install` ni qayta ishga tushiring.");
  process.exit(1);
}

const ext = process.platform === "win32" ? ".exe" : "";
const outDir = path.join(process.cwd(), "src-tauri", "binaries");
mkdirSync(outDir, { recursive: true });

const targets = [
  [ffmpegPath, path.join(outDir, `ffmpeg${ext}`)],
  [ffprobePath, path.join(outDir, `ffprobe${ext}`)],
];

for (const [from, to] of targets) {
  copyFileSync(from, to);
  if (process.platform !== "win32") chmodSync(to, 0o755);
  const mb = (statSync(to).size / (1024 * 1024)).toFixed(0);
  console.log(`  ✓ ${path.basename(to)} — ${mb} MB`);
}

console.log(`Binarlar tayyor: ${outDir}`);
