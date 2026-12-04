"use strict";

/* ==========================================================================
   VideoShrink — UI logikasi
   ========================================================================== */

const TAURI = window.__TAURI__;
const invoke = TAURI && TAURI.core && TAURI.core.invoke;
const convertFileSrc = TAURI && TAURI.core && TAURI.core.convertFileSrc;

const $ = (id) => document.getElementById(id);

const VIDEO_EXTENSIONS = [
  "mp4", "mov", "m4v", "mkv", "webm", "avi", "flv", "wmv",
  "mpeg", "mpg", "ts", "m2ts", "3gp", "ogv", "mts",
];

const DEFAULTS = {
  mode: "crf",
  crf: 23,
  targetMb: 50,
  preset: "medium",
  resolution: "original",
  fps: "original",
  codec: "h264",
  audio: "128",
  crop: "original",
  rotate: "0",
  speed: "1",
  hw: "off",
  splitMb: "0",
};

/* MP4 qabul qiladigan video oqimlari (core'dagi `copy_ext` bilan bir xil). */
const MP4_VIDEO = ["h264", "hevc", "mpeg4", "av1", "mpeg2video"];

/* Yangi qo'shilgan videolarga ko'chadigan sozlamalar. crop/rotate/speed har bir
   videoning o'ziga xos tahriri, shuning uchun eslab qolinmaydi. */
const REMEMBERED = ["mode", "crf", "targetMb", "preset", "resolution", "fps", "codec", "audio", "hw"];
const LAST_KEY = "vs.last";
const PRESETS_KEY = "vs.presets";

const PRESETS = {
  original: { mode: "crf", crf: 20, resolution: "original", fps: "original", preset: "medium", codec: "h264", audio: "128" },
  telegram: { mode: "size", targetMb: 49, resolution: "720", fps: "30", preset: "fast", codec: "h264", audio: "64" },
  reels: { mode: "crf", crf: 21, resolution: "1080", fps: "30", preset: "medium", codec: "h264", audio: "128" },
  youtube: { mode: "crf", crf: 20, resolution: "1080", fps: "original", preset: "slow", codec: "h264", audio: "128" },
  tiny: { mode: "size", targetMb: 10, resolution: "480", fps: "24", preset: "fast", codec: "h264", audio: "64" },
};

const state = {
  items: [],
  selectedId: null,
  seq: 1,
  running: false,
  updating: false, // yangilanish o'rnatilayotganda yangi ish boshlanmaydi
  cancelRequested: false,
  currentJobId: null,
  currentDuration: 0,
  activePreset: null,
  hw: null, // { h264: nom|null, h265: nom|null }; null — hali tekshirilmoqda
};

const pendingJobs = new Map();
const video = $("preview");

/* ------------------------------------------------------------------ utils */

function escapeHtml(text) {
  return String(text)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function fmtTime(seconds) {
  const s = Math.max(0, Math.round(Number(seconds) || 0));
  const m = Math.floor(s / 60);
  const rest = s % 60;
  if (m >= 60) {
    const h = Math.floor(m / 60);
    return `${h}:${String(m % 60).padStart(2, "0")}:${String(rest).padStart(2, "0")}`;
  }
  return `${m}:${String(rest).padStart(2, "0")}`;
}

function fmtBytes(bytes) {
  if (bytes == null || !isFinite(bytes)) return "—";
  const units = ["B", "KB", "MB", "GB"];
  let value = Number(bytes);
  let i = 0;
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024;
    i += 1;
  }
  const digits = i === 0 ? 0 : value >= 100 ? 0 : 1;
  return `${value.toFixed(digits)} ${units[i]}`;
}

function clamp(value, min, max) {
  return Math.min(max, Math.max(min, value));
}

function getItem(id) {
  return state.items.find((item) => item.id === id) || null;
}

function selectedItem() {
  return getItem(state.selectedId);
}

function extFor(codec) {
  return { vp9: "webm", mp3: "mp3", m4a: "m4a" }[codec] || "mp4";
}

function isAudioOnly(codec) {
  return codec === "mp3" || codec === "m4a";
}

/* "Nusxa" rejimi: qayta siqmasdan qirqish. Faqat ovoz ajratishda bunday rejim yo'q. */
function isCopy(s) {
  return s.mode === "copy" && !isAudioOnly(s.codec);
}

function speedOf(s) {
  return isCopy(s) ? 1 : Number(s.speed || 1);
}

function outExt(item) {
  if (!isCopy(item.settings)) return extFor(item.settings.codec);
  return item.probe && MP4_VIDEO.includes(item.probe.vcodec) ? "mp4" : "mkv";
}

function suggestOutput(item, joined = false) {
  return invoke("suggest_output", {
    path: item.path,
    codec: joined ? "h264" : item.settings.codec,
    mode: joined ? "copy" : item.settings.mode,
    vcodec: item.probe ? item.probe.vcodec : "",
    joined,
  });
}

function durationOf(item) {
  return item && item.probe ? item.probe.duration : 0;
}

/* ----------------------------------------------------------------- storage */

function loadJson(key, fallback) {
  try {
    const value = JSON.parse(localStorage.getItem(key));
    return value && typeof value === "object" ? value : fallback;
  } catch (_) {
    return fallback;
  }
}

function saveJson(key, value) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch (error) {
    toast(t("Saqlab bo'lmadi: {error}", { error }), "error");
  }
}

/* Faqat ma'lum kalitlar va to'g'ri turdagi qiymatlar qabul qilinadi. */
function cleanSettings(raw, keys = Object.keys(DEFAULTS)) {
  const out = {};
  for (const key of keys) {
    if (raw && typeof raw[key] === typeof DEFAULTS[key]) out[key] = raw[key];
  }
  return out;
}

function initialSettings() {
  return { ...DEFAULTS, ...cleanSettings(loadJson(LAST_KEY, {}), REMEMBERED) };
}

function rememberSettings(settings) {
  // Bir marta ovoz ajratish yoki nusxalash keyingi videolarga ko'chib qolmasin.
  if (isAudioOnly(settings.codec) || isCopy(settings)) return;
  saveJson(LAST_KEY, cleanSettings(settings, REMEMBERED));
}

/* ------------------------------------------------------------------ toasts */

function toast(message, kind = "ok") {
  const host = $("toasts");
  const node = document.createElement("div");
  node.className = `toast ${kind}`;
  node.textContent = message;
  host.appendChild(node);
  setTimeout(() => {
    node.style.transition = "opacity .3s, transform .3s";
    node.style.opacity = "0";
    node.style.transform = "translateY(6px)";
    setTimeout(() => node.remove(), 320);
  }, 3800);
}

