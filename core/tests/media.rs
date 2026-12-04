//! Haqiqiy ffmpeg bilan: qayta siqmasdan qirqish, bo'laklash, birlashtirish.
//! Binarlar `npm run prepare:ffmpeg` bilan tayyorlanadi; bo'lmasa testlar o'tkazib yuboriladi
//! (CI'da esa yiqiladi).

use ffmpeg_core::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

fn tools() -> Option<(PathBuf, PathBuf)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src-tauri/binaries");
    let tool = |name: &str| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let found = (tool("ffmpeg"), tool("ffprobe"));
    if found.0.is_file() && found.1.is_file() {
        return Some(found);
    }
    assert!(std::env::var_os("CI").is_none(), "CI'da ffmpeg binarlari bo'lishi shart");
    None
}

/// Har 2 soniyada kalit kadrli sinov videosi; nomida bo'sh joy, apostrof va `%` bor.
fn clip(ffmpeg: &Path, dir: &Path, name: &str, seconds: u32, size: &str) -> PathBuf {
    let path = dir.join(name);
    let ok = Command::new(ffmpeg)
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc2=s={size}:r=25"))
        .args(["-f", "lavfi", "-i", "sine=f=440:r=48000", "-t"])
        .arg(seconds.to_string())
        .args(["-c:v", "libx264", "-preset", "ultrafast", "-b:v", "2M", "-g", "50", "-keyint_min", "50"])
        .args(["-sc_threshold", "0", "-c:a", "aac", "-b:a", "96k"])
        .arg(&path)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    path
}

fn workdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vs-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn copy_spec(input: &Path, output: &Path, start: f64, end: f64) -> Spec {
    Spec {
        input: input.to_string_lossy().into_owned(),
        output: output.to_string_lossy().into_owned(),
        mode: "copy".into(),
        start,
        end,
        ..Default::default()
    }
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn lossless_cut_starts_on_the_previous_keyframe() {
    let Some((ffmpeg, ffprobe)) = tools() else { return };
    let dir = workdir("cut");
    let source = clip(&ffmpeg, &dir, "a.mp4", 12, "640x360");
    // MPEG-TS: vaqt shkalasi noldan boshlanmaydi
    let ts = dir.join("b.ts");
    assert!(Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(&source)
        .args(["-c", "copy"]).arg(&ts).status().unwrap().success());
    for input in [&source, &ts] {
        let info = probe(&ffprobe, input).unwrap();
        let mut spec = copy_spec(input, &dir.join("out.mp4"), 5.0, 9.0);
        snap_start(&ffprobe, &mut spec, &info).unwrap();
        assert!((spec.start - 4.0).abs() < 0.05, "{input:?}: {}", spec.start);
        let plan = build_plan(&spec, &info, &dir.join("log"), None).unwrap();
        run(&ffmpeg, &plan, &AtomicBool::new(false), |_| {}).unwrap();
        let out = probe(&ffprobe, &plan.output).unwrap();
        assert_eq!(out.vcodec, "h264");
        // 4.0 dan 9.0 gacha: boshida bir kalit kadr oralig'i ham ortiqcha, ham kam emas
        assert!((out.duration - 5.0).abs() < 0.3, "{input:?}: {}", out.duration);
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn split_parts_fit_the_limit_and_keep_every_frame() {
    let Some((ffmpeg, ffprobe)) = tools() else { return };
    let dir = workdir("split");
    let source = clip(&ffmpeg, &dir, "100% o'quv.mp4", 16, "640x360");
    let total = probe(&ffprobe, &source).unwrap().duration;
    let parts = split(&ffmpeg, &ffprobe, &source, 1.5, &AtomicBool::new(false)).unwrap();
    assert!(parts.len() >= 2, "{parts:?}");
    let mut seconds = 0.0;
    for part in &parts {
        assert!(part.metadata().unwrap().len() <= 3 * 512 * 1024, "{part:?}");
        seconds += probe(&ffprobe, part).unwrap().duration;
    }
    assert!((seconds - total).abs() < 0.5, "{seconds} != {total}");
    // asl fayl o'chgan, vaqtinchalik fayl qolmagan
    assert_eq!(files(&dir).len(), parts.len(), "{:?}", files(&dir));
    assert!(files(&dir)[0].contains("-qism-1"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn join_concatenates_matching_videos_and_refuses_others() {
    let Some((ffmpeg, ffprobe)) = tools() else { return };
    let dir = workdir("join");
    let a = clip(&ffmpeg, &dir, "o'qituvchi 1.mp4", 6, "640x360");
    let b = clip(&ffmpeg, &dir, "o'qituvchi 2.mp4", 4, "640x360");
    let c = clip(&ffmpeg, &dir, "kichik.mp4", 2, "320x180");
    let output = dir.join("birga.mp4");
    let cancel = AtomicBool::new(false);
    let specs = [copy_spec(&a, &output, 0.0, 0.0), copy_spec(&b, &output, 0.0, 0.0)];
    let made = join(&ffmpeg, &ffprobe, &specs, &output, &cancel, |_| {}).unwrap();
    assert_eq!(made, vec![output.clone()]);
    let out = probe(&ffprobe, &output).unwrap();
    assert!((out.duration - 10.0).abs() < 0.3, "{}", out.duration);

    let bad = [copy_spec(&a, &output, 0.0, 0.0), copy_spec(&c, &output, 0.0, 0.0)];
    let refused = join(&ffmpeg, &ffprobe, &bad, &dir.join("x.mp4"), &cancel, |_| {}).unwrap_err();
    assert!(refused.to_string().contains("o'lchami"), "{refused}");
    assert_eq!(files(&dir).len(), 4, "{:?}", files(&dir));
    let _ = std::fs::remove_dir_all(dir);
}
