//! VideoShrink core.
//!
//! Bu krate Tauri'ga bog'liq emas: ffmpeg/ffprobe bilan ishlash, buyruq
//! qatorini yig'ish, jarayonni kuzatish va bekor qilish — hammasi shu yerda.
//! Shu tufayli uni CLI orqali ham, testlarda ham ishlatish mumkin.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------
// Ma'lumot tuzilmalari
// ---------------------------------------------------------------------------

/// ffprobe natijasi — bitta video haqidagi asosiy ma'lumot.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub vcodec: String,
    /// ffprobe'dagi konteyner nomi ("mov,mp4,...", "mpeg", ...)
    pub format: String,
    pub acodec: Option<String>,
    pub sample_rate: u32,
    pub channels: u32,
    pub size: u64,
    pub bitrate: u64,
}

/// Bitta siqish ishining to'liq tavsifi.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Spec {
    pub input: String,
    pub output: String,
    /// Kesish boshlanishi (sekund)
    pub start: f64,
    /// Kesish tugashi (sekund)
    pub end: f64,
    /// "crf" yoki "size"
    pub mode: String,
    pub crf: f64,
    pub target_mb: f64,
    /// "fast" | "medium" | "slow"
    pub preset: String,
    /// "original" | "1080" | "720" | "480" | "360"
    pub resolution: String,
    /// "original" | "60" | "30" | "24" | "15" | "1"
    pub fps: String,
    /// "h264" | "h265" | "vp9" | "mp3" | "m4a" (oxirgi ikkitasi — faqat ovoz)
    pub codec: String,
    /// "192" | "128" | "96" | "64" | "none"
    pub audio: String,
    /// Markazdan kesish: "original" | "1:1" | "4:5" | "9:16" | "16:9"
    #[serde(default)]
    pub crop: String,
    /// Soat yo'nalishida aylantirish: 0 | 90 | 180 | 270
    #[serde(default)]
    pub rotate: u32,
    /// Ijro tezligi: 0.5 ..= 4
    #[serde(default = "one")]
    pub speed: f64,
    /// GPU (apparat) kodlashni so'rash; faqat CRF rejimida
    #[serde(default)]
    pub hw: bool,
    pub total_duration: f64,
}

fn one() -> f64 {
    1.0
}

impl Default for Spec {
    fn default() -> Self {
        Self {
            input: String::new(),
            output: String::new(),
            start: 0.0,
            end: 0.0,
            mode: "crf".into(),
            crf: 23.0,
            target_mb: 50.0,
            preset: "medium".into(),
            resolution: "original".into(),
            fps: "original".into(),
            codec: "h264".into(),
            audio: "128".into(),
            crop: "original".into(),
            rotate: 0,
            speed: 1.0,
            hw: false,
            total_duration: 0.0,
        }
    }
}

/// Ish jarayoni haqidagi yangilanish.
#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub percent: f64,
    pub pass: u32,
    pub pass_count: u32,
    pub out_time: f64,
    pub speed: f64,
}

/// ffmpeg uchun tayyor reja: bir yoki ikki o'tishdan iborat buyruqlar.
#[derive(Clone, Debug)]
pub struct Plan {
    pub passes: Vec<Vec<String>>,
    pub duration: f64,
    pub output: PathBuf,
}

#[derive(Debug)]
pub enum RunError {
    Cancelled,
    Failed(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::Cancelled => write!(f, "Bekor qilindi"),
            RunError::Failed(e) => write!(f, "{e}"),
        }
    }
}

// ---------------------------------------------------------------------------
// Asboblarni topish
// ---------------------------------------------------------------------------

/// ffmpeg/ffprobe ni topadi: env → PATH → odatiy papkalar.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    find_tool_in(name, &[])
}