/* ------------------------------------------------------------------ files */

function isVideoPath(path) {
  const ext = String(path).split(".").pop().toLowerCase();
  return VIDEO_EXTENSIONS.includes(ext);
}

async function pickFiles() {
  if (!invoke) return;
  try {
    const selected = await invoke("plugin:dialog|open", {
      options: {
        multiple: true,
        title: t("Video tanlang"),
        filters: [{ name: "Video", extensions: VIDEO_EXTENSIONS }],
      },
    });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    await addPaths(paths);
  } catch (error) {
    toast(t("Fayl tanlashda xato: {error}", { error }), "error");
  }
}

async function addPaths(paths) {
  const fresh = paths
    .filter((p) => isVideoPath(p) && !state.items.some((i) => i.path === p))
    // kamera bo'laklari nomidagi vaqt bo'yicha tartiblansin (birlashtirish navbat tartibida)
    .sort((a, b) => String(a).localeCompare(String(b), undefined, { numeric: true }));
  if (!fresh.length) return;

  for (const path of fresh) {
    const item = {
      id: state.seq++,
      path,
      name: String(path).split(/[\\/]/).pop(),
      probe: null,
      start: 0,
      end: 0,
      settings: initialSettings(),
      output: "",
      customOutput: false,
      thumb: null,
      status: "loading",
      progress: 0,
      error: null,
      jobId: null,
      outSize: null,
    };
    state.items.push(item);
    if (state.selectedId == null) state.selectedId = item.id;
    renderAll();
    loadItem(item); // fon rejimida
  }
}

async function loadItem(item) {
  try {
    const probe = await invoke("probe_video", { path: item.path });
    item.probe = probe;
    item.start = 0;
    item.end = probe.duration;
    item.status = "ready";
    item.output = await suggestOutput(item);
    renderAll();
    if (state.selectedId === item.id) selectItem(item.id);
    queueThumb(item, Math.min(1, probe.duration * 0.25));
  } catch (error) {
    item.status = "error";
    item.error = String(error);
    renderAll();
    toast(`${item.name}: ${tError(error)}`, "error");
  }
}

/* Bir vaqtda ko'pi bilan 2 ta thumbnail — xotira va CPU tejaladi. */
const thumbQueue = [];
let thumbsRunning = 0;

function queueThumb(item, at) {
  thumbQueue.push({ item, at });
  pumpThumbs();
}

function pumpThumbs() {
  while (thumbsRunning < 2 && thumbQueue.length) {
    const next = thumbQueue.shift();
    thumbsRunning += 1;
    makeThumb(next.item, next.at).then((thumb) => {
      thumbsRunning -= 1;
      if (thumb) {
        next.item.thumb = thumb;
        renderQueue();
      }
      pumpThumbs();
    });
  }
}

async function makeThumb(item, seconds) {
  try {
    return convertFileSrc(await invoke("thumbnail", { path: item.path, at: seconds, format: item.probe.format, large: false }));
  } catch (_) {
    return null; // rasm shart emas — bo'sh katak qoladi
  }
}

/* ------------------------------------------------------------------ render */

function renderAll() {
  renderQueue();
  renderFooter();
  syncSettingsUI();
  renderTimeline();
  updatePlayhead();
}

function renderQueue() {
  const list = $("queueList");
  const items = state.items;

  $("queueCount").textContent = String(items.length);
  $("queueEmpty").style.display = items.length ? "none" : "flex";

  const joinBtn = $("joinBtn");
  joinBtn.hidden = items.filter((item) => item.probe).length < 2;
  joinBtn.disabled = state.running || state.updating;

  list.innerHTML = items
    .map((item, index) => {
      const isSelected = item.id === state.selectedId;
      const size = item.probe ? fmtBytes(item.probe.size) : "";
      const dur = item.probe ? fmtTime(item.probe.duration) : "";
      const statusText = {
        loading: t("o'qilmoqda…"),
        ready: size,
        running: `${Math.round(item.progress)}%`,
        done: item.parts > 1
          ? t("tayyor · {count} qism · {size}", { count: item.parts, size: fmtBytes(item.outSize) })
          : t("tayyor · {size}", { size: fmtBytes(item.outSize) }),
        error: t("xato"),
        cancelled: t("bekor qilindi"),
      }[item.status] || size;

      const mini =
        item.status === "running"
          ? `<div class="mini-progress"><i style="width:${item.progress.toFixed(1)}%"></i></div>`
          : "";

      return `
        <li class="queue-item ${isSelected ? "selected" : ""} ${item.status}" data-id="${item.id}">
          <div class="thumb">
            ${item.thumb ? `<img src="${item.thumb}" alt="" />` : ""}
            ${dur ? `<span class="badge">${dur}</span>` : ""}
          </div>
          <div class="item-main">
            <div class="item-name" title="${escapeHtml(item.path)}">${escapeHtml(item.name)}</div>
            <div class="item-sub">
              <span class="status-dot ${item.status}"></span>
              <span>${escapeHtml(statusText)}</span>
            </div>
            ${mini}
          </div>
          <div class="item-actions">
            <button class="remove-item" data-remove="${item.id}" title="${t("Olib tashlash")}">×</button>
            ${index > 0 ? `<button class="remove-item" data-up="${item.id}" title="${t("Yuqoriga surish")}">↑</button>` : ""}
          </div>
        </li>`;
    })
    .join("");
}

