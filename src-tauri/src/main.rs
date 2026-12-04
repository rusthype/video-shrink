#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! VideoShrink — Tauri qobig'i.
//!
//! Butun ffmpeg logikasi `ffmpeg-core` krate'ida. Bu yerda faqat:
//! - komandalar (probe / start / cancel)
//! - progress hodisalarini UI'ga uzatish
//! - oynani ochish

use ffmpeg_core as ffc;
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

#[derive(Default)]
struct AppState {
    cancel_flags: Mutex<HashMap<u64, Arc<AtomicBool>>>,
    next_id: AtomicU64,
    frame_id: AtomicU64,
    /// Kodek -> topilgan apparat kodlovchi (sinov bir marta o'tkaziladi)
    hw: Mutex<HashMap<String, Option<ffc::HwEncoder>>>,
}

// ---------------------------------------------------------------------------
// Yordamchilar
// ---------------------------------------------------------------------------

fn require_tool(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    let mut extra: Vec<PathBuf> = Vec::new();
    if let Ok(resources) = app.path().resource_dir() {
        extra.push(resources.join("binaries"));
        extra.push(resources.join("bin"));
    }
    if let Some(path) = ffc::find_tool_in(name, &extra) {
        return Ok(path);
    }
    Err(format!(
        "{name} topilmadi. Ilova bilan birga kelgan `binaries/` papkasi yo'q yoki ffmpeg o'rnatilmagan."
    ))
}

// ---------------------------------------------------------------------------
// Komandalar
// ---------------------------------------------------------------------------

/// Webview'dan faqat to'liq fayl yo'li qabul qilinadi (URL yoki nisbiy yo'l emas).
fn local_path(path: &str) -> Result<&Path, String> {
    let p = Path::new(path);
    if p.is_absolute() {
        Ok(p)
    } else {
        Err("Fayl yo'li to'liq bo'lishi kerak".into())
    }
}

/// Kichik rasmlar ilovaning o'z kesh papkasida (umumiy /tmp emas).
fn thumb_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_cache_dir()
        .map(|d| d.join("thumbs"))
        .map_err(|e| format!("Papka yaratilmadi: {e}"))
}

/// Oldingi ishga tushirishdan qolgan rasmlarni o'chirib, papkani faqat egasiga ochiq qilib yaratadi.
fn prepare_thumb_dir(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let dir = thumb_dir(app)?;
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    }
    app.asset_protocol_scope().allow_directory(&dir, false)?;
    Ok(())
}

/// ffmpeg va ffprobe holati (UI yuqorisidagi indikator uchun).
#[tauri::command]
fn ffmpeg_info(app: AppHandle) -> Result<serde_json::Value, String> {
    let ffmpeg = require_tool(&app, "ffmpeg")?;
    let ffprobe = require_tool(&app, "ffprobe")?;
    Ok(json!({
        "version": ffc::tool_version(&ffmpeg),
        "ffmpegPath": ffmpeg.to_string_lossy(),
        "ffprobePath": ffprobe.to_string_lossy(),
    }))
}

/// Ishlaydigan apparat kodlovchini topadi. Ilova ichidagi ffmpeg'da u bo'lmasa
/// (Linux'da drayverga mos kelmasa), tizimdagi ffmpeg ham sinab ko'riladi.
fn hw_encoder(app: &AppHandle, state: &AppState, codec: &str) -> Option<ffc::HwEncoder> {
    let mut cache = state.hw.lock().ok()?;
    cache
        .entry(codec.to_string())
        .or_insert_with(|| {
            let mut tools: Vec<PathBuf> = require_tool(app, "ffmpeg").into_iter().collect();
            // Tizim ffmpeg'i faqat Linux'da kerak (ichki binarda VAAPI yo'q).
            if let Some(system) = ffc::find_tool("ffmpeg").filter(|_| cfg!(target_os = "linux")) {
                if !tools.contains(&system) {
                    tools.push(system);
                }
            }
            ffc::detect_hw(&tools, codec)
        })
        .clone()
}

