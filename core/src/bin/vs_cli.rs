//! VideoShrink uchun kichik CLI: GUI'siz tekshirish va avtomatlashtirish uchun.
//!
//!   vs-cli probe <video>
//!   vs-cli run <spec.json>
//!   vs-cli join <natija> <spec.json>...

use ffmpeg_core::{build_plan, detect_hw, find_tool, join, probe, run_job, snap_start, Spec};
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn die(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(1);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("probe") => {
            let path = args.get(2).unwrap_or_else(|| die("foydalanish: vs-cli probe <video>"));
            let ffprobe = find_tool("ffprobe").unwrap_or_else(|| die("ffprobe topilmadi"));
            match probe(&ffprobe, Path::new(path)) {
                Ok(p) => println!("{}", serde_json::to_string_pretty(&p).unwrap()),
                Err(e) => die(&e),
            }
        }
        Some("run") => {
            let spec_path = args.get(2).unwrap_or_else(|| die("foydalanish: vs-cli run <spec.json>"));
            let mut spec = read_spec(spec_path);

            let ffmpeg = find_tool("ffmpeg").unwrap_or_else(|| die("ffmpeg topilmadi"));
            let ffprobe = find_tool("ffprobe").unwrap_or_else(|| die("ffprobe topilmadi"));
            let info = probe(&ffprobe, Path::new(&spec.input)).unwrap_or_else(|e| die(&e));

            let passlog = std::env::temp_dir().join(format!("vs-pass-{}", std::process::id()));
            let hw = if spec.hw {
                detect_hw(std::slice::from_ref(&ffmpeg), &spec.codec)
            } else {
                None
            };
            if let Some(h) = &hw {
                eprintln!("apparat kodlovchi: {}", h.name);
            }
            snap_start(&ffprobe, &mut spec, &info).unwrap_or_else(|e| die(&e));
            let plan = build_plan(&spec, &info, &passlog, hw.as_ref().map(|h| h.name.as_str()))
                .unwrap_or_else(|e| die(&e));

            let cancel = AtomicBool::new(false);
            report(run_job(&ffmpeg, &ffprobe, &spec, &plan, &cancel, |p| {
                println!("{}", serde_json::to_string(&p).unwrap());
            })
            .unwrap_or_else(|e| die(&e.to_string())));
        }
        Some("join") if args.len() > 4 => {
            let specs: Vec<Spec> = args[3..].iter().map(|p| read_spec(p)).collect();
            let ffmpeg = find_tool("ffmpeg").unwrap_or_else(|| die("ffmpeg topilmadi"));
            let ffprobe = find_tool("ffprobe").unwrap_or_else(|| die("ffprobe topilmadi"));
            let cancel = AtomicBool::new(false);
            report(join(&ffmpeg, &ffprobe, &specs, Path::new(&args[2]), &cancel, |p| {
                println!("{}", serde_json::to_string(&p).unwrap());
            })
            .unwrap_or_else(|e| die(&e.to_string())));
        }
        _ => die("foydalanish: vs-cli probe <video> | run <spec.json> | join <natija> <spec.json> <spec.json>..."),
    }
}

fn read_spec(path: &str) -> Spec {
    let data = std::fs::read_to_string(path).unwrap_or_else(|e| die(&format!("spec: {e}")));
    serde_json::from_str(&data).unwrap_or_else(|e| die(&format!("spec JSON: {e}")))
}

fn report(outputs: Vec<std::path::PathBuf>) {
    for output in outputs {
        let size = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
        println!(
            "{}",
            serde_json::json!({ "done": true, "output": output.to_string_lossy(), "size": size })
        );
    }
}