function renderFooter() {
  const item = selectedItem();
  const bytes = item ? estimateBytes(item) : null;
  const estValue = $("estValue");
  const estSub = $("estSub");

  if (!item || !item.probe) {
    estValue.textContent = "—";
    estSub.textContent = item && item.status === "loading" ? t("video o'qilmoqda…") : t("video tanlanmagan");
  } else {
    const s = item.settings;
    const limit = isAudioOnly(s.codec) ? 0 : Number(s.splitMb) * 1024 * 1024;
    const count = limit && bytes ? Math.ceil(bytes / (limit * 0.97)) : 1;
    const many = count > 1 ? ` · ${t("{count} qism", { count })}` : "";
    estValue.textContent = bytes ? `≈ ${fmtBytes(bytes)}${many}` : "—";
    const parts = [];
    if (s.mode === "size") parts.push(t("maqsad {mb} MB", { mb: s.targetMb }));
    else parts.push(`CRF ${s.crf}`);
    parts.push(s.resolution === "original" ? t("asl ruxsat") : `${s.resolution}p`);
    parts.push(s.fps === "original" ? t("asl fps") : `${s.fps} fps`);
    parts.push(s.codec.toUpperCase().replace("H264", "H.264").replace("H265", "H.265"));
    if (s.crop !== "original") parts.push(t("kadr {crop}", { crop: s.crop }));
    if (s.rotate !== "0") parts.push(`${s.rotate}°`);
    if (usesHw(s)) parts.push("GPU");
    if (isAudioOnly(s.codec)) parts.splice(0, parts.length, t("faqat ovoz · {codec} {kbps}k", { codec: s.codec.toUpperCase(), kbps: audioKbpsOf(s) }));
    if (s.speed !== "1") parts.push(`${s.speed}×`);
    if (isCopy(s)) {
      parts.splice(0, parts.length, t("nusxa (sifat o'zgarmaydi)"));
      if (s.audio === "none") parts.push(t("ovozsiz"));
    }
    if (limit) parts.push(t("bo'laklar {mb} MB", { mb: s.splitMb }));
    estSub.textContent = `${parts.join(" · ")} · ${fmtTime(outputSeconds(item))}`;
  }

  $("startBtn").disabled = state.running || state.updating || !state.items.some((i) => i.status !== "done" && i.probe);

  const out = $("outPath");
  if (item && item.output) {
    out.textContent = `\u200E${item.output.split(/[\\/]/).pop()}\u200E`; // LRM: rtl kesishda raqamli nom buzilmasin
    out.title = item.output;
  } else {
    out.textContent = "—";
    out.title = "";
  }
}

function audioKbpsOf(s) {
  if (s.audio !== "none") return Number(s.audio);
  return isAudioOnly(s.codec) ? 192 : 0;
}

function outputSeconds(item) {
  const end = item.end || durationOf(item);
  return Math.max(0, end - (item.start || 0)) / speedOf(item.settings);
}

function usesHw(s) {
  return s.hw === "on" && s.mode === "crf" && Boolean(state.hw && state.hw[s.codec]);
}

function estimateBytes(item) {
  const p = item && item.probe;
  if (!p) return null;
  const s = item.settings;
  const dur = Math.max(0.2, outputSeconds(item));
  if (isCopy(s)) return (p.size * dur) / Math.max(dur, p.duration);
  let audioKbps = audioKbpsOf(s);
  // AAC past diskretizatsiyada so'ralgan bitrate'ni bera olmaydi (8 kHz mono: ko'pi bilan 48k)
  if (s.codec !== "mp3" && s.codec !== "vp9" && p.sampleRate && p.channels) {
    audioKbps = Math.min(audioKbps, (6 * p.sampleRate * p.channels) / 1000);
  }

  if (isAudioOnly(s.codec)) return (audioKbps * 1000 * dur) / 8;
  if (s.mode === "size") return clamp(Number(s.targetMb) || 50, 1, 5000) * 1024 * 1024;

  let scale = 1;
  if (s.resolution !== "original") {
    const target = Number(s.resolution);
    const currentMin = Math.min(p.width, p.height) || target;
    scale = Math.min(1, target / currentMin);
  }
  // Kadr kamaysa: CPU kodlovchida hajm sekin kamayadi, GPU'da deyarli mutanosib.
  // ponytail: koeffitsientlar dars/kamera yozuvida o'lchangan (VideoToolbox va VAAPI);
  // harakatli videoda hajm boshqacha chiqadi — aniq chegara kerak bo'lsa "Maqsad hajm".
  const hw = usesHw(s);
  let fpsFactor = hw ? 2 : 1;
  if (s.fps !== "original" && p.fps > 0) {
    fpsFactor *= Math.pow(Math.min(1, Number(s.fps) / p.fps), hw ? 0.75 : 0.15);
  }

  const bpp = 0.065 * Math.pow(2, (23 - s.crf) / 6);
  let cropFactor = 1;
  if (s.crop !== "original" && p.width && p.height) {
    const [a, b] = s.crop.split(":").map(Number);
    const turned = s.rotate === "90" || s.rotate === "270";
    const source = turned ? p.height / p.width : p.width / p.height;
    cropFactor = Math.min(source / (a / b), a / b / source);
  }
  const pixelsPerSecond = p.width * p.height * cropFactor * (p.fps || 30);
  const videoKbps = (pixelsPerSecond * bpp) / 1000 * scale * scale * fpsFactor;
  const totalKbps = videoKbps + audioKbps + 8;
  return (totalKbps * 1000 * dur) / 8;
}

/* ---------------------------------------------------------------- settings */

function setActive(groupId, value) {
  const group = $(groupId);
  if (!group) return;
  for (const btn of group.querySelectorAll("button")) {
    btn.classList.toggle("active", btn.dataset.value === value);
  }
}

function syncSettingsUI() {
  const item = selectedItem();
  const disabled = !item || !item.probe;

  setSettingsFor(item ? item.name : "—");
  document.querySelectorAll(".settings-body .seg button").forEach((btn) => {
    btn.disabled = disabled;
  });

  if (!item) {
    setActive("modeSeg", "");
    setActive("resSeg", "");
    setActive("fpsSeg", "");
    setActive("codecSeg", "");
    setActive("audioSeg", "");
    for (const id of ["presetSeg", "cropSeg", "rotateSeg", "speedSeg", "hwSeg", "splitSeg"]) setActive(id, "");
    $("modeHint").hidden = true;
    $("hwHint").textContent = "";
    renderCustomPresets();
    return;
  }

  const s = item.settings;
  setActive("modeSeg", s.mode);
  setActive("resSeg", s.resolution);
  setActive("fpsSeg", s.fps);
  setActive("codecSeg", s.codec);
  setActive("audioSeg", s.audio);
  setActive("presetSeg", s.preset);
  setActive("cropSeg", s.crop);
  setActive("rotateSeg", s.rotate);
  setActive("speedSeg", s.speed);
  setActive("splitSeg", s.splitMb);

  const audioOnly = isAudioOnly(s.codec);
  const copy = isCopy(s);
  for (const field of document.querySelectorAll(".video-only, .encode-only")) {
    field.hidden = (audioOnly && field.classList.contains("video-only"))
      || (copy && field.classList.contains("encode-only"));
  }
  $("modeHint").hidden = !copy;
  $("crfField").hidden = audioOnly || s.mode !== "crf";
  $("sizeField").hidden = audioOnly || s.mode !== "size";
  $("audioSeg").querySelector('[data-value="none"]').disabled = disabled || audioOnly;

  const encoder = state.hw && state.hw[s.codec];
  const hwAllowed = Boolean(encoder) && s.mode === "crf";
  setActive("hwSeg", usesHw(s) ? "on" : "off");
  $("hwSeg").querySelector('[data-value="on"]').disabled = disabled || !hwAllowed;
  $("hwHint").textContent = !state.hw ? t("GPU tekshirilmoqda…")
    : s.mode === "size" ? t("Maqsad hajm rejimi faqat CPU'da ishlaydi")
    : s.codec === "vp9" ? t("VP9 uchun GPU yo'q")
    : !encoder ? t("Bu kompyuterda mos GPU kodlovchi topilmadi")
    : usesHw(s) ? t("{encoder}: ancha tez, fayl biroz kattaroq bo'lishi mumkin", { encoder })
    : t("GPU mavjud: {encoder}", { encoder });

  for (const btn of $("presetSeg").querySelectorAll("button")) btn.disabled = disabled || usesHw(s);

  video.defaultPlaybackRate = speedOf(s);
  video.playbackRate = speedOf(s);
  $("crfRange").value = String(s.crf);
  $("crfVal").textContent = String(s.crf);
  $("sizeInput").value = String(s.targetMb);

  const hint = s.crf <= 20 ? t("yuqori sifat, katta hajm")
    : s.crf <= 24 ? t("muvozanatli sifat")
    : s.crf <= 28 ? t("kichik hajm, o'rtacha sifat")
    : t("juda kichik hajm");
  $("crfHint").textContent = `${s.crf} — ${hint}`;

  const pct = ((s.crf - 18) / (32 - 18)) * 100;
  $("crfRange").style.background =
    `linear-gradient(90deg, var(--a1) 0%, var(--a2) ${pct}%, rgba(255,255,255,.09) ${pct}%)`;

  for (const btn of document.querySelectorAll("#presets button")) {
    btn.classList.toggle("active", btn.dataset.preset === state.activePreset);
  }
  renderCustomPresets();
}