/// Qo'shimcha papkalarni ham hisobga oladi (masalan, ilova resurslari ichidagi `binaries/`).
pub fn find_tool_in(name: &str, extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };

    let mut dirs: Vec<PathBuf> = extra_dirs.to_vec();
    if let Ok(dir) = std::env::var("VIDEOSHRINK_FFMPEG_DIR") {
        dirs.push(PathBuf::from(dir));
    }
    if let Ok(path) = std::env::var("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }

    #[cfg(target_os = "macos")]
    dirs.extend(
        ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"]
            .iter()
            .map(PathBuf::from),
    );
    #[cfg(target_os = "linux")]
    dirs.extend(
        ["/usr/bin", "/usr/local/bin", "/snap/bin", "/var/lib/flatpak/exports/bin"]
            .iter()
            .map(PathBuf::from),
    );
    #[cfg(target_os = "windows")]
    dirs.extend(
        [r"C:\Program Files\ffmpeg\bin"]
            .iter()
            .map(PathBuf::from),
    );

    for dir in dirs {
        let candidate = dir.join(&exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// `ffmpeg -version` ning birinchi qatorini qaytaradi (masalan "ffmpeg version 9.0.2").
pub fn tool_version(tool: &Path) -> Option<String> {
    let out = command(tool)
        .arg("-version")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|s| s.trim().to_string())
}

// ---------------------------------------------------------------------------
// Tekshirish (probe)
// ---------------------------------------------------------------------------

fn parse_rate(value: &str) -> f64 {
    if let Some((a, b)) = value.split_once('/') {
        let a: f64 = a.parse().unwrap_or(0.0);
        let b: f64 = b.parse().unwrap_or(1.0);
        if b > 0.0 {
            a / b
        } else {
            0.0
        }
    } else {
        value.parse().unwrap_or(0.0)
    }
}

/// Kirish fayli uchun himoya: "video" niqobidagi playlist boshqa fayllarni
/// yoki tarmoqni o'qiy olmasin. Har bir `-i` oldidan qo'yiladi.
const INPUT_GUARD: [&str; 4] = [
    "-protocol_whitelist",
    "file",
    "-format_whitelist",
    "mov,matroska,webm,avi,flv,asf,mpeg,mpegts,mpegvideo,ogg",
];

pub fn probe(ffprobe: &Path, input: &Path) -> Result<Probe, String> {
    let output = command(ffprobe)
        .args([
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .args(INPUT_GUARD)
        .arg(input)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("ffprobe ishga tushmadi: {e}"))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let first = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("noma'lum xato");
        return Err(format!("Faylni o'qib bo'lmadi: {first}"));
    }

    let root: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("Javobni tahlil qilib bo'lmadi: {e}"))?;

    let streams = root["streams"].as_array().cloned().unwrap_or_default();
    let video = streams
        .iter()
        .find(|s| s["codec_type"].as_str() == Some("video"))
        .ok_or_else(|| "Video oqimi topilmadi".to_string())?;
    let audio = streams
        .iter()
        .find(|s| s["codec_type"].as_str() == Some("audio"));

    let duration = root["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .or_else(|| video["duration"].as_str().and_then(|s| s.parse::<f64>().ok()))
        .unwrap_or(0.0);

    let mut width = video["width"].as_u64().unwrap_or(0) as u32;
    let mut height = video["height"].as_u64().unwrap_or(0) as u32;
    // ffmpeg kadrni filtrlardan oldin o'zi aylantiradi — ko'rinadigan o'lcham kerak.
    let rotation = video["side_data_list"]
        .as_array()
        .and_then(|list| list.iter().find_map(|d| d["rotation"].as_f64()))
        .or_else(|| video["tags"]["rotate"].as_str().and_then(|v| v.parse().ok()))
        .unwrap_or(0.0);
    if (rotation.abs().round() as i64) % 180 == 90 {
        std::mem::swap(&mut width, &mut height);
    }

    Ok(Probe {
        duration,
        width,
        height,
        fps: parse_rate(video["r_frame_rate"].as_str().unwrap_or("0")),
        vcodec: video["codec_name"].as_str().unwrap_or("noma'lum").to_string(),
        format: root["format"]["format_name"].as_str().unwrap_or("").to_string(),
        acodec: audio
            .and_then(|a| a["codec_name"].as_str())
            .map(|s| s.to_string()),
        sample_rate: audio
            .and_then(|a| a["sample_rate"].as_str())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0),
        channels: audio.and_then(|a| a["channels"].as_u64()).unwrap_or(0) as u32,
        size: root["format"]["size"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0),
        bitrate: root["format"]["bit_rate"]
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0),
    })
}

// ---------------------------------------------------------------------------
// Reja tuzish
// ---------------------------------------------------------------------------

fn target_height(resolution: &str) -> Option<u32> {
    match resolution {
        "1080" => Some(1080),
        "720" => Some(720),
        "480" => Some(480),
        "360" => Some(360),
        _ => None,
    }
}

fn target_fps(fps: &str) -> Option<u32> {
    match fps {
        "1" => Some(1),
        "60" => Some(60),
        "30" => Some(30),
        "24" => Some(24),
        "15" => Some(15),
        _ => None,
    }
}

fn null_sink() -> &'static str {
    if cfg!(windows) {
        "NUL"
    } else {
        "/dev/null"
    }
}

pub fn default_ext(codec: &str) -> &'static str {
    match codec {
        "vp9" => "webm",
        "mp3" => "mp3",
        "m4a" => "m4a",
        _ => "mp4",
    }
}

// ---------------------------------------------------------------------------
// Apparat (GPU) kodlash
// ---------------------------------------------------------------------------

const VAAPI_DEVICE: &str = "/dev/dri/renderD128";

#[derive(Clone, Debug)]
pub struct HwEncoder {
    /// Shu kodlovchini ishga tushira olgan ffmpeg
    pub ffmpeg: PathBuf,
    pub name: String,
}

fn hw_candidates(codec: &str) -> Vec<String> {
    let base = match codec {
        "h264" => "h264",
        "h265" => "hevc",
        _ => return Vec::new(),
    };
    let apis: &[&str] = if cfg!(target_os = "macos") {
        &["videotoolbox"]
    } else if cfg!(windows) {
        &["nvenc", "qsv", "amf"]
    } else {
        &["nvenc", "qsv", "vaapi"]
    };
    apis.iter().map(|api| format!("{base}_{api}")).collect()
}

/// CRF qiymatini apparat kodlovchining sifat sozlamasiga o'giradi.
fn hw_quality_args(name: &str, crf: f64) -> Vec<String> {
    let q = format!("{crf:.0}");
    // Koeffitsientlar libx264'ga nisbatan SSIM/hajm o'lchovi bilan moslangan
    // (2026-12-03, Apple Silicon va Intel UHD 730). Kontentga qarab farq qiladi.
    // VideoToolbox shkalasi teskari (1..100).
    let vt = format!("{:.0}", (100.0 - crf * 2.0).clamp(25.0, 85.0));
    // VAAPI CQP xuddi shu raqamda ancha katta fayl beradi.
    let qp = format!("{:.0}", (crf + 3.0).min(51.0));
    let args: Vec<&str> = if name.ends_with("videotoolbox") {
        vec!["-q:v", &vt, "-pix_fmt", "yuv420p"]
    } else if name.ends_with("nvenc") {
        vec!["-rc", "vbr", "-cq", &q, "-b:v", "0", "-pix_fmt", "yuv420p"]
    } else if name.ends_with("qsv") {
        vec!["-global_quality", &q, "-pix_fmt", "nv12"]
    } else if name.ends_with("amf") {
        vec!["-rc", "cqp", "-qp_i", &q, "-qp_p", &q, "-pix_fmt", "yuv420p"]
    } else {
        vec!["-rc_mode", "CQP", "-qp", &qp]
    };
    args.into_iter().map(String::from).collect()
}

