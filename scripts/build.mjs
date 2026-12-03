#!/usr/bin/env node
/**
 * `tauri build` ni ishga tushiradi.
 * Agar `.secrets/videoshrink.key` mavjud bo'lsa — imzolash kalitini avtomatik
 * o'rnatadi (updater artefaktlari uchun). CI'da kalit env orqali keladi.
 */
import { existsSync, readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import path from "node:path";
import process from "node:process";

const env = { ...process.env };
const keyPath = path.join(process.cwd(), ".secrets", "videoshrink.key");

if (existsSync(keyPath) && !env.TAURI_SIGNING_PRIVATE_KEY) {
  env.TAURI_SIGNING_PRIVATE_KEY = keyPath;
  const passwordPath = `${keyPath}.password`;
  env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ??= existsSync(passwordPath) ? readFileSync(passwordPath, "utf8").trim() : "";
  console.log("• Imzolash kaliti .secrets/videoshrink.key dan olindi");
}

const extra = process.argv.slice(2);
const isWindows = process.platform === "win32";
const result = spawnSync(isWindows ? "npx.cmd" : "npx", ["tauri", "build", ...extra], {
  stdio: "inherit",
  env,
  shell: isWindows,
});

process.exit(result.status ?? 1);