function renderCustomPresets() {
  const saved = loadJson(PRESETS_KEY, {});
  const chips = Object.keys(saved).map((name) => {
    const safe = escapeHtml(name);
    const active = state.activePreset === `custom:${name}` ? "active" : "";
    return `<span class="chip-pair"><button class="${active}" data-custom="${safe}">${safe}</button>` +
      `<button data-delete="${safe}" title="${t("Presetni o'chirish")}" aria-label="${t("{name} presetini o'chirish", { name: safe })}">×</button></span>`;
  });
  const disabled = selectedItem() ? "" : "disabled";
  chips.push(`<button class="add-preset" data-add ${disabled}>${t("+ O'z presetim")}</button>`);
  $("customPresets").innerHTML = chips.join("");
}

function onCustomPresetClick(event) {
  const btn = event.target.closest("button");
  if (!btn) return;
  if ("add" in btn.dataset) {
    $("presetForm").hidden = false;
    $("presetName").value = "";
    $("presetName").focus();
  } else if ("delete" in btn.dataset) {
    const saved = loadJson(PRESETS_KEY, {});
    delete saved[btn.dataset.delete];
    saveJson(PRESETS_KEY, saved);
    renderCustomPresets();
  } else if ("custom" in btn.dataset) {
    applyPreset(btn.dataset.custom, true);
  }
}

function savePreset(event) {
  event.preventDefault();
  const item = selectedItem();
  const name = $("presetName").value.trim();
  if (!item || !name) return;
  const saved = loadJson(PRESETS_KEY, {});
  saved[name] = { ...item.settings };
  saveJson(PRESETS_KEY, saved);
  state.activePreset = `custom:${name}`;
  $("presetForm").hidden = true;
  syncSettingsUI();
}

function setSetting(key, value) {
  const item = selectedItem();
  if (!item) return;
  item.settings[key] = value;
  state.activePreset = null;
  reopenDone(item);

  if (key === "codec" && isAudioOnly(value) && item.settings.audio === "none") item.settings.audio = "192";
  if (key === "codec" || key === "mode") syncOutput(item);
  if (key === "mode" && value === "size") {
    item.settings.targetMb = clampNumber(item.settings.targetMb);
  }
  rememberSettings(item.settings);
  syncSettingsUI();
  renderFooter();
}

function clampNumber(v) {
  return clamp(Number(v) || 50, 1, 5000);
}

/* Tayyor videoning sozlamasi o'zgarsa, uni qayta siqish mumkin bo'ladi.
   Oldingi natija ustiga yozilmasligi uchun yangi bo'sh nom olinadi. */
function reopenDone(item) {
  if (item.status !== "done") return;
  item.status = "ready";
  item.customOutput = false;
  refreshOutput(item);
  renderQueue();
}

/* Qo'lda tanlangan nom faqat kengaytmasi formatga mos bo'lsa saqlanadi. */
async function syncOutput(item) {
  const ext = `.${outExt(item)}`;
  if (item.customOutput && item.output.toLowerCase().endsWith(ext)) return;
  item.customOutput = false;
  await refreshOutput(item);
}

async function refreshOutput(item) {
  try {
    item.output = await suggestOutput(item);
    renderFooter();
  } catch (_) {
    /* e'tiborsiz */
  }
}

async function applyPreset(name, custom = false) {
  const item = selectedItem();
  if (!item) return;
  const preset = custom ? cleanSettings(loadJson(PRESETS_KEY, {})[name]) : PRESETS[name];
  if (!preset) return;
  Object.assign(item.settings, { ...DEFAULTS, hw: item.settings.hw, ...preset });
  reopenDone(item);
  state.activePreset = custom ? `custom:${name}` : name;
  rememberSettings(item.settings);
  await syncOutput(item);
  syncSettingsUI();
  renderFooter();
}

/* ---------------------------------------------------------------- timeline */

function renderTimeline() {
  const item = selectedItem();
  const rail = $("tlRail");
  if (!item || !item.probe) {
    rail.classList.remove("has-media");
    $("tlSel").style.left = "0%";
    $("tlSel").style.width = "0%";
    $("hStart").style.left = "0%";
    $("hEnd").style.left = "0%";
    $("trimInfo").textContent = "0:00 — 0:00";
    $("tStart").textContent = "0:00";
    $("tEnd").textContent = "0:00";
    $("tDur").textContent = "—";
    return;
  }
  rail.classList.add("has-media");
  const total = durationOf(item) || 1;
  const startPct = clamp((item.start / total) * 100, 0, 100);
  const endPct = clamp((item.end / total) * 100, 0, 100);

  $("tlSel").style.left = `${startPct}%`;
  $("tlSel").style.width = `${Math.max(0, endPct - startPct)}%`;
  $("hStart").style.left = `${startPct}%`;
  $("hEnd").style.left = `${endPct}%`;

  $("trimInfo").textContent = `${fmtTime(item.start)} — ${fmtTime(item.end)}`;
  $("tStart").textContent = fmtTime(item.start);
  $("tEnd").textContent = fmtTime(item.end);
  $("tDur").textContent = t("davomiylik {time}", { time: fmtTime((item.end || total) - item.start) });
}

