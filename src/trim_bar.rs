use glib::clone;
use gtk4::prelude::*;
use gtk4::DrawingArea;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use crate::utils::format_time;

pub const HANDLE_R: f64 = 9.0;
pub const TRACK_H: f64 = 6.0;
pub const BAR_MID_Y: f64 = 22.0;
pub const BAR_HEIGHT: i32 = 52;

#[derive(Clone, Copy, PartialEq)]
pub enum DragHandle {
    Start,
    End,
}

pub struct TrimState {
    pub start: f64,
    pub end: f64,
    pub duration: f64,
    pub dragging: Option<DragHandle>,
    pub playback_pos: f64,
}

impl TrimState {
    pub fn new() -> Self {
        Self {
            start: 0.0,
            end: 1.0,
            duration: 0.0,
            dragging: None,
            playback_pos: 0.0,
        }
    }
}

pub fn make_trim_bar(
    state: Arc<Mutex<TrimState>>,
    media_state: Rc<RefCell<Option<gtk4::MediaFile>>>,
) -> DrawingArea {
    let da = DrawingArea::new();

    da.set_draw_func(clone!(
        #[strong] state,
        move |area, cr, w, _h| {
            let ts = state.lock().unwrap();
            draw_trim_bar(cr, w as f64, &ts, area.is_sensitive());
        }
    ));

    // click to grab a handle
    let gesture = gtk4::GestureClick::new();
    gesture.connect_pressed(clone!(
        #[strong] state,
        #[strong] da,
        move |_g, _n, x, _y| {
            let mut ts = state.lock().unwrap();
            if ts.duration == 0.0 {
                return;
            }
            let (sx, ex) = handle_xs(da.width() as f64, ts.start, ts.end);
            let dist_start = (x - sx).abs();
            let dist_end = (x - ex).abs();
            let closest = dist_start.min(dist_end);
            if closest <= HANDLE_R * 2.5 {
                if dist_start <= dist_end {
                    ts.dragging = Some(DragHandle::Start);
                } else {
                    ts.dragging = Some(DragHandle::End);
                }
            }
        }
    ));
    gesture.connect_released(clone!(
        #[strong] state,
        move |_, _, _, _| {
            state.lock().unwrap().dragging = None;
        }
    ));
    da.add_controller(gesture);

    // drag handles + seek video preview
    let motion = gtk4::EventControllerMotion::new();
    motion.connect_motion(clone!(
        #[strong] state,
        #[strong] da,
        #[strong] media_state,
        move |_, x, _y| {
            let mut ts = state.lock().unwrap();
            if ts.dragging.is_none() || ts.duration == 0.0 {
                return;
            }

            let track_w = (da.width() as f64 - 2.0 * HANDLE_R).max(1.0);
            let pos = ((x - HANDLE_R) / track_w).clamp(0.0, 1.0);

            let seek_secs = match ts.dragging.unwrap() {
                DragHandle::Start => {
                    ts.start = pos.min(ts.end - 0.005);
                    ts.start * ts.duration
                }
                DragHandle::End => {
                    ts.end = pos.max(ts.start + 0.005);
                    ts.end * ts.duration
                }
            };

            drop(ts);
            da.queue_draw();

            // seek the loaded video to show a frame at this position
            let media_ref = media_state.borrow();
            if let Some(media) = media_ref.as_ref() {
                let dur_us = media.duration();
                if dur_us > 0 {
                    let seek_us = (seek_secs * 1_000_000.0) as i64;
                    media.seek(seek_us);
                }
            }
        }
    ));
    da.add_controller(motion);

    da
}

fn handle_xs(width: f64, start: f64, end: f64) -> (f64, f64) {
    let track_w = (width - 2.0 * HANDLE_R).max(0.0);
    let sx = HANDLE_R + start * track_w;
    let ex = HANDLE_R + end * track_w;
    (sx, ex)
}

