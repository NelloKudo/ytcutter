use std::process::Command;
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

// shared state for sending preview requests to the worker thread
pub type PreviewReq = Arc<(Mutex<Option<(f64, String)>>, Condvar)>;

pub fn spawn_preview_worker(req: PreviewReq) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel::<Vec<u8>>();

    std::thread::spawn(move || loop {
        // block until someone requests a frame
        let (timestamp, file) = {
            let (lock, cvar) = &*req;
            let mut guard = lock.lock().unwrap();
            loop {
                if let Some(r) = guard.take() {
                    break r;
                }
                guard = cvar.wait(guard).unwrap();
            }
        };

        // small delay so we don't spam ffmpeg while scrubbing
        std::thread::sleep(Duration::from_millis(80));

        // skip if a newer request came in while we were sleeping
        {
            let (lock, _) = &*req;
            if lock.lock().unwrap().is_some() {
                continue;
            }
        }

        let tmp = "/tmp/ytcutter_preview.jpg";
        let ok = Command::new("ffmpeg")
            .args([
                "-y",
                "-ss", &format!("{timestamp:.3}"),
                "-i", &file,
                "-vf", "scale=640:-2",
                "-vframes", "1",
                "-f", "image2",
                tmp,
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

        if ok {
            if let Ok(data) = std::fs::read(tmp) {
                tx.send(data).ok();
            }
        }
    });

    rx
}

pub fn request_preview(req: &PreviewReq, ts: f64, file: &str) {
    let (lock, cvar) = &**req;
    *lock.lock().unwrap() = Some((ts, file.to_string()));
    cvar.notify_one();
}