/// Haqiqatan ishlaydigan apparat kodlovchini qisqa sinov kodlashi bilan topadi.
/// Ro'yxatda borligi yetarli emas: drayver yoki videokarta bo'lmasligi mumkin.
pub fn detect_hw(ffmpegs: &[PathBuf], codec: &str) -> Option<HwEncoder> {
    for ffmpeg in ffmpegs {
        for name in hw_candidates(codec) {
            let vaapi = name.ends_with("vaapi");
            let mut cmd = command(ffmpeg);
            cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
            if vaapi {
                cmd.args(["-vaapi_device", VAAPI_DEVICE]);
            }
            cmd.args(["-f", "lavfi", "-i", "color=black:s=640x360:d=0.2"]);
            if vaapi {
                cmd.args(["-vf", "format=nv12,hwupload"]);
            }
            cmd.args(["-c:v", &name])
                .args(hw_quality_args(&name, 23.0))
                .args(["-f", "null", null_sink()]);
            if cmd.output().map(|o| o.status.success()).unwrap_or(false) {
                return Some(HwEncoder { ffmpeg: ffmpeg.clone(), name });
            }
        }
    }
    None
}

/// Kamera eksporti (MPEG-PS/TS) kabi konteynerlarda ffmpeg aniq joyga o'tolmaydi:
/// tasvir keyingi kalit kadrdan boshlanadi. Shuning uchun shuncha sekund oldinroq
/// o'qiladi va ortiqchasi chiqishda tashlanadi.
fn seek_preroll(format: &str, at: f64) -> f64 {
    if format.starts_with("mpeg") {
        at.clamp(0.0, 10.0)
    } else {
        0.0
    }
}

/// Videodan bitta kadr: navbatdagi kichik rasm yoki (`large`) preview kadri.
/// WebView hamma formatni ijro etolmaydi, shuning uchun kadrni ffmpeg oladi.
pub fn thumbnail(
    ffmpeg: &Path,
    input: &Path,
    at: f64,
    format: &str,
    large: bool,
    output: &Path,
) -> Result<(), String> {
    let at = at.max(0.0);
    let preroll = seek_preroll(format, at);
    let filter = if large {
        "scale=w='min(960,iw)':h=-2"
    } else {
        "scale=320:180:force_original_aspect_ratio=increase,crop=320:180"
    };
    let mut cmd = command(ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "quiet", "-nostdin", "-y", "-ss"])
        .arg(fmt_num(at - preroll))
        .args(INPUT_GUARD)
        .arg("-i")
        .arg(input);
    if preroll > 0.001 {
        cmd.arg("-ss").arg(fmt_num(preroll));
    }
    let status = cmd
        .args(["-frames:v", "1", "-vf", filter])
        .arg(output)
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("ffmpeg ishga tushmadi: {e}"))?;
    if status.success() && output.is_file() {
        Ok(())
    } else {
        Err("thumbnail".into())
    }
}

#[cfg(unix)]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    matches!((a.metadata(), b.metadata()), (Ok(x), Ok(y)) if x.dev() == y.dev() && x.ino() == y.ino())
}

// ponytail: Windows'da registr/yo'l farqi ushlanadi, hard link emas (std fayl indeksini bermaydi).
#[cfg(not(unix))]
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// Windows'da har bir ffmpeg chaqiruvi konsol oynasini ochib yubormasin.
fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Markazdan kesilgandan keyingi o'lcham (juft sonlar).
fn crop_size(crop: &str, width: u32, height: u32) -> Option<(u32, u32)> {
    let ratio = match crop {
        "1:1" => 1.0,
        "4:5" => 4.0 / 5.0,
        "9:16" => 9.0 / 16.0,
        "16:9" => 16.0 / 9.0,
        _ => return None,
    };
    if width == 0 || height == 0 {
        return None;
    }
    let (w, h) = (width as f64, height as f64);
    let (cw, ch) = if w / h > ratio { (h * ratio, h) } else { (w, w / ratio) };
    let even = |v: f64| (v.round() as u32) & !1;
    Some((even(cw), even(ch)))
}

fn playback_speed(spec: &Spec) -> f64 {
    if spec.speed.is_finite() && spec.speed > 0.0 {
        spec.speed.clamp(0.5, 4.0)
    } else {
        1.0
    }
}

/// Kirish fayli yonida bo'sh nom topadi: `nom-siqilgan.mp4`.
pub fn suggest_output_path(input: &Path, ext: &str) -> PathBuf {
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "video".into());

    let mut candidate = parent.join(format!("{stem}-siqilgan.{ext}"));
    let mut n = 2;
    while candidate.exists() {
        candidate = parent.join(format!("{stem}-siqilgan-{n}.{ext}"));
        n += 1;
    }
    candidate
}

pub fn human_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.1} GB", b / (1024.0 * 1024.0 * 1024.0))
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / (1024.0 * 1024.0))
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn fmt_num(v: f64) -> String {
    format!("{v:.3}")
}