function updatePlayhead() {
  const item = selectedItem();
  const total = durationOf(item);
  const head = $("tlHead");
  $("curTime").textContent = fmtTime(total ? previewTime() : 0);
  if (!total) {
    head.style.left = "0%";
    return;
  }
  const pct = clamp((previewTime() / total) * 100, 0, 100);
  head.style.left = `${pct}%`;
}

function setTrim(which, seconds) {
  const item = selectedItem();
  if (!item || !item.probe) return;
  const total = durationOf(item);
  const minGap = Math.min(0.2, total / 10);

  if (which === "start") {
    item.start = clamp(seconds, 0, item.end - minGap);
  } else {
    item.end = clamp(seconds, item.start + minGap, total);
  }
  // kadr rejimida kesish nuqtasi darhol ko'rinadi
  if (frames.active) seekPreview(item[which]);
  renderTimeline();
  renderFooter();
}

function setupTimeline() {
  const rail = $("tlRail");
  let drag = null;

  const timeAt = (clientX) => {
    const rect = rail.getBoundingClientRect();
    const ratio = clamp((clientX - rect.left) / rect.width, 0, 1);
    return ratio * (durationOf(selectedItem()) || 0);
  };

  rail.addEventListener("pointerdown", (event) => {
    const item = selectedItem();
    if (!item || !item.probe) return;
    const target = event.target.closest(".tl-handle");
    if (target) {
      drag = target.dataset.handle;
    } else {
      drag = "head";
      seekPreview(timeAt(event.clientX));
    }
    if (drag === "start" || drag === "end") {
      setTrim(drag, timeAt(event.clientX));
    }
    rail.setPointerCapture(event.pointerId);
    event.preventDefault();
  });

  rail.addEventListener("pointermove", (event) => {
    if (!drag) return;
    if (drag === "head") {
      seekPreview(timeAt(event.clientX));
    } else {
      setTrim(drag, timeAt(event.clientX));
    }
  });

  const stop = () => {
    drag = null;
  };
  rail.addEventListener("pointerup", stop);
  rail.addEventListener("pointercancel", stop);
}

/* ---------------------------------------------------------------- preview */

function selectItem(id) {
  const item = getItem(id);
  state.selectedId = id;
  state.activePreset = null;
  renderQueue();
  renderFooter();
  syncSettingsUI();
  renderTimeline();

  if (!item) return;

  // Fayl o'qib bo'lingunicha preview ochilmaydi: webview'ga ruxsat shundan keyin beriladi.
  const path = item.probe ? item.path : "";
  if ((video.dataset.path || "") !== path) openPreview(item.probe ? item : null);
  setSettingsFor(item.name);
}

function setSettingsFor(name) {
  $("settingsFor").textContent = name;
  $("settingsFor").title = name;
}

/* WebView ijro etolmaydigan formatlar (kamera eksporti MPEG-PS va h.k.; Linux'da deyarli
   hammasi) uchun preview ffmpeg kadrlaridan yig'iladi. */
const frames = { active: false, time: 0, playing: false, run: 0, dirty: false, job: null };
let previewWatchdog = 0;

function openPreview(item) {
  clearTimeout(previewWatchdog);
  frames.active = false;
  frames.playing = false;
  frames.run++;
  video.pause();
  video.removeAttribute("src");
  video.load();
  video.dataset.path = item ? item.path : "";
  video.hidden = false;
  $("framePreview").hidden = true;
  $("framePreview").removeAttribute("src");
  $("frameNote").hidden = true;
  $("stageEmpty").hidden = false;
  $("curTime").textContent = "0:00";
  $("durTime").textContent = item ? fmtTime(durationOf(item)) : "0:00";
  if (item && item.noPlayback) {
    useFrames(item);
  } else if (item) {
    video.src = convertFileSrc(item.path);
    video.load();
    // Ba'zi formatlarda WebView xato ham bermay qotib qoladi.
    previewWatchdog = setTimeout(() => {
      if (video.readyState === 0) useFrames(item);
    }, 6000);
  }
  updatePlayButton();
}

function useFrames(item) {
  if (frames.active || !item.probe || video.dataset.path !== item.path) return;
  clearTimeout(previewWatchdog);
  item.noPlayback = true;
  frames.active = true;
  video.removeAttribute("src");
  video.load();
  video.hidden = true;
  $("framePreview").hidden = false;
  $("frameNote").hidden = false;
  $("stageEmpty").hidden = true;
  $("durTime").textContent = fmtTime(durationOf(item));
  seekPreview(item.start || Math.min(1, durationOf(item) * 0.25));
  updatePlayButton();
}

function previewTime() {
  return frames.active ? frames.time : video.currentTime;
}

function seekPreview(seconds) {
  if (!frames.active) {
    video.currentTime = seconds;
    updatePlayhead();
    return Promise.resolve();
  }
  // oxirgi kadrdan keyin ffmpeg hech narsa bermaydi
  frames.time = clamp(seconds, 0, Math.max(0, durationOf(selectedItem()) - 0.5));
  updatePlayhead();
  return requestFrame();
}

function requestFrame() {
  frames.dirty = true;
  frames.job = frames.job || drawFrames();
  return frames.job;
}

/* Bir vaqtda bitta ffmpeg: so'rovlar to'planib qolsa, faqat oxirgi joy chiziladi. */
async function drawFrames() {
  // birinchi qadam doim bor (dirty), shuning uchun job'ni shu yerning o'zi bo'shatadi
  while (frames.dirty && frames.active) {
    frames.dirty = false;
    const item = selectedItem();
    const run = frames.run;
    try {
      const file = await invoke("thumbnail", { path: item.path, at: frames.time, format: item.probe.format, large: true });
      if (run === frames.run) $("framePreview").src = convertFileSrc(file);
    } catch (_) {
      /* shu joydan kadr olinmadi — oldingisi qoladi */
    }
  }
  frames.job = null;
}

async function playFrames() {
  const run = ++frames.run;
  const item = selectedItem();
  const end = item.end || durationOf(item);
  if (frames.time >= end - 0.6) await seekPreview(item.start);
  let last = performance.now();
  while (frames.playing && run === frames.run) {
    await new Promise((resolve) => setTimeout(resolve, 250));
    const now = performance.now();
    const next = frames.time + ((now - last) / 1000) * speedOf(item.settings);
    last = now;
    if (!frames.playing || run !== frames.run) break;
    if (next >= end - 0.5) frames.playing = false;
    frames.time = Math.min(next, Math.max(0, end - 0.5));
    updatePlayhead();
    await requestFrame();
  }
  updatePlayButton();
}