fn draw_trim_bar(cr: &cairo::Context, w: f64, ts: &TrimState, enabled: bool) {
    let (sx, ex) = handle_xs(w, ts.start, ts.end);
    let track_x = HANDLE_R;
    let track_w = (w - 2.0 * HANDLE_R).max(0.0);
    let alpha = if enabled { 1.0_f64 } else { 0.4 };

    // gray background track
    cr.set_source_rgba(0.3, 0.3, 0.3, alpha);
    round_rect(cr, track_x, BAR_MID_Y - TRACK_H / 2.0, track_w, TRACK_H, TRACK_H / 2.0);
    let _ = cr.fill();

    // blue selected region
    if enabled && ex > sx {
        cr.set_source_rgba(0.22, 0.53, 1.0, alpha);
        round_rect(cr, sx, BAR_MID_Y - TRACK_H / 2.0, ex - sx, TRACK_H, TRACK_H / 2.0);
        let _ = cr.fill();
    }

    // yellow playhead line (drawn before handles so handles go on top)
    if enabled && ts.duration > 0.0 {
        let px = HANDLE_R + ts.playback_pos * track_w;
        cr.set_source_rgba(1.0, 0.85, 0.0, 0.9);
        cr.set_line_width(2.0);
        let _ = cr.move_to(px, BAR_MID_Y - TRACK_H - 3.0);
        let _ = cr.line_to(px, BAR_MID_Y + TRACK_H + 3.0);
        let _ = cr.stroke();
    }

    // start and end handles
    for x in [sx, ex] {
        // drop shadow
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.25 * alpha);
        cr.arc(x, BAR_MID_Y + 1.0, HANDLE_R, 0.0, std::f64::consts::TAU);
        let _ = cr.fill();

        // white circle
        cr.set_source_rgba(1.0, 1.0, 1.0, alpha);
        cr.arc(x, BAR_MID_Y, HANDLE_R, 0.0, std::f64::consts::TAU);
        let _ = cr.fill_preserve();

        // blue border
        cr.set_source_rgba(0.22, 0.53, 1.0, alpha);
        cr.set_line_width(2.0);
        let _ = cr.stroke();
    }

    cr.set_font_size(11.0);
    let label_y = BAR_MID_Y + HANDLE_R + 14.0;

    if enabled && ts.duration > 0.0 {
        let start_lbl = format_time(ts.start * ts.duration);
        let end_lbl = format_time(ts.end * ts.duration);
        let dur_lbl = format!("/ {}", format_time(ts.duration));

        cr.set_source_rgba(0.9, 0.9, 0.9, 1.0);

        let _ = cr.move_to(sx.max(0.0), label_y);
        let _ = cr.show_text(&start_lbl);

        if let Ok(ext) = cr.text_extents(&end_lbl) {
            let _ = cr.move_to((ex - ext.width()).max(0.0), label_y);
            let _ = cr.show_text(&end_lbl);
        }

        cr.set_source_rgba(0.5, 0.5, 0.5, 1.0);
        if let Ok(ext) = cr.text_extents(&dur_lbl) {
            let _ = cr.move_to((w / 2.0 - ext.width() / 2.0).max(0.0), label_y);
            let _ = cr.show_text(&dur_lbl);
        }
    } else if !enabled {
        cr.set_source_rgba(0.5, 0.5, 0.5, 0.6);
        let msg = "Download a video to enable trimming";
        if let Ok(ext) = cr.text_extents(msg) {
            let _ = cr.move_to((w / 2.0 - ext.width() / 2.0).max(0.0), label_y);
            let _ = cr.show_text(msg);
        }
    }
}

fn round_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(x + r,     y + r,     r, std::f64::consts::PI,        1.5 * std::f64::consts::PI);
    cr.arc(x + w - r, y + r,     r, -0.5 * std::f64::consts::PI, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0,                         0.5 * std::f64::consts::PI);
    cr.arc(x + r,     y + h - r, r, 0.5 * std::f64::consts::PI,  std::f64::consts::PI);
    cr.close_path();
}