/// Spec + Probe asosida ffmpeg buyruqlarini yig'adi.
/// `hw` — `detect_hw` topgan kodlovchi nomi; maqsad hajm rejimida e'tiborga
/// olinmaydi, chunki aniq hajm uchun 2-pass dasturiy kodlash kerak.
pub fn build_plan(
    spec: &Spec,
    probe: &Probe,
    passlog: &Path,
    hw: Option<&str>,
) -> Result<Plan, String> {
    if spec.input.trim().is_empty() {
        return Err("Kirish fayli ko'rsatilmagan".into());
    }
    let input = PathBuf::from(&spec.input);
    if !input.is_file() {
        return Err(format!("Fayl topilmadi: {}", input.display()));
    }
    if spec.output.trim().is_empty() {
        return Err("Chiqish fayli ko'rsatilmagan".into());
    }
    let output = PathBuf::from(&spec.output);
    // ffmpeg `-y` bilan ishlaydi: boshqacha yozilgan o'sha fayl (Big.mp4 / big.mp4) asl videoni yo'q qiladi.
    if same_file(&input, &output) {
        return Err("Chiqish fayli kirish fayli bilan bir xil".into());
    }
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Papka yaratilmadi: {e}"))?;
        }
    }

    let total = if probe.duration > 0.0 {
        probe.duration
    } else {
        spec.total_duration
    };
    let start = spec.start.max(0.0).min(total.max(0.0));
    let end = if spec.end > start + 0.01 {
        if total > 0.0 {
            spec.end.min(total)
        } else {
            spec.end
        }
    } else {
        total
    };
    let source_duration = (end - start).max(0.05);
    let speed = playback_speed(spec);
    let changed_speed = (speed - 1.0).abs() > 0.001;
    let duration = source_duration / speed;

    let audio_only = spec.codec == "mp3" || spec.codec == "m4a";
    let is_vp9 = spec.codec == "vp9";
    let container = if is_vp9 { "webm" } else { "mp4" };
    let hw = hw.filter(|_| !audio_only && !is_vp9 && spec.mode != "size");
    let vaapi = hw.is_some_and(|n| n.ends_with("vaapi"));

    // --- filtrlash: tezlik -> fps -> aylantirish -> kesish -> o'lcham ---
    // Vaqt filtrlari birinchi: tashlanadigan kadrlar aylantirib, kichraytirib o'tirilmaydi
    // (25 -> 1 fps'da CPU ishi qariyb ikki baravar kam, natija bit-bit bir xil).
    let mut filters: Vec<String> = Vec::new();
    if changed_speed {
        filters.push(format!("setpts=PTS/{speed}"));
    }
    if let Some(f) = target_fps(&spec.fps) {
        let f64_f = f as f64;
        if probe.fps <= 0.0
            || f64_f < probe.fps - 0.5
            || (speed > 1.0 && f64_f <= probe.fps * speed + 0.5)
        {
            filters.push(format!("fps={f}"));
        }
    }
    let (mut w, mut h) = (probe.width, probe.height);
    match spec.rotate {
        90 => filters.push("transpose=1".into()),
        180 => filters.push("hflip,vflip".into()),
        270 => filters.push("transpose=2".into()),
        _ => {}
    }
    if spec.rotate == 90 || spec.rotate == 270 {
        std::mem::swap(&mut w, &mut h);
    }
    if let Some((cw, ch)) = crop_size(&spec.crop, w, h) {
        filters.push(format!("crop={cw}:{ch}"));
        (w, h) = (cw, ch);
    }
    if let Some(target) = target_height(&spec.resolution) {
        if w > 0 && h > 0 && w.min(h) > target {
            if w >= h {
                filters.push(format!("scale=-2:{target}:flags=lanczos"));
            } else {
                filters.push(format!("scale={target}:-2:flags=lanczos"));
            }
        }
    }
    if vaapi {
        filters.push("format=nv12,hwupload".into());
    }

    // --- umumiy qism: kesish (-ss/-t) kirish tomonida, tezlikdan oldin ---
    let mut base: Vec<String> = [
        "-hide_banner",
        "-y",
        "-nostdin",
        "-loglevel",
        "error",
        "-nostats",
        "-progress",
        "pipe:1",
    ]
    .map(String::from)
    .to_vec();
    if vaapi {
        base.extend(["-vaapi_device", VAAPI_DEVICE].map(String::from));
    }
    let preroll = seek_preroll(&probe.format, start);
    if start - preroll > 0.001 {
        base.push("-ss".into());
        base.push(fmt_num(start - preroll));
    }
    base.push("-t".into());
    base.push(fmt_num(source_duration + preroll));
    base.extend(INPUT_GUARD.map(String::from));
    base.push("-i".into());
    base.push(spec.input.clone());
    if preroll > 0.001 {
        // chiqish tomonidagi -ss: filtrlardan keyingi (tezlik o'zgargan) vaqtda
        base.push("-ss".into());
        base.push(fmt_num(preroll / speed));
        base.push("-t".into());
        base.push(fmt_num(duration));
    }

    if audio_only {
        if probe.acodec.is_none() {
            return Err("Bu videoda ovoz yo'q".into());
        }
        let mut args = base;
        args.extend(["-map", "0:a:0", "-vn"].map(String::from));
        args.extend(audio_args(spec, spec.audio.parse::<f64>().unwrap_or(192.0)));
        args.push("-f".into());
        // "ipod" — ffmpeg'dagi .m4a konteyneri
        args.push(if spec.codec == "mp3" { "mp3" } else { "ipod" }.into());
        args.push(output.to_string_lossy().to_string());
        return Ok(Plan {
            passes: vec![args],
            duration,
            output,
        });
    }

    base.extend(["-map", "0:v:0", "-map", "0:a:0?"].map(String::from));
    if !filters.is_empty() {
        base.push("-vf".into());
        base.push(filters.join(","));
    }

    let audio_kbps: f64 = if spec.audio == "none" {
        0.0
    } else {
        spec.audio.parse::<f64>().unwrap_or(128.0)
    };

    if spec.mode == "size" {
        // Maqsad hajm rejimi: ikki o'tishli kodlash.
        let target_bits = spec.target_mb.max(1.0) * 1024.0 * 1024.0 * 8.0;
        let mut vb = (target_bits / duration / 1000.0) - audio_kbps - 10.0;
        vb = vb.max(80.0).round();

        let mut video: Vec<String> = Vec::new();
        if is_vp9 {
            video.extend(
                [
                    "-c:v", "libvpx-vp9",
                    "-b:v", &format!("{vb}k"),
                    "-maxrate", &format!("{}k", (vb * 1.4) as u32),
                    "-bufsize", &format!("{}k", (vb * 2.2) as u32),
                    "-row-mt", "1",
                    "-pix_fmt", "yuv420p",
                ]
                .map(String::from),
            );
        } else {
            let vcodec = if spec.codec == "h265" { "libx265" } else { "libx264" };
            let preset = match spec.preset.as_str() {
                "fast" => "veryfast",
                "slow" => "slow",
                _ => "medium",
            };
            video.extend(
                [
                    "-c:v", vcodec,
                    "-preset", preset,
                    "-b:v", &format!("{vb}k"),
                    "-maxrate", &format!("{}k", (vb * 1.4) as u32),
                    "-bufsize", &format!("{}k", (vb * 2.2) as u32),
                    "-pix_fmt", "yuv420p",
                ]
                .map(String::from),
            );
            if spec.codec == "h265" {
                video.extend(["-tag:v", "hvc1"].map(String::from));
            }
        }

        let log = passlog.to_string_lossy().to_string();

        let mut pass1 = base.clone();
        pass1.extend(video.clone());
        pass1.extend(
            ["-pass", "1", "-passlogfile", &log, "-an", "-f", "null", null_sink()]
                .map(String::from),
        );

        let mut pass2 = base.clone();
        pass2.extend(video);
        pass2.extend(["-pass", "2", "-passlogfile", &log].map(String::from));
        pass2.extend(audio_args(spec, audio_kbps));
        if !is_vp9 {
            pass2.extend(["-movflags", "+faststart"].map(String::from));
        }
        pass2.extend(["-f", container].map(String::from));
        pass2.push(output.to_string_lossy().to_string());

        return Ok(Plan {
            passes: vec![pass1, pass2],
            duration,
            output,
        });
    }

    // Sifat (CRF) rejimi: bir o'tish.
    let mut args = base;
    let crf = spec.crf.clamp(0.0, 51.0);
    if let Some(name) = hw {
        args.extend(["-c:v".to_string(), name.to_string()]);
        args.extend(hw_quality_args(name, crf));
        if spec.codec == "h265" {
            args.extend(["-tag:v", "hvc1"].map(String::from));
        }
        args.extend(["-movflags", "+faststart"].map(String::from));
    } else if is_vp9 {
        let cpu = match spec.preset.as_str() {
            "fast" => "4",
            "slow" => "0",
            _ => "2",
        };
        args.extend(
            [
                "-c:v", "libvpx-vp9",
                "-crf", &format!("{:.0}", crf),
                "-b:v", "0",
                "-row-mt", "1",
                "-cpu-used", cpu,
                "-pix_fmt", "yuv420p",
            ]
            .map(String::from),
        );
    } else {
        let vcodec = if spec.codec == "h265" { "libx265" } else { "libx264" };
        let preset = match spec.preset.as_str() {
            "fast" => "veryfast",
            "slow" => "slow",
            _ => "medium",
        };
        args.extend(
            [
                "-c:v", vcodec,
                "-preset", preset,
                "-crf", &format!("{:.0}", crf),
                "-pix_fmt", "yuv420p",
            ]
            .map(String::from),
        );
        if spec.codec == "h265" {
            args.extend(["-tag:v", "hvc1"].map(String::from));
        }
        args.extend(["-movflags", "+faststart"].map(String::from));
    }

    args.extend(audio_args(spec, audio_kbps));
    args.extend(["-f", container].map(String::from));
    args.push(output.to_string_lossy().to_string());

    Ok(Plan {
        passes: vec![args],
        duration,
        output,
    })
}

