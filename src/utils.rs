use gtk4::prelude::*;
use gtk4::TextBuffer;
use std::process::Command;

pub fn format_time(secs: f64) -> String {
    let total = secs as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

pub fn get_duration(path: &str) -> Option<f64> {
    let out = Command::new("ffprobe")
        .args([
            "-v", "error",
            "-show_entries", "format=duration",
            "-of", "csv=p=0",
            path,
        ])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok()
}

// find whatever ytcutter downloaded to /tmp
pub fn find_dl_file() -> Option<String> {
    let entries = std::fs::read_dir("/tmp/").ok()?;
    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("ytcutter_") {
            let ext = name.rsplit('.').next().unwrap_or("");
            if matches!(ext, "mp4" | "mkv" | "webm") {
                return Some(entry.path().to_string_lossy().to_string());
            }
        }
    }
    None
}

// pull the video title out of a temp path like /tmp/ytcutter_My Video.mp4
pub fn title_from_path(path: &str) -> String {
    let filename = path.split('/').last().unwrap_or("output");
    let name = filename.strip_prefix("ytcutter_").unwrap_or(filename);
    let name = match name.rfind('.') {
        Some(i) => &name[..i],
        None => name,
    };
    name.to_string()
}

pub fn append_log(buffer: &TextBuffer, text: &str) {
    let mut end = buffer.end_iter();
    buffer.insert(&mut end, &format!("{text}\n"));
}

pub fn tail(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        s[s.len() - max..].to_string()
    }
}

pub fn apply_preview_css(widget: &impl IsA<gtk4::Widget>) {
    let css = gtk4::CssProvider::new();
    css.load_from_data("picture { background-color: #111; border-radius: 4px; }");
    widget
        .style_context()
        .add_provider(&css, gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION);
}
