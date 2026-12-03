//! VideoShrink uchun kichik CLI: GUI'siz tekshirish va avtomatlashtirish uchun.
//!
//!   vs-cli probe <video>
//!   vs-cli run <spec.json>

use ffmpeg_core::{build_plan, detect_hw, find_tool, probe, run, Spec};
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
            let data = std::fs::read_to_string(spec_path).unwrap_or_else(|e| die(&format!("spec: {e}")));
            let spec: Spec = serde_json::from_str(&data).unwrap_or_else(|e| die(&format!("spec JSON: {e}")));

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
            let plan = build_plan(&spec, &info, &passlog, hw.as_ref().map(|h| h.name.as_str()))
                .unwrap_or_else(|e| die(&e));

            let cancel = AtomicBool::new(false);
            let result = run(&ffmpeg, &plan, &cancel, |p| {
                println!("{}", serde_json::to_string(&p).unwrap());
            });

            match result {
                Ok(()) => {
                    let size = std::fs::metadata(&plan.output).map(|m| m.len()).unwrap_or(0);
                    println!(
                        "{}",
                        serde_json::json!({
                            "done": true,
                            "output": plan.output.to_string_lossy(),
                            "size": size,
                        })
                    );
                }
                Err(e) => die(&e.to_string()),
            }
        }
        _ => die("foydalanish: vs-cli probe <video> | run <spec.json>"),
    }
}
