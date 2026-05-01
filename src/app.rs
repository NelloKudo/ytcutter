use glib::clone;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GBox, Button, ContentFit, Entry, Label,
    Orientation, Picture, ScrolledWindow, Separator, Spinner, TextBuffer, TextView,
};
use std::cell::RefCell;
use std::process::Command;
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::trim_bar::{make_trim_bar, TrimState, BAR_HEIGHT};
use crate::utils::{
    append_log, apply_preview_css, find_dl_file, format_time, get_duration, tail, title_from_path,
};

const PREVIEW_HEIGHT: i32 = 220;

pub fn build_ui(app: &Application) {
    let downloaded_path: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let trim_state: Arc<Mutex<TrimState>> = Arc::new(Mutex::new(TrimState::new()));
    let output_dir: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    // the loaded video file (only set after a successful download)
    let media_state: Rc<RefCell<Option<gtk4::MediaFile>>> = Rc::new(RefCell::new(None));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("YT Cutter")
        .default_width(600)
        .default_height(560)
        .build();

    // main vertical layout
    let vbox = GBox::new(Orientation::Vertical, 10);
    vbox.set_margin_top(14);
    vbox.set_margin_bottom(14);
    vbox.set_margin_start(14);
    vbox.set_margin_end(14);

    // url input row
    let url_entry = Entry::builder().placeholder_text("YouTube URL").hexpand(true).build();
    let download_btn = Button::with_label("Download");
    let url_row = GBox::new(Orientation::Horizontal, 8);
    url_row.append(&url_entry);
    url_row.append(&download_btn);

    // status row with spinner
    let spinner = Spinner::new();
    let status_label = Label::new(Some("Enter a URL and click Download"));
    status_label.set_halign(gtk4::Align::Start);
    status_label.set_hexpand(true);
    let status_row = GBox::new(Orientation::Horizontal, 8);
    status_row.append(&spinner);
    status_row.append(&status_label);

    // video preview (driven by MediaFile paintable when loaded)
    let preview = Picture::new();
    preview.set_content_fit(ContentFit::Contain);
    preview.set_hexpand(true);
    preview.set_height_request(PREVIEW_HEIGHT);
    apply_preview_css(&preview);

    // trim bar
    let trim_bar = make_trim_bar(trim_state.clone(), Rc::clone(&media_state));
    trim_bar.set_hexpand(true);
    trim_bar.set_height_request(BAR_HEIGHT);
    trim_bar.set_sensitive(false);

    // playback controls - play/pause + mark in/out
    let play_btn = Button::with_label("▶  Play");
    let mark_in_btn = Button::with_label("Set In");
    let mark_out_btn = Button::with_label("Set Out");
    play_btn.set_sensitive(false);
    mark_in_btn.set_sensitive(false);
    mark_out_btn.set_sensitive(false);
    play_btn.set_tooltip_text(Some("Play or pause the video"));
    mark_in_btn.set_tooltip_text(Some("Set trim start to current playback position"));
    mark_out_btn.set_tooltip_text(Some("Set trim end to current playback position"));

    let playback_row = GBox::new(Orientation::Horizontal, 8);
    playback_row.append(&play_btn);
    playback_row.append(&mark_in_btn);
    playback_row.append(&mark_out_btn);

    // output filename entry + folder picker button
    let output_entry = Entry::builder().placeholder_text("output.mp4").hexpand(true).build();
    output_entry.set_text("output.mp4");

    let folder_btn = Button::from_icon_name("folder-symbolic");
    folder_btn.set_tooltip_text(Some("Set output folder (saves to current dir by default)"));

    let output_row = GBox::new(Orientation::Horizontal, 8);
    output_row.append(&Label::new(Some("Output:")));
    output_row.append(&output_entry);
    output_row.append(&folder_btn);

    let export_btn = Button::with_label("Export");
    export_btn.set_sensitive(false);

    // log area
    let log_buffer = TextBuffer::new(None);
    let log_view = TextView::builder()
        .buffer(&log_buffer)
        .editable(false)
        .monospace(true)
        .build();
    let scroll = ScrolledWindow::new();
    scroll.set_child(Some(&log_view));
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll.set_min_content_height(80);

    // build layout
    vbox.append(&url_row);
    vbox.append(&status_row);
    vbox.append(&Separator::new(Orientation::Horizontal));
    vbox.append(&preview);
    vbox.append(&trim_bar);
    vbox.append(&playback_row);
    vbox.append(&output_row);
    vbox.append(&export_btn);
    vbox.append(&Separator::new(Orientation::Horizontal));
    vbox.append(&scroll);
    window.set_child(Some(&vbox));

    // folder picker
    folder_btn.connect_clicked(clone!(
        #[strong] window,
        #[strong] output_dir,
        #[strong] folder_btn,
        move |_| {
            let dialog = gtk4::FileChooserDialog::new(
                Some("Choose output folder"),
                Some(&window),
                gtk4::FileChooserAction::SelectFolder,
                &[
                    ("Cancel", gtk4::ResponseType::Cancel),
                    ("Select", gtk4::ResponseType::Accept),
                ],
            );
            dialog.connect_response(clone!(
                #[strong] output_dir,
                #[strong] folder_btn,
                move |d, response| {
                    if response == gtk4::ResponseType::Accept {
                        if let Some(file) = d.file() {
                            if let Some(path) = file.path() {
                                let path_str = path.to_string_lossy().to_string();
                                folder_btn.set_tooltip_text(Some(&path_str));
                                *output_dir.lock().unwrap() = Some(path_str);
                            }
                        }
                    }
                    d.close();
                }
            ));
            dialog.present();
        }
    ));

    // play/pause toggle
    play_btn.connect_clicked(clone!(
        #[strong] media_state,
        move |btn| {
            let media_ref = media_state.borrow();
            if let Some(media) = media_ref.as_ref() {
                if media.is_playing() {
                    media.pause();
                    btn.set_label("▶  Play");
                } else {
                    media.play();
                    btn.set_label("⏸  Pause");
                }
            }
        }
    ));

    // mark trim start at current playback position
    mark_in_btn.connect_clicked(clone!(
        #[strong] media_state,
        #[strong] trim_state,
        #[strong] trim_bar,
        move |_| {
            let media_ref = media_state.borrow();
            if let Some(media) = media_ref.as_ref() {
                let dur_us = media.duration();
                if dur_us > 0 {
                    let pos = (media.timestamp() as f64 / dur_us as f64).clamp(0.0, 1.0);
                    let mut ts = trim_state.lock().unwrap();
                    ts.start = pos.min(ts.end - 0.005).max(0.0);
                    drop(ts);
                    trim_bar.queue_draw();
                }
            }
        }
    ));

    // mark trim end at current playback position
    mark_out_btn.connect_clicked(clone!(
        #[strong] media_state,
        #[strong] trim_state,
        #[strong] trim_bar,
        move |_| {
            let media_ref = media_state.borrow();
            if let Some(media) = media_ref.as_ref() {
                let dur_us = media.duration();
                if dur_us > 0 {
                    let pos = (media.timestamp() as f64 / dur_us as f64).clamp(0.0, 1.0);
                    let mut ts = trim_state.lock().unwrap();
                    ts.end = pos.max(ts.start + 0.005).min(1.0);
                    drop(ts);
                    trim_bar.queue_draw();
                }
            }
        }
    ));

    // update playhead position and play button label every ~80ms
    glib::timeout_add_local(Duration::from_millis(80), clone!(
        #[strong] media_state,
        #[strong] trim_state,
        #[strong] trim_bar,
        #[strong] play_btn,
        move || {
            let media_ref = media_state.borrow();
            if let Some(media) = media_ref.as_ref() {
                let dur_us = media.duration();
                if dur_us > 0 {
                    let pos = (media.timestamp() as f64 / dur_us as f64).clamp(0.0, 1.0);
                    trim_state.lock().unwrap().playback_pos = pos;
                    trim_bar.queue_draw();

                    // keep play button label in sync with actual state
                    if media.is_playing() {
                        play_btn.set_label("⏸  Pause");
                    } else {
                        play_btn.set_label("▶  Play");
                    }
                }
            }
            glib::ControlFlow::Continue
        }
    ));

    // download button
    download_btn.connect_clicked(clone!(
        #[strong] url_entry,
        #[strong] spinner,
        #[strong] status_label,
        #[strong] download_btn,
        #[strong] export_btn,
        #[strong] log_buffer,
        #[strong] downloaded_path,
        #[strong] trim_state,
        #[strong] trim_bar,
        #[strong] output_entry,
        #[strong] media_state,
        #[strong] play_btn,
        #[strong] mark_in_btn,
        #[strong] mark_out_btn,
        #[strong] preview,
        move |_| {
            let url = url_entry.text().to_string();
            if url.is_empty() {
                return;
            }

            // clear previous video and reset playback controls
            *media_state.borrow_mut() = None;
            let no_paintable: Option<&gtk4::gdk::Paintable> = None;
            preview.set_paintable(no_paintable);
            play_btn.set_sensitive(false);
            play_btn.set_label("▶  Play");
            mark_in_btn.set_sensitive(false);
            mark_out_btn.set_sensitive(false);

            // clean up leftover temp files from last run
            if let Ok(dir) = std::fs::read_dir("/tmp") {
                for entry in dir.filter_map(|e| e.ok()) {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with("ytcutter_") && name != "ytcutter_preview.jpg" {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }

            download_btn.set_sensitive(false);
            spinner.start();
            status_label.set_text("Downloading...");
            append_log(&log_buffer, &format!("yt-dlp {url}"));

            *trim_state.lock().unwrap() = TrimState::new();

            let (tx, rx) = mpsc::channel::<(bool, String, f64)>();

            std::thread::spawn(move || {
                let result = Command::new("yt-dlp")
                    .args([
                        "-o", "/tmp/ytcutter_%(title)s.%(ext)s",
                        "--no-playlist",
                        "-f", "bestvideo[ext=mp4]+bestaudio[ext=m4a]/best[ext=mp4]/best",
                        "--merge-output-format", "mp4",
                        &url,
                    ])
                    .output();

                let outcome = match result {
                    Ok(out) if out.status.success() => {
                        let path = find_dl_file().unwrap_or_default();
                        if path.is_empty() {
                            (false, "file not found after download".into(), 0.0)
                        } else {
                            let dur = get_duration(&path).unwrap_or(0.0);
                            (true, path, dur)
                        }
                    }
                    Ok(out) => {
                        let err = tail(&String::from_utf8_lossy(&out.stderr), 600);
                        (false, err, 0.0)
                    }
                    Err(e) => (false, e.to_string(), 0.0),
                };

                tx.send(outcome).ok();
            });

            // clone refs for the idle callback
            let sp = spinner.clone();
            let sl = status_label.clone();
            let db = download_btn.clone();
            let eb = export_btn.clone();
            let lb = log_buffer.clone();
            let dp = downloaded_path.clone();
            let ts = trim_state.clone();
            let tb = trim_bar.clone();
            let oe = output_entry.clone();
            let ms = Rc::clone(&media_state);
            let pv = preview.clone();
            let pb = play_btn.clone();
            let mi = mark_in_btn.clone();
            let mo = mark_out_btn.clone();

            glib::idle_add_local(move || {
                match rx.try_recv() {
                    Ok((success, msg, duration)) => {
                        sp.stop();
                        db.set_sensitive(true);

                        if success {
                            let title = title_from_path(&msg);
                            sl.set_text(&format!("Ready: {} ({})", title, format_time(duration)));
                            oe.set_text(&format!("{title}.mp4"));
                            eb.set_sensitive(true);
                            tb.set_sensitive(true);
                            *dp.lock().unwrap() = Some(msg.clone());
                            ts.lock().unwrap().duration = duration;
                            tb.queue_draw();
                            append_log(&lb, &format!("downloaded: {msg}  ({duration:.1}s)"));

                            // load the video into the preview picture
                            let gfile = gtk4::gio::File::for_path(&msg);
                            let media = gtk4::MediaFile::new();
                            media.set_file(Some(&gfile));
                            pv.set_paintable(Some(media.upcast_ref::<gtk4::gdk::Paintable>()));
                            *ms.borrow_mut() = Some(media);

                            pb.set_sensitive(true);
                            mi.set_sensitive(true);
                            mo.set_sensitive(true);
                        } else {
                            sl.set_text("Download failed, see log");
                            append_log(&lb, &format!("error: {msg}"));
                        }

                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(_) => glib::ControlFlow::Break,
                }
            });
        }
    ));

    // export button
    export_btn.connect_clicked(clone!(
        #[strong] output_entry,
        #[strong] spinner,
        #[strong] status_label,
        #[strong] export_btn,
        #[strong] log_buffer,
        #[strong] downloaded_path,
        #[strong] trim_state,
        #[strong] output_dir,
        move |_| {
            let input = match downloaded_path.lock().unwrap().clone() {
                Some(p) => p,
                None => return,
            };

            let (start_s, end_s, duration) = {
                let ts = trim_state.lock().unwrap();
                (ts.start * ts.duration, ts.end * ts.duration, ts.duration)
            };

            let filename = {
                let t = output_entry.text().to_string();
                if t.is_empty() { "output.mp4".into() } else { t }
            };

            // prepend output dir if one was chosen
            let out_path = match output_dir.lock().unwrap().clone() {
                Some(dir) => format!("{dir}/{filename}"),
                None => filename.clone(),
            };

            export_btn.set_sensitive(false);
            spinner.start();
            status_label.set_text("Exporting...");

            let mut args: Vec<String> = Vec::new();
            if start_s > 0.1 {
                args.extend(["-ss".into(), format!("{start_s:.3}")]);
            }
            args.extend(["-i".into(), input]);
            if end_s > 0.1 && end_s < duration - 0.1 {
                args.extend(["-t".into(), format!("{:.3}", end_s - start_s.max(0.0))]);
            }
            args.extend([
                "-y".into(),
                "-c:v".into(), "libx264".into(),
                "-crf".into(), "28".into(),
                "-preset".into(), "slow".into(),
                "-vf".into(), "scale=-2:720".into(),
                "-c:a".into(), "aac".into(),
                "-b:a".into(), "96k".into(),
                "-movflags".into(), "+faststart".into(),
                out_path.clone(),
            ]);

            append_log(&log_buffer, &format!("ffmpeg {}", args.join(" ")));

            let (tx, rx) = mpsc::channel::<(bool, String)>();
            std::thread::spawn(move || {
                let outcome = match Command::new("ffmpeg").args(&args).output() {
                    Ok(out) if out.status.success() => (true, out_path),
                    Ok(out) => (false, tail(&String::from_utf8_lossy(&out.stderr), 800)),
                    Err(e) => (false, e.to_string()),
                };
                tx.send(outcome).ok();
            });

            let sp = spinner.clone();
            let sl = status_label.clone();
            let eb = export_btn.clone();
            let lb = log_buffer.clone();

            glib::idle_add_local(move || {
                match rx.try_recv() {
                    Ok((success, msg)) => {
                        sp.stop();
                        eb.set_sensitive(true);
                        if success {
                            sl.set_text(&format!("Exported: {msg}"));
                            append_log(&lb, &format!("saved to: {msg}"));
                        } else {
                            sl.set_text("Export failed, see log");
                            append_log(&lb, &format!("ffmpeg error: {msg}"));
                        }
                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(_) => glib::ControlFlow::Break,
                }
            });
        }
    ));

    window.present();
}