/// UI uchun: har bir kodekka mos GPU kodlovchi nomi (yoki null).
#[tauri::command]
async fn hw_info(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<serde_json::Value, String> {
    let name = |codec| hw_encoder(&app, &state, codec).map(|h| h.name);
    Ok(json!({ "h264": name("h264"), "h265": name("h265") }))
}

/// Navbat rasmi yoki (`large`) preview kadrini yasab, fayl yo'lini qaytaradi.
#[tauri::command]
async fn thumbnail(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    path: String,
    at: f64,
    format: String,
    large: bool,
) -> Result<String, String> {
    let ffmpeg = require_tool(&app, "ffmpeg")?;
    let dir = thumb_dir(&app)?;
    let name = |kind: &str, id: u64| dir.join(format!("{}-{kind}{id}.jpg", std::process::id()));
    let out = if large {
        // Preview kadrlari juda ko'p bo'ladi: faqat oxirgi bir nechtasi saqlanadi.
        let id = state.frame_id.fetch_add(1, Ordering::SeqCst) + 4;
        let _ = std::fs::remove_file(name("f", id - 4));
        name("f", id)
    } else {
        name("t", state.next_id.fetch_add(1, Ordering::SeqCst) + 1)
    };
    ffc::thumbnail(&ffmpeg, local_path(&path)?, at, &format, large, &out)?;
    Ok(out.to_string_lossy().into_owned())
}

/// Video haqida ma'lumot oladi.
#[tauri::command]
async fn probe_video(app: AppHandle, path: String) -> Result<ffc::Probe, String> {
    let ffprobe = require_tool(&app, "ffprobe")?;
    let file = local_path(&path)?;
    let info = ffc::probe(&ffprobe, file)?;
    // Preview uchun webview'ga faqat shu video ochiladi (butun disk emas).
    app.asset_protocol_scope()
        .allow_file(file)
        .map_err(|e| format!("Faylni o'qib bo'lmadi: {e}"))?;
    Ok(info)
}

/// Chiqish fayli uchun bo'sh nom taklif qiladi.
#[tauri::command]
fn suggest_output(path: String, codec: String, mode: String, vcodec: String, joined: bool) -> String {
    let ext = ffc::output_ext(&mode, &codec, &vcodec);
    let suffix = if joined {
        "birlashgan"
    } else if mode == "copy" && codec != "mp3" && codec != "m4a" {
        "qirqilgan"
    } else {
        "siqilgan"
    };
    ffc::suggest_named(Path::new(&path), suffix, ext)
        .to_string_lossy()
        .into_owned()
}

/// Ishni alohida oqimda bajaradi, jarayon va natija hodisalar orqali UI'ga boradi.
/// Darhol `jobId` qaytaradi.
fn spawn_job<F>(app: AppHandle, state: Arc<AppState>, work: F) -> u64
where
    F: FnOnce(&AtomicBool, &mut dyn FnMut(ffc::Progress)) -> Result<Vec<PathBuf>, ffc::RunError>
        + Send
        + 'static,
{
    let id = state.next_id.fetch_add(1, Ordering::SeqCst) + 1;
    let flag = Arc::new(AtomicBool::new(false));
    if let Ok(mut flags) = state.cancel_flags.lock() {
        flags.insert(id, Arc::clone(&flag));
    }

    std::thread::spawn(move || {
        let mut last_emit = Instant::now() - Duration::from_secs(1);
        let result = work(&flag, &mut |p| {
            if last_emit.elapsed() >= Duration::from_millis(120) {
                last_emit = Instant::now();
                let _ = app.emit(
                    "job-progress",
                    json!({
                        "id": id,
                        "percent": p.percent,
                        "pass": p.pass,
                        "passCount": p.pass_count,
                        "outTime": p.out_time,
                        "speed": p.speed,
                    }),
                );
            }
        });

        // Avval ro'yxatdan chiqariladi: ilova yopilayotganda `stop_jobs` shuni kutadi.
        if let Ok(mut flags) = state.cancel_flags.lock() {
            flags.remove(&id);
        }

        match result {
            Ok(outputs) => {
                let size: u64 = outputs
                    .iter()
                    .filter_map(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len())
                    .sum();
                let first = outputs.first().map(|p| p.to_string_lossy().into_owned());
                let _ = app.emit(
                    "job-done",
                    json!({ "id": id, "output": first, "size": size, "parts": outputs.len() }),
                );
            }
            Err(ffc::RunError::Cancelled) => {
                let _ = app.emit("job-cancelled", json!({ "id": id }));
            }
            Err(ffc::RunError::Failed(message)) => {
                let _ = app.emit("job-error", json!({ "id": id, "message": message }));
            }
        }
    });

    id
}

/// Ilova yopilayotganda: ffmpeg fonda ishlab qolmasin, chala fayl qolmasin.
fn stop_jobs(state: &AppState) {
    if let Ok(flags) = state.cancel_flags.lock() {
        for flag in flags.values() {
            flag.store(true, Ordering::SeqCst);
        }
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && state.cancel_flags.lock().is_ok_and(|f| !f.is_empty()) {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Bitta video ustidagi ish: siqish yoki qayta siqmasdan qirqish (+ bo'laklash).
#[tauri::command]
async fn start_job(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mut spec: ffc::Spec,
) -> Result<u64, String> {
    let ffmpeg = require_tool(&app, "ffmpeg")?;
    let ffprobe = require_tool(&app, "ffprobe")?;

    local_path(&spec.output)?;
    let info = ffc::probe(&ffprobe, local_path(&spec.input)?)?;
    ffc::snap_start(&ffprobe, &mut spec, &info)?;
    let passlog = std::env::temp_dir().join(format!(
        "vs-pass-{}-{}",
        std::process::id(),
        state.next_id.load(Ordering::SeqCst)
    ));
    let hw = if spec.hw && spec.mode == "crf" {
        hw_encoder(&app, &state, &spec.codec)
    } else {
        None
    };
    let plan = ffc::build_plan(&spec, &info, &passlog, hw.as_ref().map(|h| h.name.as_str()))?;
    let ffmpeg = hw.map_or(ffmpeg, |h| h.ffmpeg);

    Ok(spawn_job(app, Arc::clone(&state), move |cancel, progress| {
        ffc::run_job(&ffmpeg, &ffprobe, &spec, &plan, cancel, progress)
    }))
}

/// Navbatdagi videolarni berilgan tartibda bitta faylga ulaydi.
#[tauri::command]
async fn start_join(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    specs: Vec<ffc::Spec>,
    output: String,
) -> Result<u64, String> {
    let ffmpeg = require_tool(&app, "ffmpeg")?;
    let ffprobe = require_tool(&app, "ffprobe")?;
    local_path(&output)?;
    for spec in &specs {
        local_path(&spec.input)?;
    }
    Ok(spawn_job(app, Arc::clone(&state), move |cancel, progress| {
        ffc::join(&ffmpeg, &ffprobe, &specs, Path::new(&output), cancel, progress)
    }))
}

/// Jarayonni bekor qiladi.
#[tauri::command]
fn cancel_job(state: State<'_, Arc<AppState>>, id: u64) {
    if let Ok(flags) = state.cancel_flags.lock() {
        if let Some(flag) = flags.get(&id) {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

// ---------------------------------------------------------------------------
// Yangilanishlar
// ---------------------------------------------------------------------------

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateInfo {
    version: String,
    current_version: String,
    notes: Option<String>,
    date: Option<String>,
}

/// Yangi versiya bor-yo'qligini tekshiradi. Xato bo'lsa (masalan, endpoint
/// hali sozlanmagan) `Err` qaytaradi — UI buni jim o'tkazib yuboradi.
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app.updater().map_err(|e| format!("updater: {e}"))?;
    match updater.check().await {
        Ok(Some(update)) => Ok(Some(UpdateInfo {
            version: update.version,
            current_version: update.current_version,
            notes: update.body,
            date: update.date.map(|d| d.to_string()),
        })),
        Ok(None) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// Yangilanishni yuklab o'rnatadi va ilovani qayta ishga tushiradi.
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    let updater = app.updater().map_err(|e| format!("updater: {e}"))?;
    let update = updater
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Yangilanish topilmadi".to_string())?;

    let handle = app.clone();
    let mut downloaded: u64 = 0;
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = handle.emit(
                    "update-progress",
                    json!({ "downloaded": downloaded, "total": total }),
                );
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;

    app.restart();
}

// ---------------------------------------------------------------------------
// Kirish nuqtasi
// ---------------------------------------------------------------------------

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Arc::new(AppState::default()))
        .setup(|app| prepare_thumb_dir(app.handle()))
        .invoke_handler(tauri::generate_handler![
            ffmpeg_info,
            hw_info,
            thumbnail,
            probe_video,
            suggest_output,
            start_job,
            start_join,
            cancel_job,
            check_update,
            install_update
        ])
        .build(tauri::generate_context!())
        .expect("VideoShrink ishga tushmadi")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                stop_jobs(&app.state::<Arc<AppState>>());
            }
        });
}
