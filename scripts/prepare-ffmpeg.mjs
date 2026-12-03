#!/usr/bin/env node
/**
 * ffmpeg va ffprobe binarlarini `src-tauri/binaries/` papkasiga tayyorlaydi.
 * Arxivlar qat'iy manzildan olinadi va SHA-256 bo'yicha tekshiriladi;
 * mos kelmasa build to'xtaydi. Yuklanganlar `.cache/ffmpeg/` da saqlanadi.
 *
 * Versiyani yangilash: URL va xeshni birga almashtiring. Faqat `--enable-nonfree`
 * BO'LMAGAN (tarqatsa bo'ladigan) build tanlang.
 *
 * Ishlatish: node scripts/prepare-ffmpeg.mjs
 * (npm run dev / npm run build oldidan avtomatik chaqiriladi)
 */
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import process from "node:process";

const RIEDL = "https://ffmpeg.martin-riedl.de/download";
const riedl = (dir, ffmpegSha, ffprobeSha) => [
  { url: `${RIEDL}/${dir}/ffmpeg.zip`, sha256: ffmpegSha, files: { ffmpeg: "ffmpeg" } },
  { url: `${RIEDL}/${dir}/ffprobe.zip`, sha256: ffprobeSha, files: { ffprobe: "ffprobe" } },
];

// FFmpeg 9.1, GPL v3, hammasi `--enable-nonfree`siz
const BUILDS = {
  "darwin-arm64": riedl("macos/arm64/1795207104_9.1",
    "1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1",
    "6ef2df5f575042923a28537ab37adf936f28bf3e7b85de23a1447ed447ec1dbd"),
  "darwin-x64": riedl("macos/amd64/1795212433_9.1",
    "35b3d82cccc2c1d644d49d15f5e57eb913a08ef68f798042c90eecec62c51f1e",
    "41ca7b7cba7992e33f1da3f1bf54db8ec103a4d387b1bfac3162062e8b1074ad"),
  // martin-riedl'ning Linux build'i `--enable-nonfree`, shuning uchun BtbN (oylik teg uzoq saqlanadi).
  "linux-x64": [{
    url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-11-30-12-45/ffmpeg-n9.1-7-gb19b76de55-linux64-gpl-9.1.tar.xz",
    sha256: "1baa4ab43583a6c9882e7c7e61ed3bf16f8f09254c9a4265d616c30fe1fdf173",
    files: {
      ffmpeg: "ffmpeg-n9.1-7-gb19b76de55-linux64-gpl-9.1/bin/ffmpeg",
      ffprobe: "ffmpeg-n9.1-7-gb19b76de55-linux64-gpl-9.1/bin/ffprobe",
    },
  }],
  "win32-x64": [{
    url: "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip",
    sha256: "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd",
    files: {
      "ffmpeg.exe": "ffmpeg-9.1-essentials_build/bin/ffmpeg.exe",
      "ffprobe.exe": "ffmpeg-9.1-essentials_build/bin/ffprobe.exe",
    },
  }],
};

const target = `${process.platform}-${process.arch}`;
const builds = BUILDS[target];
if (!builds) {
  console.error(`Bu platforma uchun ffmpeg build belgilanmagan: ${target}`);
  process.exit(1);
}

const cacheRoot = path.join(process.cwd(), ".cache", "ffmpeg");
const outDir = path.join(process.cwd(), "src-tauri", "binaries");
mkdirSync(cacheRoot, { recursive: true });
mkdirSync(outDir, { recursive: true });

const sha256 = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");

async function download(url, to) {
  for (let attempt = 1; ; attempt++) {
    try {
      const response = await fetch(url);
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      writeFileSync(`${to}.part`, Buffer.from(await response.arrayBuffer()));
      renameSync(`${to}.part`, to);
      return;
    } catch (error) {
      if (attempt === 3) throw new Error(`${url} yuklanmadi: ${error.message}`);
    }
  }
}

function extract(archive, into) {
  mkdirSync(into, { recursive: true });
  // Windows'ning o'z tar.exe'si zip ochadi; PATH'dagi Git "tar"i ochmaydi.
  if (process.platform === "win32") {
    execFileSync(path.join(process.env.SystemRoot, "System32", "tar.exe"), ["-xf", archive, "-C", into]);
  } else if (archive.endsWith(".zip")) {
    execFileSync("unzip", ["-oq", archive, "-d", into]);
  } else {
    execFileSync("tar", ["-xf", archive, "-C", into]);
  }
}

for (const build of builds) {
  const suffix = build.url.endsWith(".zip") ? ".zip" : ".tar.xz";
  const archive = path.join(cacheRoot, `${build.sha256}${suffix}`);
  if (!existsSync(archive) || sha256(archive) !== build.sha256) {
    console.log(`  ↓ ${build.url}`);
    await download(build.url, archive);
  }
  const got = sha256(archive);
  if (got !== build.sha256) {
    rmSync(archive);
    console.error(`SHA-256 mos kelmadi: ${build.url}\n  kutilgan ${build.sha256}\n  kelgan   ${got}`);
    process.exit(1);
  }
  const extracted = path.join(cacheRoot, build.sha256);
  extract(archive, extracted);
  for (const [name, inside] of Object.entries(build.files)) {
    const to = path.join(outDir, name);
    copyFileSync(path.join(extracted, inside), to);
    if (process.platform !== "win32") chmodSync(to, 0o755);
    console.log(`  ✓ ${name} — ${(statSync(to).size / (1024 * 1024)).toFixed(0)} MB`);
  }
}

console.log(`Binarlar tayyor: ${outDir}`);
