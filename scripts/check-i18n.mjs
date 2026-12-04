#!/usr/bin/env node
/** UI'dagi har bir manba satrning ruscha tarjimasi borligini tekshiradi. */
import { readFileSync } from "node:fs";
import assert from "node:assert";
import vm from "node:vm";

const read = (p) => readFileSync(p, "utf8");
const dictSource = /const RU = (\{[\s\S]*?\n\});/.exec(read("ui/i18n.js"))[1];
const RU = vm.runInNewContext(`(${dictSource})`);

// app.js: t("...") / t('...') chaqiruvlari
const used = [...read("ui/app.js").matchAll(/\bt\((["'])((?:\\.|(?!\1)[^\\])*)\1/g)].map((m) => m[2]);

// index.html: ko'rinadigan matn va atributlar
const html = read("ui/index.html").replace(/<svg[\s\S]*?<\/svg>|<!--[\s\S]*?-->|<head>[\s\S]*?<\/head>/g, "");
const texts = [...html.matchAll(/>([^<]+)</g), ...html.matchAll(/\s(?:title|placeholder|aria-label)="([^"]*)"/g)]
  .map((m) => m[1].trim().replace(/\s+/g, " "));
// tarjima qilinmaydigan nomlar
const SAME = /^(VideoShrink|Telegram|Reels|YouTube|FPS|CRF|MB|H\.26[45]|VP9|MP3|M4A|O'zbekcha|Русский|npm run dev|mp4, mov, mkv, webm, avi…)$/;
const visible = texts.filter((s) => /\p{L}{2}/u.test(s) && !SAME.test(s) && !/^[\d.:]+(p|k|×| MB)?$/.test(s));

const missing = [...new Set([...used, ...visible])].filter((s) => !(s in RU));
assert.deepStrictEqual(missing, [], "Ruscha tarjimasi yo'q satrlar");
console.log(`✓ i18n: ${used.length} ta t() va ${visible.length} ta HTML satr tarjima qilingan`);