fn audio_args(spec: &Spec, audio_kbps: f64) -> Vec<String> {
    if audio_kbps <= 0.0 {
        return vec!["-an".into()];
    }
    let codec = match spec.codec.as_str() {
        "vp9" => "libopus",
        "mp3" => "libmp3lame",
        _ => "aac",
    };
    let mut args = vec![
        "-c:a".to_string(),
        codec.to_string(),
        "-b:a".to_string(),
        format!("{audio_kbps:.0}k"),
    ];
    let speed = playback_speed(spec);
    if (speed - 1.0).abs() > 0.001 {
        args.extend(["-af".to_string(), format!("atempo={speed}")]);
    }
    args
}

// ---------------------------------------------------------------------------
// Bajarish
// ---------------------------------------------------------------------------

/// Rejani bajaradi. Har bir progress satri uchun `on_progress` chaqiriladi.
///
/// ffmpeg avval vaqtinchalik faylga yozadi, asl nom faqat muvaffaqiyatda beriladi:
/// bekor qilinsa yoki xato bo'lsa chala (ochilmaydigan) fayl qolmaydi va ustiga
/// yozilayotgan eski fayl butun turadi.
pub fn run(
    ffmpeg: &Path,
    plan: &Plan,
    cancel: &AtomicBool,
    on_progress: impl FnMut(Progress),
) -> Result<(), RunError> {
    let part = part_path(&plan.output);
    let target = plan.output.to_string_lossy();
    let mut passes = plan.passes.clone();
    for args in &mut passes {
        if let Some(last) = args.last_mut().filter(|last| **last == target) {
            *last = part.to_string_lossy().into_owned();
        }
    }
    let result = run_passes(ffmpeg, &passes, plan.duration, cancel, on_progress).and_then(|()| {
        std::fs::rename(&part, &plan.output)
            .map_err(|e| RunError::Failed(format!("Natija faylini saqlab bo'lmadi: {e}")))
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// `video.mp4` -> `video.part-1234.mp4` (o'sha papkada, shuning uchun nomlash bir zumda).
fn part_path(output: &Path) -> PathBuf {
    let stem = output.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default();
    let ext = output.extension().map(|s| s.to_string_lossy()).unwrap_or_default();
    output.with_file_name(format!("{stem}.part-{}.{ext}", std::process::id()))
}

fn run_passes(
    ffmpeg: &Path,
    passes: &[Vec<String>],
    duration: f64,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(Progress),
) -> Result<(), RunError> {
    let pass_count = passes.len() as u32;

    for (index, args) in passes.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            return Err(RunError::Cancelled);
        }

        let mut child = command(ffmpeg)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| RunError::Failed(format!("ffmpeg ishga tushmadi: {e}")))?;

        // stderr ni alohida oqimda o'qib, oxirgi qatorlarni saqlaymiz.
        let stderr_tail = Arc::new(Mutex::new(String::new()));
        let mut stderr_handle: Option<std::thread::JoinHandle<()>> = None;
        if let Some(stderr) = child.stderr.take() {
            let tail = Arc::clone(&stderr_tail);
            stderr_handle = Some(std::thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    if let Ok(mut buf) = tail.lock() {
                        buf.push_str(&line);
                        buf.push('\n');
                        if buf.len() > 12_000 {
                            let target = buf.len() - 8_000;
                            let cut = (target..buf.len())
                                .find(|i| buf.is_char_boundary(*i))
                                .unwrap_or(buf.len());
                            buf.drain(..cut);
                        }
                    }
                }
            }));
        }

        let mut speed = 0.0f64;
        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                if let Some(v) = line.strip_prefix("out_time_us=") {
                    if let Ok(us) = v.parse::<f64>() {
                        emit(&mut on_progress, index, pass_count, duration, us / 1_000_000.0, speed);
                    }
                } else if let Some(v) = line.strip_prefix("out_time_ms=") {
                    if let Ok(us) = v.parse::<f64>() {
                        emit(&mut on_progress, index, pass_count, duration, us / 1_000_000.0, speed);
                    }
                } else if let Some(v) = line.strip_prefix("speed=") {
                    speed = v.trim_end_matches('x').parse::<f64>().unwrap_or(0.0);
                } else if line == "progress=end" {
                    let pct = ((index + 1) as f64 / pass_count as f64) * 100.0;
                    on_progress(Progress {
                        percent: pct.min(100.0),
                        pass: (index + 1) as u32,
                        pass_count,
                        out_time: duration,
                        speed,
                    });
                }

                if cancel.load(Ordering::SeqCst) {
                    let _ = child.kill();
                    let _ = child.wait();
                    cleanup(passlog_from_args(args));
                    return Err(RunError::Cancelled);
                }
            }
        }

        let status = child
            .wait()
            .map_err(|e| RunError::Failed(format!("Jarayonni kutishda xato: {e}")))?;

        if let Some(handle) = stderr_handle.take() {
            let _ = handle.join();
        }

        if cancel.load(Ordering::SeqCst) {
            cleanup(passlog_from_args(args));
            return Err(RunError::Cancelled);
        }

        if !status.success() {
            let tail = stderr_tail.lock().map(|s| s.clone()).unwrap_or_default();
            let msg = tail
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("noma'lum xato")
                .to_string();
            cleanup(passlog_from_args(args));
            return Err(RunError::Failed(format!(
                "ffmpeg xatosi (kod {:?}): {msg}",
                status.code()
            )));
        }
    }

    if let Some(first) = passes.first() {
        cleanup(passlog_from_args(first));
    }
    Ok(())
}