function togglePlay() {
  if (frames.active) {
    frames.playing = !frames.playing;
    if (frames.playing) playFrames();
    updatePlayButton();
    return;
  }
  if (!video.getAttribute("src")) return;
  if (video.paused) {
    video.play().catch(() => {});
  } else {
    video.pause();
  }
}

function updatePlayButton() {
  const playing = frames.active ? frames.playing : !video.paused && !video.ended;
  $("playBtn").innerHTML = playing
    ? '<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M7 5h4v14H7zM13 5h4v14h-4z"/></svg>'
    : '<svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor"><path d="M8 5v14l11-7z"/></svg>';
  $("bigPlay").hidden = playing || !video.dataset.path;
}

/* ---------------------------------------------------------------- running */

function setRunningUI(running) {
  $("startBtn").disabled = running;
  $("startLabel").textContent = running ? t("Siqilmoqda…") : t("Siqishni boshlash");
  $("cancelBtn").hidden = !running;
  $("progressStrip").hidden = !running;
  $("progressMeta").hidden = !running;

  const block = document.querySelector(".est-block");
  if (block) block.style.visibility = running ? "hidden" : "visible";
  const sep = document.querySelector(".est-sep");
  if (sep) sep.style.visibility = running ? "hidden" : "visible";
  $("estSub").style.visibility = running ? "hidden" : "visible";

  if (!running) {
    $("progressFill").style.width = "0%";
    $("progressPercent").textContent = "0%";
    $("progressLabel").textContent = t("Siqilmoqda…");
    $("progressSpeed").textContent = "";
    renderFooter();
  }
  renderUpdateBar();
}

function updateProgress(percent, speed) {
  if (!(speed > 0)) $("progressSpeed").textContent = "";
  $("progressFill").style.width = `${clamp(percent, 0, 100)}%`;
  $("progressPercent").textContent = `${Math.round(percent)}%`;
  if (speed > 0) {
    const item = selectedItem();
    const total = item ? Math.max(0.1, outputSeconds(item)) : 0;
    const remaining = total * (1 - percent / 100) / speed;
    const left = remaining > 0 ? ` · ${t("~{time} qoldi", { time: fmtTime(remaining) })}` : "";
    $("progressSpeed").textContent = t("{speed}× tezlik", { speed: speed.toFixed(2) }) + left;
  }
}

async function startAll() {
  if (state.running || state.updating) return;
  const queue = state.items.filter((item) => item.probe && item.status !== "done");
  if (!queue.length) return;

  state.running = true;
  state.cancelRequested = false;
  setRunningUI(true);

  for (const item of queue) {
    if (state.cancelRequested) break;
    await runItem(item);
  }

  state.running = false;
  state.currentJobId = null;
  setRunningUI(false);
  renderAll();
}

/* Preview ijrosi (ayniqsa kadr rejimida) siqishdan protsessorni tortib oladi. */
function pausePreview() {
  frames.playing = false;
  video.pause();
  updatePlayButton();
}

function specOf(item, output, settings = item.settings) {
  return {
    input: item.path,
    output,
    start: item.start,
    end: item.end,
    mode: isCopy(settings) ? "copy" : settings.mode === "size" ? "size" : "crf",
    crf: settings.crf,
    targetMb: settings.targetMb,
    preset: settings.preset,
    resolution: settings.resolution,
    fps: settings.fps,
    codec: settings.codec,
    audio: settings.audio,
    crop: settings.crop,
    rotate: Number(settings.rotate),
    speed: speedOf(settings),
    hw: usesHw(settings),
    splitMb: Number(settings.splitMb),
    totalDuration: durationOf(item),
  };
}

/* Navbatdagi videolarni (har birining kesish oralig'i bilan) bitta faylga ulaydi.
   Ovoz va bo'laklash sozlamasi tanlangan videonikidan olinadi. */
async function joinAll() {
  const items = state.items.filter((item) => item.probe);
  if (state.running || state.updating || items.length < 2) return;
  const chosen = (selectedItem() && selectedItem().probe ? selectedItem() : items[0]).settings;

  state.running = true;
  state.cancelRequested = false;
  setRunningUI(true);
  renderQueue();
  pausePreview();
  $("startLabel").textContent = t("Birlashtirilmoqda…");
  $("progressLabel").textContent = t("Birlashtirilmoqda…");

  try {
    const output = await suggestOutput(items[0], true);
    const settings = { ...chosen, mode: "copy", codec: "h264" };
    const specs = items.map((item) => specOf(item, output, settings));
    const jobId = await invoke("start_join", { specs, output });
    // navbatda yo'q "ish": hodisalar oddiy video bilan bir xil yo'ldan keladi
    const job = { id: -1, name: output.split(/[\\/]/).pop(), probe: null, status: "running", progress: 0 };
    state.currentJobId = jobId;
    await new Promise((resolve) => pendingJobs.set(jobId, { item: job, resolve }));
  } catch (error) {
    toast(tError(error), "error");
  }

  state.running = false;
  state.currentJobId = null;
  setRunningUI(false);
  renderAll();
}

function runItem(item) {
  return new Promise(async (resolve) => {
    pausePreview();
    item.status = "running";
    item.progress = 0;
    item.error = null;
    renderAll();
    selectItem(item.id);
    $("progressLabel").textContent = isCopy(item.settings) ? t("Nusxalanmoqda…") : t("Siqilmoqda…");

    // Nom fayl qo'shilganda olingan: o'shandan beri band bo'lgan bo'lishi mumkin (a.mov + a.mp4).
    const taken = state.items.some((other) => other !== item && other.status === "done"
      && other.output.toLowerCase() === item.output.toLowerCase());
    if (!item.output || !item.customOutput || taken) {
      item.customOutput = false;
      try {
        item.output = await suggestOutput(item);
      } catch (error) {
        item.status = "error";
        item.error = String(error);
        renderAll();
        return resolve();
      }
    }

    const spec = specOf(item, item.output);

    try {
      const jobId = await invoke("start_job", { spec });
      item.jobId = jobId;
      state.currentJobId = jobId;
      pendingJobs.set(jobId, { item, resolve });
    } catch (error) {
      item.status = "error";
      item.error = String(error);
      toast(`${item.name}: ${tError(error)}`, "error");
      renderAll();
      resolve();
    }
  });
}

async function cancelCurrent() {
  state.cancelRequested = true;
  if (state.currentJobId != null) {
    try {
      await invoke("cancel_job", { id: state.currentJobId });
    } catch (_) {
      /* e'tiborsiz */
    }
  }
}

