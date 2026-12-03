#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! VideoShrink — Tauri qobig'i.
//!
//! Butun ffmpeg logikasi `ffmpeg-core` krate'ida. Bu yerda faqat:
//! - komandalar (probe / start / cancel / reveal)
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
/// (Linux static build), tizimdagi ffmpeg ham sinab ko'riladi.
fn hw_encoder(app: &AppHandle, state: &AppState, codec: &str) -> Option<ffc::HwEncoder> {
    let mut cache = state.hw.lock().ok()?;
    cache
        .entry(codec.to_string())
        .or_insert_with(|| {
            let mut tools: Vec<PathBuf> = require_tool(app, "ffmpeg").into_iter().collect();
            if let Some(system) = ffc::find_tool("ffmpeg") {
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

/// Navbat uchun kichik rasm yasab, vaqtinchalik fayl yo'lini qaytaradi.
// ponytail: fayllar tizim temp papkasida qoladi (har biri ~10 KB), OS tozalaydi.
#[tauri::command]
async fn thumbnail(app: AppHandle, state: State<'_, Arc<AppState>>, path: String, at: f64) -> Result<String, String> {
    let ffmpeg = require_tool(&app, "ffmpeg")?;
    let id = state.next_id.fetch_add(1, Ordering::SeqCst) + 1;
    let out = std::env::temp_dir().join(format!("vs-thumb-{}-{id}.jpg", std::process::id()));
    ffc::thumbnail(&ffmpeg, Path::new(&path), at, &out)?;
    Ok(out.to_string_lossy().into_owned())
}

/// Video haqida ma'lumot oladi.
#[tauri::command]
async fn probe_video(app: AppHandle, path: String) -> Result<ffc::Probe, String> {
    let ffprobe = require_tool(&app, "ffprobe")?;
    ffc::probe(&ffprobe, Path::new(&path))
}

/// Chiqish fayli uchun bo'sh nom taklif qiladi.
#[tauri::command]
fn suggest_output(path: String, codec: String) -> Result<String, String> {
    let ext = ffc::default_ext(&codec);
    Ok(ffc::suggest_output_path(Path::new(&path), ext)
        .to_string_lossy()
        .into_owned())
}

/// Siqishni boshlaydi. Darhol `jobId` qaytaradi, natija hodisalar orqali keladi.
#[tauri::command]
async fn start_job(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    spec: ffc::Spec,
) -> Result<u64, String> {
    let ffmpeg = require_tool(&app, "ffmpeg")?;
    let ffprobe = require_tool(&app, "ffprobe")?;

    let info = ffc::probe(&ffprobe, Path::new(&spec.input))?;
    let id = state.next_id.fetch_add(1, Ordering::SeqCst) + 1;
    let passlog = std::env::temp_dir().join(format!("vs-pass-{}-{}", std::process::id(), id));
    let hw = if spec.hw && spec.mode != "size" {
        hw_encoder(&app, &state, &spec.codec)
    } else {
        None
    };
    let plan = ffc::build_plan(&spec, &info, &passlog, hw.as_ref().map(|h| h.name.as_str()))?;
    let ffmpeg = hw.map_or(ffmpeg, |h| h.ffmpeg);

    let flag = Arc::new(AtomicBool::new(false));
    if let Ok(mut flags) = state.cancel_flags.lock() {
        flags.insert(id, Arc::clone(&flag));
    }

    let app_handle = app.clone();
    let shared = Arc::clone(&state);
    let output = plan.output.clone();

    std::thread::spawn(move || {
        let mut last_emit = Instant::now() - Duration::from_secs(1);

        let result = ffc::run(&ffmpeg, &plan, &flag, |p| {
            if last_emit.elapsed() >= Duration::from_millis(120) {
                last_emit = Instant::now();
                let _ = app_handle.emit(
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

        match result {
            Ok(()) => {
                let size = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
                let _ = app_handle.emit(
                    "job-done",
                    json!({
                        "id": id,
                        "output": output.to_string_lossy(),
                        "size": size,
                    }),
                );
            }
            Err(ffc::RunError::Cancelled) => {
                let _ = app_handle.emit("job-cancelled", json!({ "id": id }));
            }
            Err(ffc::RunError::Failed(message)) => {
                let _ = app_handle.emit("job-error", json!({ "id": id, "message": message }));
            }
        }

        if let Ok(mut flags) = shared.cancel_flags.lock() {
            flags.remove(&id);
        }
    });

    Ok(id)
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

/// Fayl joylashgan papkani ochadi.
#[tauri::command]
fn reveal(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    let target = if p.is_dir() {
        p.clone()
    } else {
        p.parent().map(|x| x.to_path_buf()).unwrap_or_else(|| p.clone())
    };

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Kirish nuqtasi
// ---------------------------------------------------------------------------

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Arc::new(AppState::default()))
        .invoke_handler(tauri::generate_handler![
            ffmpeg_info,
            hw_info,
            thumbnail,
            probe_video,
            suggest_output,
            start_job,
            cancel_job,
            reveal,
            check_update,
            install_update
        ])
        .run(tauri::generate_context!())
        .expect("VideoShrink ishga tushmadi");
}