fn emit(
    on_progress: &mut impl FnMut(Progress),
    index: usize,
    pass_count: u32,
    duration: f64,
    out_time: f64,
    speed: f64,
) {
    let frac = if duration > 0.0 {
        (out_time / duration).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let percent = ((index as f64 + frac) / pass_count as f64 * 100.0).clamp(0.0, 100.0);
    on_progress(Progress {
        percent,
        pass: (index + 1) as u32,
        pass_count,
        out_time,
        speed,
    });
}

fn passlog_from_args(args: &[String]) -> Option<PathBuf> {
    args.iter()
        .position(|a| a == "-passlogfile")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
}

fn cleanup(passlog: Option<PathBuf>) {
    let Some(base) = passlog else { return };
    let dir = base.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
    let stem = base
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if stem.is_empty() {
        return;
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&stem) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Probe {
        Probe {
            duration: 60.0,
            width: 1920,
            height: 1080,
            fps: 30.0,
            vcodec: "h264".into(),
            format: "mov,mp4,m4a,3gp,3g2,mj2".into(),
            acodec: Some("aac".into()),
            sample_rate: 48_000,
            channels: 2,
            size: 50_000_000,
            bitrate: 6_000_000,
        }
    }

    fn spec(input: &str) -> Spec {
        Spec {
            input: input.into(),
            output: "/tmp/out.mp4".into(),
            total_duration: 60.0,
            ..Default::default()
        }
    }

    #[test]
    fn crf_plan_contains_expected_flags() {
        let tmp = std::env::temp_dir().join("vs_test_input.mp4");
        std::fs::write(&tmp, b"x").unwrap();
        let s = spec(tmp.to_str().unwrap());
        let plan = build_plan(&s, &sample(), Path::new("/tmp/passlog"), None).unwrap();
        assert_eq!(plan.passes.len(), 1);
        let args = &plan.passes[0];
        let joined = args.join(" ");
        assert!(joined.contains("-c:v libx264"));
        assert!(joined.contains("-crf 23"));
        assert!(joined.contains("-movflags +faststart"));
        assert!(joined.contains("-map 0:a:0?"));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn size_mode_makes_two_passes() {
        let tmp = std::env::temp_dir().join("vs_test_input2.mp4");
        std::fs::write(&tmp, b"x").unwrap();
        let mut s = spec(tmp.to_str().unwrap());
        s.mode = "size".into();
        s.target_mb = 10.0;
        let plan = build_plan(&s, &sample(), Path::new("/tmp/passlog"), None).unwrap();
        assert_eq!(plan.passes.len(), 2);
        assert!(plan.passes[0].join(" ").contains("-pass 1"));
        assert!(plan.passes[1].join(" ").contains("-pass 2"));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn trim_generates_seek_and_duration() {
        let tmp = std::env::temp_dir().join("vs_test_input3.mp4");
        std::fs::write(&tmp, b"x").unwrap();
        let mut s = spec(tmp.to_str().unwrap());
        s.start = 5.0;
        s.end = 15.0;
        let plan = build_plan(&s, &sample(), Path::new("/tmp/passlog"), None).unwrap();
        let joined = plan.passes[0].join(" ");
        assert!(joined.contains("-ss 5.000"));
        assert!(joined.contains("-t 10.000"));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn scale_only_when_downscaling() {
        let tmp = std::env::temp_dir().join("vs_test_input4.mp4");
        std::fs::write(&tmp, b"x").unwrap();
        let mut s = spec(tmp.to_str().unwrap());
        s.resolution = "720".into();
        let plan = build_plan(&s, &sample(), Path::new("/tmp/passlog"), None).unwrap();
        assert!(plan.passes[0].join(" ").contains("scale=-2:720"));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn finds_bundled_tool_in_extra_dir() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src-tauri/binaries");
        if !dir.exists() {
            return; // binarlar hali tayyorlanmagan
        }
        let found = find_tool_in("ffmpeg", &[dir]);
        assert!(found.is_some(), "bundled ffmpeg topilmadi");
    }

    #[test]
    fn vp9_uses_webm() {
        let tmp = std::env::temp_dir().join("vs_test_input5.mp4");
        std::fs::write(&tmp, b"x").unwrap();
        let mut s = spec(tmp.to_str().unwrap());
        s.codec = "vp9".into();
        s.output = "/tmp/out.webm".into();
        let plan = build_plan(&s, &sample(), Path::new("/tmp/passlog"), None).unwrap();
        let joined = plan.passes[0].join(" ");
        assert!(joined.contains("libvpx-vp9"));
        assert!(joined.contains("-f webm"));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn progress_is_requested() {
        let tmp = std::env::temp_dir().join("vs_test_progress.mp4");
        std::fs::write(&tmp, b"x").unwrap();
        let plan = build_plan(&spec(tmp.to_str().unwrap()), &sample(), Path::new("/tmp/p"), None).unwrap();
        assert!(plan.passes[0].join(" ").contains("-progress pipe:1"));
    }

    #[test]
    fn rotate_crop_speed_change_filters_and_duration() {
        let tmp = std::env::temp_dir().join("vs_test_edit.mp4");
        std::fs::write(&tmp, b"x").unwrap();
        let mut s = spec(tmp.to_str().unwrap());
        s.rotate = 90;
        s.crop = "1:1".into();
        s.resolution = "720".into();
        s.speed = 2.0;
        let plan = build_plan(&s, &sample(), Path::new("/tmp/p"), None).unwrap();
        let joined = plan.passes[0].join(" ");
        assert!(joined.contains("setpts=PTS/2,transpose=1,crop=1080:1080,scale=-2:720:flags=lanczos"), "{joined}");
        assert!(joined.contains("-af atempo=2"));
        assert!(joined.find("-t 60.000").unwrap() < joined.find("-i ").unwrap());
        assert!((plan.duration - 30.0).abs() < 0.01);
    }

    #[test]
    fn audio_extraction_drops_video() {
        let tmp = std::env::temp_dir().join("vs_test_mp3.mp4");
        std::fs::write(&tmp, b"x").unwrap();
        let mut s = spec(tmp.to_str().unwrap());
        s.codec = "mp3".into();
        s.audio = "none".into();
        let joined = build_plan(&s, &sample(), Path::new("/tmp/p"), None).unwrap().passes[0].join(" ");
        assert!(joined.contains("-vn -c:a libmp3lame -b:a 192k -f mp3"));
        let silent = Probe { acodec: None, ..sample() };
        assert!(build_plan(&s, &silent, Path::new("/tmp/p"), None).is_err());
    }

    #[test]
    fn hardware_encoder_only_in_crf_mode() {
        let tmp = std::env::temp_dir().join("vs_test_hw.mp4");
        std::fs::write(&tmp, b"x").unwrap();
        let mut s = spec(tmp.to_str().unwrap());
        let crf = build_plan(&s, &sample(), Path::new("/tmp/p"), Some("h264_nvenc")).unwrap();
        assert!(crf.passes[0].join(" ").contains("-c:v h264_nvenc -rc vbr -cq 23"));
        s.mode = "size".into();
        let size = build_plan(&s, &sample(), Path::new("/tmp/p"), Some("h264_nvenc")).unwrap();
        assert!(size.passes[1].join(" ").contains("-c:v libx264"));
    }


    #[test]
    fn output_pointing_at_input_is_refused() {
        let dir = std::env::temp_dir().join(format!("vs-same-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("Big.mp4");
        std::fs::write(&input, b"x").unwrap();
        // O'sha faylning boshqa nomi: Unix'da hard link, Windows'da boshqa registr.
        #[cfg(unix)]
        let alias = {
            let alias = dir.join("alias.mp4");
            let _ = std::fs::remove_file(&alias);
            std::fs::hard_link(&input, &alias).unwrap();
            alias
        };
        #[cfg(not(unix))]
        let alias = dir.join("BIG.MP4");
        let mut s = spec(input.to_str().unwrap());
        for output in [input.clone(), alias] {
            s.output = output.to_string_lossy().into_owned();
            let err = build_plan(&s, &Probe::default(), &dir.join("pass"), None).err().unwrap();
            assert!(err.contains("bir xil"), "{err}");
        }
        s.output = dir.join("out.mp4").to_string_lossy().into_owned();
        let plan = build_plan(&s, &Probe::default(), &dir.join("pass"), None).unwrap();
        let args = &plan.passes[0];
        let guard = args.iter().position(|a| a == "-protocol_whitelist").unwrap();
        assert!(guard < args.iter().position(|a| a == "-i").unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn camera_stream_trim_reads_ahead_of_the_cut() {
        let file = std::env::temp_dir().join(format!("vs-preroll-{}.mp4", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        let mut s = spec(file.to_str().unwrap());
        (s.start, s.end, s.speed) = (600.0, 660.0, 2.0);
        let times = |format: &str| {
            let probe = Probe { duration: 1200.0, format: format.into(), ..Default::default() };
            let args = build_plan(&s, &probe, Path::new("pass"), None).unwrap().passes.remove(0);
            let input = args.iter().position(|a| a == "-i").unwrap();
            let at = |range: &[String], flag: &str| {
                range.iter().position(|a| a == flag).map(|i| range[i + 1].parse::<f64>().unwrap())
            };
            (at(&args[..input], "-ss"), at(&args[..input], "-t"), at(&args[input..], "-ss"), at(&args[input..], "-t"))
        };
        assert_eq!(times("mpeg"), (Some(590.0), Some(70.0), Some(5.0), Some(30.0)));
        assert_eq!(times("mov,mp4,m4a,3gp,3g2,mj2"), (Some(600.0), Some(60.0), None, None));
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn frames_are_dropped_before_they_are_scaled() {
        let file = std::env::temp_dir().join(format!("vs-order-{}.mp4", std::process::id()));
        std::fs::write(&file, b"x").unwrap();
        let mut s = spec(file.to_str().unwrap());
        (s.fps, s.resolution, s.rotate, s.speed) = ("1".into(), "720".into(), 90, 2.0);
        let args = build_plan(&s, &sample(), Path::new("pass"), None).unwrap().passes.remove(0);
        let filters = &args[args.iter().position(|a| a == "-vf").unwrap() + 1];
        assert!(filters.starts_with("setpts=PTS/2,fps=1,transpose=1,scale="), "{filters}");
        std::fs::remove_file(&file).unwrap();
    }

    /// `sh` skripti ffmpeg o'rnida: oxirgi argumentga yozadi, keyin berilgan buyruqni bajaradi.
    #[cfg(unix)]
    #[test]
    fn unfinished_output_never_replaces_or_litters() {
        let dir = std::env::temp_dir().join(format!("vs-part-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let output = dir.join("out.mp4");
        let attempt = |then: &str, cancel_on_progress: bool| {
            std::fs::write(&output, "old").unwrap();
            let script = dir.join("fake.sh");
            std::fs::write(&script, format!("for last; do :; done\nprintf new > \"$last\"\n{then}\n")).unwrap();
            let plan = Plan {
                passes: vec![vec![script.display().to_string(), output.display().to_string()]],
                duration: 10.0,
                output: output.clone(),
            };
            let cancel = AtomicBool::new(false);
            let result = run(Path::new("/bin/sh"), &plan, &cancel, |_| {
                cancel.store(cancel_on_progress, Ordering::SeqCst);
            });
            let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
            left.sort();
            assert_eq!(left, ["fake.sh", "out.mp4"], "chala fayl qoldi");
            (result.is_ok(), std::fs::read_to_string(&output).unwrap())
        };
        assert_eq!(attempt("exit 1", false), (false, "old".into()));
        assert_eq!(attempt("while :; do echo out_time_us=1000000; sleep 0.05; done", true), (false, "old".into()));
        assert_eq!(attempt("exit 0", false), (true, "new".into()));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