async function listenEvents() {
  await TAURI.event.listen("job-progress", (event) => {
    const { id, percent, speed } = event.payload;
    const job = pendingJobs.get(id);
    if (!job) return;
    job.item.progress = percent;
    if (state.currentJobId === id) updateProgress(percent, speed);
    const bar = document.querySelector(`.queue-item[data-id="${job.item.id}"] .mini-progress i`);
    if (bar) bar.style.width = `${percent.toFixed(1)}%`;
    const sub = document.querySelector(`.queue-item[data-id="${job.item.id}"] .item-sub span:last-child`);
    if (sub) sub.textContent = `${Math.round(percent)}%`;
  });

  await TAURI.event.listen("job-done", (event) => {
    const { id, output, size, parts } = event.payload;
    const job = pendingJobs.get(id);
    if (!job) return;
    job.item.status = "done";
    job.item.progress = 100;
    job.item.output = output;
    job.item.outSize = size;
    job.item.parts = parts;
    pendingJobs.delete(id);
    if (parts > 1) {
      toast(t("{name} tayyor — {count} qism, {size}", { name: job.item.name, count: parts, size: fmtBytes(size) }));
    } else if (job.item.probe && !isCopy(job.item.settings) && size > job.item.probe.size) {
      toast(t("{name}: natija asldan katta ({size}). CRF'ni oshiring yoki CPU'ni tanlang.", { name: job.item.name, size: fmtBytes(size) }), "error");
    } else {
      toast(t("{name} tayyor — {size}", { name: job.item.name, size: fmtBytes(size) }));
    }
    renderAll();
    if (state.currentJobId === id) state.currentJobId = null;
    job.resolve();
  });

  await TAURI.event.listen("job-error", (event) => {
    const { id, message } = event.payload;
    const job = pendingJobs.get(id);
    if (!job) return;
    job.item.status = "error";
    job.item.error = message;
    pendingJobs.delete(id);
    toast(`${job.item.name}: ${tError(message)}`, "error");
    renderAll();
    if (state.currentJobId === id) state.currentJobId = null;
    job.resolve();
  });

  await TAURI.event.listen("update-progress", (event) => {
    const { downloaded, total } = event.payload;
    if (!total) return;
    $("ubFill").style.width = `${Math.min(100, (downloaded / total) * 100).toFixed(1)}%`;
    $("ubNotes").textContent =
      `${(downloaded / 1048576).toFixed(1)} / ${(total / 1048576).toFixed(1)} MB`;
  });

  await TAURI.event.listen("job-cancelled", (event) => {
    const { id } = event.payload;
    const job = pendingJobs.get(id);
    if (!job) return;
    job.item.status = "cancelled";
    pendingJobs.delete(id);
    toast(t("{name} bekor qilindi", { name: job.item.name }));
    renderAll();
    if (state.currentJobId === id) state.currentJobId = null;
    job.resolve();
  });
}

/* ---------------------------------------------------------------- updates */

let updateInfo = null;

async function checkUpdates(manual = false) {
  try {
    const info = await invoke("check_update");
    if (!info) {
      if (manual) toast(t("Sizda eng so'nggi versiya o'rnatilgan"));
      return;
    }
    updateInfo = info;
    renderUpdateBar();
    $("updateBar").hidden = false;
  } catch (error) {
    if (manual) toast(t("Tekshirib bo'lmadi: {error}", { error: tError(error) }), "error");
  }
}

function renderUpdateBar() {
  // O'rnatish ilovani qayta ishga tushiradi: ish ketayotganda tugma yopiq.
  $("ubInstall").disabled = state.running || state.updating;
  if (!updateInfo || state.updating) return; // yuklanayotganda matnga tegmaymiz
  $("ubVersion").textContent = updateInfo.version;
  const notes = (updateInfo.notes || "").trim().split("\n")[0];
  $("ubNotes").textContent = state.running
    ? t("Joriy ish tugagach yangilash mumkin")
    : notes
      ? notes.slice(0, 120)
      : t('Yuklab olish uchun "Yangilash" tugmasini bosing');
}

async function installUpdate() {
  if (state.running || state.updating) return;
  const button = $("ubInstall");
  state.updating = true;
  button.disabled = true;
  renderAll();
  button.textContent = t("Yuklanmoqda…");
  $("ubProgress").hidden = false;
  $("ubNotes").textContent = t("Yuklanmoqda…");
  try {
    await invoke("install_update");
  } catch (error) {
    toast(t("Yangilashda xato: {error}", { error: tError(error) }), "error");
    state.updating = false;
    button.textContent = t("Yangilash");
    $("ubProgress").hidden = true;
    renderUpdateBar();
    renderAll();
  }
}

/* ------------------------------------------------------------------ events */

function bindEvents() {
  $("addBtn").addEventListener("click", pickFiles);
  $("pickBtn").addEventListener("click", pickFiles);
  $("dropZone").addEventListener("dblclick", pickFiles);

  $("startBtn").addEventListener("click", startAll);
  $("joinBtn").addEventListener("click", joinAll);
  $("cancelBtn").addEventListener("click", cancelCurrent);

  $("checkUpdateBtn").addEventListener("click", () => checkUpdates(true));
  $("ubInstall").addEventListener("click", installUpdate);
  $("ubClose").addEventListener("click", () => {
    $("updateBar").hidden = true;
  });

  $("playBtn").addEventListener("click", togglePlay);
  $("bigPlay").addEventListener("click", togglePlay);

  video.addEventListener("error", () => {
    const item = selectedItem();
    if (item && video.error && video.getAttribute("src")) useFrames(item);
  });
  video.addEventListener("loadeddata", () => {
    // ovozi ochilib, tasviri ochilmagan holat
    const item = selectedItem();
    if (item && item.probe && !video.videoWidth) {
      useFrames(item);
      return;
    }
    $("stageEmpty").hidden = true;
    updatePlayButton();
  });
  video.addEventListener("timeupdate", updatePlayhead);
  video.addEventListener("seeking", updatePlayhead);
  video.addEventListener("play", updatePlayButton);
  video.addEventListener("pause", updatePlayButton);
  video.addEventListener("ended", updatePlayButton);
  video.addEventListener("loadedmetadata", () => {
    const item = selectedItem();
    if (item && item.probe) {
      const previous = item.probe.duration;
      const realDuration = Number.isFinite(video.duration) && video.duration > 0
        ? video.duration
        : previous;
      item.probe.duration = realDuration;
      if (!item.end || Math.abs(item.end - previous) < 0.5) item.end = realDuration;
      renderTimeline();
      renderFooter();
    }
    $("durTime").textContent = fmtTime(video.duration);
  });

  $("queueList").addEventListener("click", (event) => {
    const removeBtn = event.target.closest("[data-remove]");
    if (removeBtn) {
      const id = Number(removeBtn.dataset.remove);
      state.items = state.items.filter((item) => item.id !== id);
      if (state.selectedId === id) {
        state.selectedId = state.items.length ? state.items[0].id : null;
        if (state.selectedId) selectItem(state.selectedId);
        else openPreview(null);
      }
      renderAll();
      return;
    }
    const upBtn = event.target.closest("[data-up]");
    if (upBtn) {
      const index = state.items.findIndex((item) => item.id === Number(upBtn.dataset.up));
      if (index > 0) [state.items[index - 1], state.items[index]] = [state.items[index], state.items[index - 1]];
      renderQueue();
      return;
    }
    const row = event.target.closest(".queue-item");
    if (row) selectItem(Number(row.dataset.id));
  });

  for (const [groupId, key] of [
    ["modeSeg", "mode"],
    ["resSeg", "resolution"],
    ["fpsSeg", "fps"],
    ["codecSeg", "codec"],
    ["audioSeg", "audio"],
    ["presetSeg", "preset"],
    ["cropSeg", "crop"],
    ["rotateSeg", "rotate"],
    ["speedSeg", "speed"],
    ["hwSeg", "hw"],
    ["splitSeg", "splitMb"],
  ]) {
    $(groupId).addEventListener("click", (event) => {
      const btn = event.target.closest("button");
      if (!btn || btn.disabled) return;
      setSetting(key, btn.dataset.value);
    });
  }

  $("crfRange").addEventListener("input", (event) => {
    setSetting("crf", Number(event.target.value));
  });

  $("sizeInput").addEventListener("change", (event) => {
    setSetting("targetMb", clampNumber(event.target.value));
  });

  $("presets").addEventListener("click", (event) => {
    const btn = event.target.closest("button");
    if (btn) applyPreset(btn.dataset.preset);
  });

  $("customPresets").addEventListener("click", onCustomPresetClick);
  $("presetForm").addEventListener("submit", savePreset);
  $("presetName").addEventListener("keydown", (event) => {
    if (event.key === "Escape") $("presetForm").hidden = true;
  });

  $("changeOut").addEventListener("click", async () => {
    const item = selectedItem();
    if (!item) return;
    const ext = outExt(item);
    try {
      const result = await invoke("plugin:dialog|save", {
        options: {
          defaultPath: item.output || item.path.replace(/\.[^.]+$/, "") + `-siqilgan.${ext}`,
          filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
        },
      });
      if (typeof result === "string" && result) {
        item.output = result;
        item.customOutput = true;
        renderFooter();
      }
    } catch (error) {
      toast(t("Saqlash joyini tanlashda xato: {error}", { error }), "error");
    }
  });

  window.addEventListener("keydown", (event) => {
    if (event.target.matches("input, textarea, select, button")) return;
    if (event.code === "Space") {
      event.preventDefault();
      togglePlay();
    }
    const mod = event.metaKey || event.ctrlKey;
    if (mod && event.key.toLowerCase() === "o") {
      event.preventDefault();
      pickFiles();
    }
  });

  window.addEventListener("dragover", (event) => event.preventDefault());
  window.addEventListener("drop", (event) => event.preventDefault());
}

function setupDragDrop() {
  const webview = TAURI && TAURI.webview && TAURI.webview.getCurrentWebview;
  if (!webview) return;
  try {
    TAURI.webview.getCurrentWebview().onDragDropEvent((event) => {
      const type = event.payload.type;
      if (type === "over") {
        $("dropZone").classList.add("drag");
      } else if (type === "leave") {
        $("dropZone").classList.remove("drag");
      } else if (type === "drop") {
        $("dropZone").classList.remove("drag");
        addPaths(event.payload.paths || []);
      }
    });
  } catch (_) {
    /* eski Tauri versiyasi */
  }
}

/* ------------------------------------------------------------------ status */

async function loadHwInfo() {
  try {
    state.hw = await invoke("hw_info");
  } catch (_) {
    state.hw = {};
  }
  syncSettingsUI();
  renderFooter();
}

let ffmpegInfo = null;
let ffmpegError = null;

function renderFfmpegStatus() {
  const pill = $("ffStatus");
  const text = $("ffText");
  if (ffmpegError) {
    pill.classList.add("error");
    text.textContent = t("ffmpeg topilmadi");
    pill.title = tError(ffmpegError);
  } else if (ffmpegInfo) {
    // build qo'shimchalarisiz: "n9.1-7-g…" va "9.1-https://…" ham "9.1" bo'lib chiqadi
    const match = /version\s+n?(\d+(?:\.\d+)+|[^\s]+)/i.exec(ffmpegInfo.version || "");
    text.textContent = match ? t("ffmpeg {version} tayyor", { version: match[1] }) : t("ffmpeg tayyor");
    pill.title = ffmpegInfo.ffmpegPath || "";
  }
}

async function updateFfmpegStatus() {
  try {
    ffmpegInfo = await invoke("ffmpeg_info");
  } catch (error) {
    ffmpegError = error;
    toast(t("ffmpeg topilmadi. macOS: brew install ffmpeg"), "error");
  }
  renderFfmpegStatus();
}

/* ---------------------------------------------------------------- language */

function changeLanguage(next) {
  setLanguage(next);
  setActive("langSeg", lang);
  renderAll();
  renderFfmpegStatus();
  renderUpdateBar();
  $("startLabel").textContent = state.running ? t("Siqilmoqda…") : t("Siqishni boshlash");
  if (!state.running) $("progressLabel").textContent = t("Siqilmoqda…");
}

function setupAppSettings() {
  const dialog = $("appSettings");
  $("settingsBtn").addEventListener("click", () => dialog.showModal());
  $("closeSettings").addEventListener("click", () => dialog.close());
  // Tashqariga (fonga) bosilsa yopiladi.
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog) dialog.close();
  });
  $("langSeg").addEventListener("click", (event) => {
    const btn = event.target.closest("button");
    if (btn) changeLanguage(btn.dataset.value);
  });
  setActive("langSeg", lang);
}

/* -------------------------------------------------------------------- init */

async function init() {
  applyStaticTexts();
  setupAppSettings();
  if (!invoke) {
    $("browserWarning").hidden = false;
    return;
  }

  bindEvents();
  setupTimeline();
  setupDragDrop();
  await listenEvents();
  updateFfmpegStatus();
  loadHwInfo();
  changeLanguage(lang);
  updatePlayButton();
  setTimeout(() => checkUpdates(false), 2000);
}

init();
