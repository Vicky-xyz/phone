use crate::backend::{
    default_config, disconnect_adb_service, poll_adb_devices, restart_adb_service,
    run_adb_reverse_and_launch, AppState,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use eframe::egui;
use image::DynamicImage;
use serde_json::{json, Value};
use std::io::Cursor;
use std::sync::{Arc, Mutex};
use std::time::Duration;

// Exact palette from control.html
const C_BG: egui::Color32 = egui::Color32::from_rgb(28, 27, 25); // #1c1b19
const C_SIDEBAR: egui::Color32 = egui::Color32::from_rgb(34, 33, 30); // #22211e
const C_CARD: egui::Color32 = egui::Color32::from_rgb(40, 39, 36); // #282724
const C_CTRL: egui::Color32 = egui::Color32::from_rgb(49, 47, 43); // #312f2b
const C_CTRL_HOVER: egui::Color32 = egui::Color32::from_rgb(59, 57, 52); // #3b3934
const C_TEXT: egui::Color32 = egui::Color32::from_rgb(214, 210, 203); // #d6d2cb
const C_MUTED: egui::Color32 = egui::Color32::from_rgb(142, 138, 130); // #8e8a82
const C_ACCENT: egui::Color32 = egui::Color32::from_rgb(181, 174, 163); // #b5aea3
const C_OK: egui::Color32 = egui::Color32::from_rgb(149, 168, 156); // #95a89c
const C_OK_BG: egui::Color32 = egui::Color32::from_rgb(46, 54, 49);
const C_WARN: egui::Color32 = egui::Color32::from_rgb(196, 171, 134); // #c4ab86
const C_WARN_BG: egui::Color32 = egui::Color32::from_rgb(56, 50, 41);
const C_HOT: egui::Color32 = egui::Color32::from_rgb(194, 142, 136); // #c28e88
const C_HOT_BG: egui::Color32 = egui::Color32::from_rgb(56, 44, 42);

struct ControlApp {
    state: Arc<AppState>,
    draft: Value,
    dirty: bool,
    preview_slide: i64,
    toast: Arc<Mutex<String>>,
    busy_adb: Arc<Mutex<bool>>,
    wp_source: Option<DynamicImage>,
    wp_texture: Option<egui::TextureHandle>,
    wp_source_name: String,
    wp_dirty_tex: bool,
}

impl ControlApp {
    fn new(state: Arc<AppState>) -> Self {
        let draft = state.config.lock().unwrap().clone();
        Self {
            state,
            draft,
            dirty: false,
            preview_slide: 0,
            toast: Arc::new(Mutex::new("adb reverse tcp:7878 tcp:7878".to_string())),
            busy_adb: Arc::new(Mutex::new(false)),
            wp_source: None,
            wp_texture: None,
            wp_source_name: String::new(),
            wp_dirty_tex: true,
        }
    }

    fn set_toast(&self, msg: impl Into<String>) {
        *self.toast.lock().unwrap() = msg.into();
    }

    fn get_bool(&self, path: &[&str], default: bool) -> bool {
        let mut cur = &self.draft;
        for k in path {
            match cur.get(*k) {
                Some(v) => cur = v,
                None => return default,
            }
        }
        cur.as_bool().unwrap_or(default)
    }

    fn set_bool(&mut self, path: &[&str], val: bool) {
        if set_json_value(&mut self.draft, path, Value::Bool(val)) {
            self.dirty = true;
        }
    }

    fn get_i64(&self, path: &[&str], default: i64) -> i64 {
        let mut cur = &self.draft;
        for k in path {
            match cur.get(*k) {
                Some(v) => cur = v,
                None => return default,
            }
        }
        cur.as_i64().unwrap_or(default)
    }

    fn set_i64(&mut self, path: &[&str], val: i64) {
        if set_json_value(&mut self.draft, path, json!(val)) {
            self.dirty = true;
        }
    }

    fn get_str(&self, path: &[&str], default: &str) -> String {
        let mut cur = &self.draft;
        for k in path {
            match cur.get(*k) {
                Some(v) => cur = v,
                None => return default.to_string(),
            }
        }
        cur.as_str().unwrap_or(default).to_string()
    }

    fn set_str(&mut self, path: &[&str], val: &str) {
        if set_json_value(&mut self.draft, path, Value::String(val.to_string())) {
            self.dirty = true;
        }
    }

    fn has_screen(&self, idx: i64) -> bool {
        self.draft
            .get("allowed")
            .and_then(|a| a.get("screens"))
            .and_then(|s| s.as_array())
            .map(|arr| arr.iter().any(|v| v.as_i64() == Some(idx)))
            .unwrap_or(true)
    }

    fn set_screen(&mut self, idx: i64, enabled: bool) {
        let mut screens: Vec<i64> = self
            .draft
            .get("allowed")
            .and_then(|a| a.get("screens"))
            .and_then(|s| s.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_i64()).collect())
            .unwrap_or_else(|| vec![0, 1, 2, 3]);
        if enabled {
            if !screens.contains(&idx) {
                screens.push(idx);
                screens.sort_unstable();
            }
        } else if screens.len() > 1 {
            screens.retain(|&x| x != idx);
        }
        if set_json_value(&mut self.draft, &["allowed", "screens"], json!(screens)) {
            self.dirty = true;
        }
    }

    fn ensure_wallpaper_texture(&mut self, ctx: &egui::Context) {
        if !self.wp_dirty_tex {
            return;
        }
        self.wp_dirty_tex = false;

        if let Some(ref img) = self.wp_source {
            let thumb = img.thumbnail(760, 360).to_rgba8();
            let size = [thumb.width() as usize, thumb.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, thumb.as_raw());
            self.wp_texture = Some(ctx.load_texture(
                "wp_preview",
                color_img,
                egui::TextureOptions::LINEAR,
            ));
            return;
        }

        let data_url = self.get_str(&["custom", "wallpaperData"], "");
        if let Some(b64) = data_url.split(',').nth(1) {
            if let Ok(bytes) = STANDARD.decode(b64) {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    let thumb = img.thumbnail(760, 360).to_rgba8();
                    let size = [thumb.width() as usize, thumb.height() as usize];
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, thumb.as_raw());
                    self.wp_texture = Some(ctx.load_texture(
                        "wp_preview",
                        color_img,
                        egui::TextureOptions::LINEAR,
                    ));
                    return;
                }
            }
        }
        self.wp_texture = None;
    }

    fn stage_cropped_wallpaper(&mut self) {
        let Some(ref img) = self.wp_source else {
            self.set_toast("Pick an image first.");
            return;
        };
        let zoom = (self.get_i64(&["custom", "wallpaperZoom"], 100) as f32 / 100.0).clamp(1.0, 2.5);
        let pos_x = (self.get_i64(&["custom", "wallpaperPosX"], 50) as f32 / 100.0).clamp(0.0, 1.0);
        let pos_y = (self.get_i64(&["custom", "wallpaperPosY"], 50) as f32 / 100.0).clamp(0.0, 1.0);

        let iw = img.width() as f32;
        let ih = img.height() as f32;
        let target_ar = 1520.0_f32 / 720.0_f32;
        let src_ar = iw / ih.max(1.0);

        let (base_w, base_h) = if src_ar > target_ar {
            (ih * target_ar, ih)
        } else {
            (iw, iw / target_ar)
        };
        let crop_w = (base_w / zoom).clamp(16.0, iw);
        let crop_h = (base_h / zoom).clamp(16.0, ih);
        let max_x = (iw - crop_w).max(0.0);
        let max_y = (ih - crop_h).max(0.0);
        let x = (max_x * pos_x).round() as u32;
        let y = (max_y * pos_y).round() as u32;
        let cw = (crop_w.round() as u32).min(img.width().saturating_sub(x)).max(1);
        let ch = (crop_h.round() as u32).min(img.height().saturating_sub(y)).max(1);

        let cropped = img.crop_imm(x, y, cw, ch);
        let resized = cropped.resize_exact(1520, 720, image::imageops::FilterType::Triangle);
        let mut jpeg_bytes: Vec<u8> = Vec::new();
        let rgb = DynamicImage::ImageRgb8(resized.to_rgb8());
        if rgb
            .write_to(&mut Cursor::new(&mut jpeg_bytes), image::ImageFormat::Jpeg)
            .is_ok()
        {
            let b64 = STANDARD.encode(&jpeg_bytes);
            let data_url = format!("data:image/jpeg;base64,{b64}");
            self.set_str(&["custom", "wallpaperData"], &data_url);
            self.set_toast(format!(
                "Cropped 1520x720 ({:.0} KB) staged — click Reload APK.",
                jpeg_bytes.len() as f32 / 1024.0
            ));
        } else {
            self.set_toast("Failed to encode cropped JPEG.");
        }
    }

    fn spawn_adb_action(&self, label: &'static str, kind: &'static str) {
        if *self.busy_adb.lock().unwrap() {
            return;
        }
        *self.busy_adb.lock().unwrap() = true;
        self.set_toast(format!("{label}..."));
        let st = Arc::clone(&self.state);
        let toast = Arc::clone(&self.toast);
        let busy = Arc::clone(&self.busy_adb);
        std::thread::spawn(move || {
            let res = match kind {
                "connect" => run_adb_reverse_and_launch(st.port),
                "restart" => restart_adb_service(st.port),
                "disconnect" => {
                    st.send_command("disconnect", None);
                    disconnect_adb_service(st.port)
                }
                _ => json!({ "ok": false, "log": "Unknown action" }),
            };
            poll_adb_devices(&st);
            let msg = res
                .get("log")
                .and_then(|v| v.as_str())
                .unwrap_or("Done")
                .to_string();
            *toast.lock().unwrap() = msg;
            *busy.lock().unwrap() = false;
        });
    }
}

// Reusable UI helpers matching control.html styling
fn card_frame(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(C_CARD)
        .rounding(egui::Rounding::same(11.0))
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

fn card_title(ui: &mut egui::Ui, left: &str, right: Option<&str>) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(left.to_uppercase())
                .size(10.0)
                .strong()
                .color(C_MUTED),
        );
        if let Some(r) = right {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(r)
                        .size(10.5)
                        .monospace()
                        .color(C_ACCENT),
                );
            });
        }
    });
}

fn styled_btn(
    ui: &mut egui::Ui,
    text: &str,
    bg: egui::Color32,
    fg: egui::Color32,
    enabled: bool,
    full_width: bool,
) -> bool {
    let min_w = if full_width { ui.available_width() } else { 0.0 };
    let btn = egui::Button::new(egui::RichText::new(text).size(11.5).strong().color(fg))
        .fill(bg)
        .rounding(egui::Rounding::same(7.0))
        .min_size(egui::vec2(min_w, 27.0));
    ui.add_enabled(enabled, btn).clicked()
}

fn pill_check(ui: &mut egui::Ui, checked: &mut bool, label: &str) -> bool {
    let mut changed = false;
    egui::Frame::none()
        .fill(C_CTRL)
        .rounding(egui::Rounding::same(7.0))
        .inner_margin(egui::Margin::symmetric(7.0, 4.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if ui
                .checkbox(checked, egui::RichText::new(label).size(11.2).color(C_TEXT))
                .changed()
            {
                changed = true;
            }
        });
    changed
}

impl eframe::App for ControlApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(500));
        self.ensure_wallpaper_texture(ctx);

        let tel = self.state.latest_telemetry.lock().unwrap().clone();
        let adb_status = self.state.adb_status_text.lock().unwrap().clone();
        let adb_connected = self.state.adb_device_serial.lock().unwrap().is_some();
        let ws_clients = self.state.connected_clients();
        let toast_msg = self.toast.lock().unwrap().clone();
        let busy = *self.busy_adb.lock().unwrap();

        // LEFT SIDEBAR (375px, exact control.html structure)
        egui::SidePanel::left("sidebar")
            .exact_width(375.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(C_SIDEBAR))
            .show(ctx, |ui| {
                // Sticky Header
                egui::Frame::none()
                    .fill(C_CARD)
                    .inner_margin(egui::Margin::symmetric(14.0, 11.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new("Aether Pulse Control")
                                        .size(13.5)
                                        .strong()
                                        .color(C_TEXT),
                                );
                                ui.label(
                                    egui::RichText::new("Native Rust · Zero Browser · ADB Sync")
                                        .size(10.5)
                                        .color(C_MUTED),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let (p_bg, p_fg, p_txt) = if adb_connected {
                                    (C_OK_BG, C_OK, "ADB: Connected")
                                } else {
                                    (C_WARN_BG, C_WARN, "ADB: Offline")
                                };
                                egui::Frame::none()
                                    .fill(p_bg)
                                    .rounding(egui::Rounding::same(99.0))
                                    .inner_margin(egui::Margin::symmetric(8.0, 3.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new(p_txt)
                                                .size(10.5)
                                                .monospace()
                                                .strong()
                                                .color(p_fg),
                                        );
                                    });
                            });
                        });
                    });

                // Scrollable Sidebar Cards
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        egui::Frame::none()
                            .inner_margin(egui::Margin::symmetric(11.0, 10.0))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 8.0);

                                // 1. ADB USB CONNECTION
                                card_frame(ui, |ui| {
                                    let live_lbl = format!("{ws_clients} live");
                                    card_title(ui, "ADB USB Connection", Some(&live_lbl));
                                    ui.columns(2, |cols| {
                                        if styled_btn(&mut cols[0], "Connect ADB + Launch", C_OK_BG, C_OK, !busy, true) {
                                            self.spawn_adb_action("Connecting ADB", "connect");
                                        }
                                        if styled_btn(&mut cols[1], "Disconnect ADB", C_HOT_BG, C_HOT, !busy, true) {
                                            self.spawn_adb_action("Disconnecting ADB", "disconnect");
                                        }
                                    });
                                    ui.columns(2, |cols| {
                                        if styled_btn(&mut cols[0], "Restart ADB Service", C_CTRL, C_TEXT, !busy, true) {
                                            self.spawn_adb_action("Restarting persistent ADB", "restart");
                                        }
                                        if styled_btn(&mut cols[1], "Reverse Change", C_WARN_BG, C_WARN, true, true) {
                                            if self.dirty {
                                                self.draft = self.state.config.lock().unwrap().clone();
                                                self.dirty = false;
                                                self.wp_dirty_tex = true;
                                                self.set_toast("Reverted unsaved draft edits.");
                                            } else {
                                                self.draft = self.state.reverse_applied_config();
                                                self.wp_dirty_tex = true;
                                                self.set_toast("Reversed last applied APK config.");
                                            }
                                        }
                                    });
                                    let (r_bg, r_fg, r_txt) = if self.dirty {
                                        (C_ACCENT, C_BG, "Reload APK (Apply Pending Changes *)")
                                    } else {
                                        (C_OK_BG, C_OK, "Reload APK (Apply Changes)")
                                    };
                                    if styled_btn(ui, r_txt, r_bg, r_fg, true, true) {
                                        self.state.apply_config_and_reload(self.draft.clone());
                                        self.dirty = false;
                                        self.set_toast("Saved config.json & reloaded APK.");
                                    }
                                    egui::Frame::none()
                                        .fill(C_BG)
                                        .rounding(egui::Rounding::same(7.0))
                                        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.label(
                                                egui::RichText::new(format!("{toast_msg}\n{adb_status}"))
                                                    .size(10.2)
                                                    .monospace()
                                                    .color(C_MUTED),
                                            );
                                        });
                                });

                                // 2. ALLOWED ON PHONE APK
                                card_frame(ui, |ui| {
                                    card_title(ui, "Allowed on Phone APK", None);
                                    let core = [
                                        ("clock", "Clock Panel"),
                                        ("dayProgress", "Day Progress"),
                                        ("cpu", "Processor"),
                                        ("gpu", "Graphics"),
                                        ("ram", "Memory & Drives"),
                                        ("net", "Network"),
                                    ];
                                    for pair in core.chunks(2) {
                                        ui.columns(2, |cols| {
                                            for (i, &(k, lbl)) in pair.iter().enumerate() {
                                                let mut v = self.get_bool(&["allowed", k], true);
                                                if pill_check(&mut cols[i], &mut v, lbl) {
                                                    self.set_bool(&["allowed", k], v);
                                                }
                                            }
                                        });
                                    }

                                    ui.add_space(2.0);
                                    card_title(ui, "Optional Features & Widgets", None);
                                    let opts = [
                                        ("clockModes", "Watch / Timer", true),
                                        ("quickTasksBtn", "Tasks ↗ Button", true),
                                        ("wFocus", "Focus Counter", true),
                                        ("wWorld", "World Clocks", true),
                                        ("wTasks", "Quick Tasks", true),
                                        ("wPower", "System Power", true),
                                        ("wStorage", "Storage Health", true),
                                        ("wHost", "Host Link", true),
                                        ("wBattery", "Laptop Battery", true),
                                        ("wMedia", "Media & PC", true),
                                        ("wNotes", "Quick Note", false),
                                    ];
                                    for pair in opts.chunks(2) {
                                        ui.columns(2, |cols| {
                                            for (i, &(k, lbl, def)) in pair.iter().enumerate() {
                                                let mut v = self.get_bool(&["allowed", k], def);
                                                if pill_check(&mut cols[i], &mut v, lbl) {
                                                    self.set_bool(&["allowed", k], v);
                                                }
                                            }
                                        });
                                    }

                                    ui.add_space(2.0);
                                    card_title(ui, "Allowed Screens", None);
                                    let scrs = [
                                        (0_i64, "Overview"),
                                        (1_i64, "Task Manager"),
                                        (2_i64, "Widgets"),
                                        (3_i64, "Focus Clock"),
                                    ];
                                    for pair in scrs.chunks(2) {
                                        ui.columns(2, |cols| {
                                            for (i, &(idx, lbl)) in pair.iter().enumerate() {
                                                let mut en = self.has_screen(idx);
                                                if pill_check(&mut cols[i], &mut en, lbl) {
                                                    self.set_screen(idx, en);
                                                }
                                            }
                                        });
                                    }
                                });

                                // 3. JUMP PHONE SCREEN
                                card_frame(ui, |ui| {
                                    card_title(ui, "Jump Phone Screen", None);
                                    let scrs = [
                                        (0_i64, "Overview"),
                                        (1_i64, "Task Manager"),
                                        (2_i64, "Widgets"),
                                        (3_i64, "Focus Clock"),
                                    ];
                                    for pair in scrs.chunks(2) {
                                        ui.columns(2, |cols| {
                                            for (i, &(idx, lbl)) in pair.iter().enumerate() {
                                                let active = self.preview_slide == idx;
                                                let (bg, fg) = if active { (C_ACCENT, C_BG) } else { (C_CTRL, C_TEXT) };
                                                if styled_btn(&mut cols[i], lbl, bg, fg, true, true) {
                                                    self.preview_slide = idx;
                                                    self.state.send_command("goto", Some(idx));
                                                    self.set_toast(format!("Jumped phone to {lbl}"));
                                                }
                                            }
                                        });
                                    }
                                });

                                // 4. THEME & ACCENT
                                card_frame(ui, |ui| {
                                    card_title(ui, "Theme & Accent", None);
                                    let cur_theme = self.get_str(&["theme"], "twilight");
                                    let themes = [
                                        ("twilight", "Neutral Dark"),
                                        ("warm-stone", "Warm Neutral"),
                                        ("cool-slate", "Cool Neutral"),
                                        ("charcoal-onyx", "Graphite"),
                                    ];
                                    for pair in themes.chunks(2) {
                                        ui.columns(2, |cols| {
                                            for (i, &(id, lbl)) in pair.iter().enumerate() {
                                                let active = cur_theme == id;
                                                let (bg, fg) = if active { (C_ACCENT, C_BG) } else { (C_CTRL, C_TEXT) };
                                                if styled_btn(&mut cols[i], lbl, bg, fg, true, true) {
                                                    self.set_str(&["theme"], id);
                                                }
                                            }
                                        });
                                    }
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("Accent").size(11.5).color(C_TEXT));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if styled_btn(ui, "Reset", C_CTRL, C_TEXT, true, false) {
                                                self.set_str(&["custom", "customAccent"], "");
                                            }
                                            let acc_str = self.get_str(&["custom", "customAccent"], "#b5aea3");
                                            let mut acc_rgb = parse_hex(&acc_str)
                                                .map(|c| [c.r(), c.g(), c.b()])
                                                .unwrap_or([181, 174, 163]);
                                            if ui.color_edit_button_srgb(&mut acc_rgb).changed() {
                                                self.set_str(&["custom", "customAccent"], &rgb_to_hex(acc_rgb));
                                            }
                                            for hex in ["#c4ab86", "#9ca7b0", "#95a89c", "#b5aea3"] {
                                                if let Some(col) = parse_hex(hex) {
                                                    let (r, resp) = ui.allocate_exact_size(
                                                        egui::vec2(18.0, 18.0),
                                                        egui::Sense::click(),
                                                    );
                                                    ui.painter().circle_filled(r.center(), 8.5, col);
                                                    if resp.clicked() {
                                                        self.set_str(&["custom", "customAccent"], hex);
                                                    }
                                                }
                                            }
                                        });
                                    });
                                });

                                // 5. FLIP TIME & LAYOUT + BORDERS
                                card_frame(ui, |ui| {
                                    card_title(ui, "Flip Time & Layout", None);

                                    let cur_model = self.get_str(&["custom", "clockModel"], "flip");
                                    let mut sel_model = cur_model.clone();
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("Clock Style").size(11.5).color(C_TEXT));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            egui::ComboBox::from_id_source("cb_clock_model")
                                                .selected_text(if sel_model == "flip" { "Flip Clock" } else { "Digital Clock" })
                                                .show_ui(ui, |ui| {
                                                    ui.selectable_value(&mut sel_model, "flip".to_string(), "Flip Clock");
                                                    ui.selectable_value(&mut sel_model, "digital".to_string(), "Digital Clock");
                                                });
                                        });
                                    });
                                    if sel_model != cur_model {
                                        self.set_str(&["custom", "clockModel"], &sel_model);
                                    }

                                    let cur_font = self.get_str(&["custom", "clockFont"], "condensed");
                                    let mut sel_font = cur_font.clone();
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("Clock Font").size(11.5).color(C_TEXT));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            egui::ComboBox::from_id_source("cb_clock_font")
                                                .selected_text(font_label(&sel_font))
                                                .show_ui(ui, |ui| {
                                                    for f in ["condensed", "mono", "sans", "serif"] {
                                                        ui.selectable_value(&mut sel_font, f.to_string(), font_label(f));
                                                    }
                                                });
                                        });
                                    });
                                    if sel_font != cur_font {
                                        self.set_str(&["custom", "clockFont"], &sel_font);
                                    }

                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("Format & Temp").size(11.5).color(C_TEXT));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            let cur_u = self.get_str(&["custom", "tempUnit"], "C");
                                            let mut is_f = cur_u == "F";
                                            if ui.checkbox(&mut is_f, "°F").changed() {
                                                self.set_str(&["custom", "tempUnit"], if is_f { "F" } else { "C" });
                                            }
                                            let mut sec = self.get_bool(&["showSeconds"], true);
                                            if ui.checkbox(&mut sec, "Sec").changed() {
                                                self.set_bool(&["showSeconds"], sec);
                                            }
                                            let mut is24 = self.get_bool(&["is24h"], true);
                                            if ui.checkbox(&mut is24, "24H").changed() {
                                                self.set_bool(&["is24h"], is24);
                                            }
                                        });
                                    });

                                    let mut scale = self.get_i64(&["custom", "uiScale"], 90);
                                    if ui.add(egui::Slider::new(&mut scale, 65..=125).text("Phone UI Scale").suffix("%")).changed() {
                                        self.set_i64(&["custom", "uiScale"], scale);
                                    }
                                    let mut rad = self.get_i64(&["custom", "radius"], 12);
                                    if ui.add(egui::Slider::new(&mut rad, 4..=20).text("Corner Radius").suffix("px")).changed() {
                                        self.set_i64(&["custom", "radius"], rad);
                                    }
                                    let mut bw = self.get_i64(&["custom", "borderWidth"], 0);
                                    if ui.add(egui::Slider::new(&mut bw, 0..=3).text("Border Width").suffix("px")).changed() {
                                        self.set_i64(&["custom", "borderWidth"], bw);
                                    }

                                    let cur_bs = self.get_str(&["custom", "borderStyle"], "solid");
                                    let mut sel_bs = cur_bs.clone();
                                    let bc_str = self.get_str(&["custom", "borderColor"], "#b5aea3");
                                    let mut bc_rgb = parse_hex(&bc_str).map(|c| [c.r(), c.g(), c.b()]).unwrap_or([181, 174, 163]);
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("Border Style").size(11.5).color(C_TEXT));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if styled_btn(ui, "Reset", C_CTRL, C_TEXT, true, false) {
                                                self.set_i64(&["custom", "borderWidth"], 0);
                                                self.set_str(&["custom", "borderStyle"], "solid");
                                                self.set_str(&["custom", "borderColor"], "");
                                            }
                                            if ui.color_edit_button_srgb(&mut bc_rgb).changed() {
                                                self.set_str(&["custom", "borderColor"], &rgb_to_hex(bc_rgb));
                                            }
                                            egui::ComboBox::from_id_source("cb_bdr_style")
                                                .width(74.0)
                                                .selected_text(&sel_bs)
                                                .show_ui(ui, |ui| {
                                                    for s in ["solid", "dashed", "dotted"] {
                                                        ui.selectable_value(&mut sel_bs, s.to_string(), s);
                                                    }
                                                });
                                        });
                                    });
                                    if sel_bs != cur_bs {
                                        self.set_str(&["custom", "borderStyle"], &sel_bs);
                                    }

                                    let mut red = self.get_bool(&["custom", "reduceMotion"], false);
                                    if ui.checkbox(&mut red, "Zero Transitions (Instant)").changed() {
                                        self.set_bool(&["custom", "reduceMotion"], red);
                                    }
                                });

                                // 6. TILE CUSTOMIZATION
                                card_frame(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("TILE CUSTOMIZATION").size(10.0).strong().color(C_MUTED));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if styled_btn(ui, "Reset", C_CTRL, C_TEXT, true, false) {
                                                self.set_str(&["custom", "tileMode"], "bg");
                                                self.set_str(&["custom", "tileColor"], "");
                                                self.set_i64(&["custom", "tilePad"], 8);
                                                self.set_i64(&["custom", "tileGap"], 6);
                                                self.set_i64(&["custom", "tileOpacity"], 100);
                                            }
                                        });
                                    });

                                    let cur_tm = self.get_str(&["custom", "tileMode"], "bg");
                                    let mut sel_tm = cur_tm.clone();
                                    let tc_str = self.get_str(&["custom", "tileColor"], "#252421");
                                    let mut tc_rgb = parse_hex(&tc_str).map(|c| [c.r(), c.g(), c.b()]).unwrap_or([37, 36, 33]);
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("Tile Fill").size(11.5).color(C_TEXT));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.color_edit_button_srgb(&mut tc_rgb).changed() {
                                                self.set_str(&["custom", "tileMode"], "custom");
                                                self.set_str(&["custom", "tileColor"], &rgb_to_hex(tc_rgb));
                                            }
                                            egui::ComboBox::from_id_source("cb_tile_mode")
                                                .width(136.0)
                                                .selected_text(tile_mode_label(&sel_tm))
                                                .show_ui(ui, |ui| {
                                                    for m in ["bg", "elevated", "custom"] {
                                                        ui.selectable_value(&mut sel_tm, m.to_string(), tile_mode_label(m));
                                                    }
                                                });
                                        });
                                    });
                                    if sel_tm != cur_tm {
                                        self.set_str(&["custom", "tileMode"], &sel_tm);
                                    }

                                    let mut pad = self.get_i64(&["custom", "tilePad"], 8);
                                    if ui.add(egui::Slider::new(&mut pad, 4..=14).text("Tile Padding").suffix("px")).changed() {
                                        self.set_i64(&["custom", "tilePad"], pad);
                                    }
                                    let mut gap = self.get_i64(&["custom", "tileGap"], 6);
                                    if ui.add(egui::Slider::new(&mut gap, 2..=12).text("Tile Gap").suffix("px")).changed() {
                                        self.set_i64(&["custom", "tileGap"], gap);
                                    }
                                    let mut op = self.get_i64(&["custom", "tileOpacity"], 100);
                                    if ui.add(egui::Slider::new(&mut op, 25..=100).text("Tile Opacity").suffix("%")).changed() {
                                        self.set_i64(&["custom", "tileOpacity"], op);
                                    }
                                });

                                // 7. WALLPAPER & INTERACTIVE DRAG-TO-PAN 19:9 CROPPER
                                card_frame(ui, |ui| {
                                    card_title(ui, "Wallpaper & 19:9 Crop", None);
                                    ui.columns(2, |cols| {
                                        if styled_btn(&mut cols[0], "Pick Image...", C_CTRL, C_TEXT, true, true) {
                                            if let Some(path) = rfd::FileDialog::new()
                                                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                                                .pick_file()
                                            {
                                                match image::open(&path) {
                                                    Ok(img) => {
                                                        self.wp_source_name = path
                                                            .file_name()
                                                            .map(|n| n.to_string_lossy().into_owned())
                                                            .unwrap_or_else(|| "image".to_string());
                                                        self.wp_source = Some(img);
                                                        self.wp_dirty_tex = true;
                                                        self.set_toast(format!("Loaded {} — drag crop box & Apply Crop.", self.wp_source_name));
                                                    }
                                                    Err(e) => self.set_toast(format!("Open failed: {e}")),
                                                }
                                            }
                                        }
                                        if styled_btn(&mut cols[1], "Clear Wallpaper", C_HOT_BG, C_HOT, true, true) {
                                            self.wp_source = None;
                                            self.wp_texture = None;
                                            self.wp_source_name.clear();
                                            self.set_str(&["custom", "wallpaperData"], "");
                                            self.set_toast("Wallpaper cleared in draft.");
                                        }
                                    });

                                    // Interactive 19:9 drag-to-pan crop box
                                   if let Some(tex_id) = self.wp_texture.as_ref().map(|t| t.id()) {
                                        let cw = ui.available_width();
                                        let ch = (cw * (9.0 / 19.0)).round();
                                        let (crect, resp) = ui.allocate_exact_size(
                                            egui::vec2(cw, ch),
                                            egui::Sense::click_and_drag(),
                                        );
                                        if resp.dragged() {
                                            let d = resp.drag_delta();
                                            let cur_x = self.get_i64(&["custom", "wallpaperPosX"], 50);
                                            let cur_y = self.get_i64(&["custom", "wallpaperPosY"], 50);
                                            let nx = (cur_x as f32 - (d.x / cw.max(1.0)) * 100.0).round().clamp(0.0, 100.0) as i64;
                                            let ny = (cur_y as f32 - (d.y / ch.max(1.0)) * 100.0).round().clamp(0.0, 100.0) as i64;
                                            self.set_i64(&["custom", "wallpaperPosX"], nx);
                                            self.set_i64(&["custom", "wallpaperPosY"], ny);
                                        }
                                        let zoom = (self.get_i64(&["custom", "wallpaperZoom"], 100) as f32 / 100.0).clamp(1.0, 2.5);
                                        let px = (self.get_i64(&["custom", "wallpaperPosX"], 50) as f32 / 100.0).clamp(0.0, 1.0);
                                        let py = (self.get_i64(&["custom", "wallpaperPosY"], 50) as f32 / 100.0).clamp(0.0, 1.0);
                                        let uv_w = (1.0 / zoom).clamp(0.1, 1.0);
                                        let uv_h = (1.0 / zoom).clamp(0.1, 1.0);
                                        let u0 = (1.0 - uv_w) * px;
                                        let v0 = (1.0 - uv_h) * py;
                                        let uv = egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u0 + uv_w, v0 + uv_h));
                                        let p = ui.painter_at(crect);
                                        p.rect_filled(crect, egui::Rounding::same(7.0), egui::Color32::from_rgb(18, 17, 16));
                                        p.image(tex_id, crect, uv, egui::Color32::WHITE);
                                        p.rect_stroke(crect, egui::Rounding::same(7.0), egui::Stroke::new(1.0_f32, C_ACCENT));
                                        p.text(
                                            egui::pos2(crect.left() + 6.0, crect.bottom() - 8.0),
                                            egui::Align2::LEFT_BOTTOM,
                                            "Drag to pan · 19:9 crop",
                                            egui::FontId::proportional(9.5),
                                            C_TEXT,
                                        );
                                    }

                                    let mut zoom = self.get_i64(&["custom", "wallpaperZoom"], 100);
                                    if ui.add(egui::Slider::new(&mut zoom, 100..=250).text("Zoom").suffix("%")).changed() {
                                        self.set_i64(&["custom", "wallpaperZoom"], zoom);
                                    }
                                    let mut dim = self.get_i64(&["custom", "wallpaperDim"], 45);
                                    if ui.add(egui::Slider::new(&mut dim, 0..=80).text("Dim").suffix("%")).changed() {
                                        self.set_i64(&["custom", "wallpaperDim"], dim);
                                    }
                                    let mut blur = self.get_i64(&["custom", "wallpaperBlur"], 0);
                                    if ui.add(egui::Slider::new(&mut blur, 0..=24).text("Blur").suffix("px")).changed() {
                                        self.set_i64(&["custom", "wallpaperBlur"], blur);
                                    }

                                    if styled_btn(ui, "Apply Crop to Preview (Stage)", C_OK_BG, C_OK, self.wp_source.is_some(), true) {
                                        self.stage_cropped_wallpaper();
                                    }
                                });

                                if styled_btn(ui, "Reset All Draft Settings", C_CTRL, C_MUTED, true, true) {
                                    self.draft = default_config();
                                    self.dirty = true;
                                    self.wp_source = None;
                                    self.wp_dirty_tex = true;
                                    self.set_toast("Draft reset — click Reload APK to apply.");
                                }
                            });
                    });
            });

        // RIGHT MAIN STAGE (exact control.html stage: 4-box telemetry strip + centered 19:9 phone bezel)
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(C_BG).inner_margin(egui::Margin::symmetric(20.0, 16.0)))
            .show(ctx, |ui| {
                let stage_w = ui.available_width().min(840.0);
                let pad_x = ((ui.available_width() - stage_w) * 0.5).max(0.0);

                ui.horizontal(|ui| {
                    ui.add_space(pad_x);
                    ui.vertical(|ui| {
                        ui.set_width(stage_w);

                        // 4-Box Live Telemetry Strip
                        let cpu_u = tel_f64(&tel, "cpu_usage", 0.0);
                        let cpu_t = tel_i64(&tel, "cpu_temp_c", 0);
                        let cpu_f = tel_f64(&tel, "cpu_freq_ghz", 0.0);
                        let gpu_u = tel_f64(&tel, "gpu_usage", 0.0);
                        let gpu_t = tel_i64(&tel, "gpu_temp_c", 0);
                        let gpu_m = tel_str(&tel, "gpu_model", "Dedicated GPU");
                        let ram_u = tel_f64(&tel, "ram_used_gb", 0.0);
                        let ram_t = tel_f64(&tel, "ram_total_gb", 0.0);
                        let swap_u = tel_f64(&tel, "swap_used_gb", 0.0);
                        let net_d = tel_i64(&tel, "net_down_kbs", 0);
                        let net_up = tel_i64(&tel, "net_up_kbs", 0);
                        let iface = tel_str(&tel, "net_iface", "Network");

                        ui.columns(4, |cols| {
                            stat_box(&mut cols[0], "PROCESSOR", &format!("{cpu_u:.1}%"), &format!("{cpu_t}°C · {cpu_f:.2} GHz"));
                            stat_box(&mut cols[1], "GRAPHICS", &format!("{gpu_u:.0}% · {gpu_t}°C"), &gpu_m);
                            stat_box(&mut cols[2], "MEMORY", &format!("{ram_u:.1}/{ram_t:.1} GB"), &format!("Swap {swap_u:.1} GB"));
                            stat_box(&mut cols[3], "NETWORK", &format!("↓{net_d} KB/s"), &format!("↑{net_up} KB/s · {iface}"));
                        });

                        ui.add_space(12.0);

                        // Stage top bar
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Live 19:9 Preview · Redmi 8 (760×360)")
                                    .size(11.5)
                                    .color(C_MUTED),
                            );
                            if self.dirty {
                                egui::Frame::none()
                                    .fill(C_WARN_BG)
                                    .rounding(egui::Rounding::same(99.0))
                                    .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new("Staged — click Reload APK")
                                                .size(10.2)
                                                .color(C_WARN),
                                        );
                                    });
                            } else {
                                egui::Frame::none()
                                    .fill(C_OK_BG)
                                    .rounding(egui::Rounding::same(99.0))
                                    .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new("Synced with APK")
                                                .size(10.2)
                                                .color(C_OK),
                                        );
                                    });
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                for &(idx, lbl) in [(3, "Focus"), (2, "Widgets"), (1, "Tasks"), (0, "Overview")].iter() {
                                    let act = self.preview_slide == idx;
                                    let (bg, fg) = if act { (C_ACCENT, C_BG) } else { (C_CTRL, C_MUTED) };
                                    if styled_btn(ui, lbl, bg, fg, true, false) {
                                        self.preview_slide = idx;
                                    }
                                }
                            });
                        });

                        ui.add_space(8.0);

                        // Large 19:9 Phone Preview Frame (exact bezel style)
                        egui::Frame::none()
                            .fill(C_CARD)
                            .rounding(egui::Rounding::same(16.0))
                            .inner_margin(egui::Margin::same(7.0))
                            .show(ui, |ui| {
                                let pw = ui.available_width();
                                let ph = (pw * (9.0 / 19.0)).round().max(220.0);
                                self.draw_phone_stage(ui, pw, ph, &tel);
                            });
                    });
                });
            });
    }
}

fn stat_box(ui: &mut egui::Ui, lbl: &str, val: &str, sub: &str) {
    egui::Frame::none()
        .fill(C_CARD)
        .rounding(egui::Rounding::same(10.0))
        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(lbl).size(9.8).strong().color(C_MUTED));
            ui.label(egui::RichText::new(val).size(14.5).monospace().strong().color(C_TEXT));
            ui.label(egui::RichText::new(sub).size(10.0).color(C_ACCENT));
        });
}

impl ControlApp {
    fn draw_phone_stage(&self, ui: &mut egui::Ui, w: f32, h: f32, tel: &Option<Value>) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
        let p = ui.painter_at(rect);

        let theme = self.get_str(&["theme"], "twilight");
        let (bg, elevated, text_col, def_accent) = theme_colors(&theme);
        let custom_accent = self.get_str(&["custom", "customAccent"], "");
        let accent = parse_hex(&custom_accent).unwrap_or(def_accent);

        let radius = (self.get_i64(&["custom", "radius"], 12) as f32).clamp(4.0, 20.0);
        let bw = self.get_i64(&["custom", "borderWidth"], 0) as f32;
        let bcol_str = self.get_str(&["custom", "borderColor"], "");
        let bcol = parse_hex(&bcol_str).unwrap_or(accent);
        let tile_mode = self.get_str(&["custom", "tileMode"], "bg");
        let tile_custom_str = self.get_str(&["custom", "tileColor"], "");
        let tile_opacity = (self.get_i64(&["custom", "tileOpacity"], 100) as f32 / 100.0).clamp(0.25, 1.0);
        let tile_gap = (self.get_i64(&["custom", "tileGap"], 6) as f32).clamp(2.0, 12.0);

        let base_tile = match tile_mode.as_str() {
            "elevated" => elevated,
            "custom" => parse_hex(&tile_custom_str).unwrap_or(elevated),
            _ => bg,
        };
        let tile_fill = egui::Color32::from_rgba_unmultiplied(
            base_tile.r(),
            base_tile.g(),
            base_tile.b(),
            (255.0 * tile_opacity).round() as u8,
        );
        let tile_stroke = if bw > 0.0 {
            egui::Stroke::new(bw, bcol)
        } else {
            egui::Stroke::NONE
        };

        // Screen background
        p.rect_filled(rect, egui::Rounding::same(12.0), bg);

        // Wallpaper + dim layer
        if let Some(ref tex) = self.wp_texture {
            let zoom = (self.get_i64(&["custom", "wallpaperZoom"], 100) as f32 / 100.0).clamp(1.0, 2.5);
            let px = (self.get_i64(&["custom", "wallpaperPosX"], 50) as f32 / 100.0).clamp(0.0, 1.0);
            let py = (self.get_i64(&["custom", "wallpaperPosY"], 50) as f32 / 100.0).clamp(0.0, 1.0);
            let uv_w = (1.0 / zoom).clamp(0.1, 1.0);
            let uv_h = (1.0 / zoom).clamp(0.1, 1.0);
            let u0 = (1.0 - uv_w) * px;
            let v0 = (1.0 - uv_h) * py;
            let uv = egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u0 + uv_w, v0 + uv_h));
            p.image(tex.id(), rect, uv, egui::Color32::WHITE);

            let dim = (self.get_i64(&["custom", "wallpaperDim"], 45) as f32 / 100.0).clamp(0.0, 0.85);
            p.rect_filled(
                rect,
                egui::Rounding::same(12.0),
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, (dim * 255.0) as u8),
            );
        }

        // Redmi 8 left waterdrop notch
        let notch = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 8.0, rect.center().y),
            egui::vec2(14.0, 48.0),
        );
        p.rect_filled(notch, egui::Rounding::same(7.0), egui::Color32::from_rgb(10, 10, 10));

        // Notch-safe inner area
        let inner = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 26.0, rect.top() + 14.0),
            egui::pos2(rect.right() - 14.0, rect.bottom() - 14.0),
        );

        let clock_model = self.get_str(&["custom", "clockModel"], "flip");
        let is24 = self.get_bool(&["is24h"], true);
        let show_sec = self.get_bool(&["showSeconds"], true);
        let time_str = if is24 {
            if show_sec { "14:35:42" } else { "14:35" }
        } else if show_sec {
            "02:35:42"
        } else {
            "02:35"
        };

        match self.preview_slide {
            // 0: Overview (Clock + 2x2 Hardware Cards)
            0 => {
                let clock_w = inner.width() * 0.48;
                let clock_rect = egui::Rect::from_min_max(
                    inner.min,
                    egui::pos2(inner.left() + clock_w - tile_gap * 0.5, inner.bottom()),
                );
                p.rect(clock_rect, egui::Rounding::same(radius), tile_fill, tile_stroke);
                draw_clock_face(&p, clock_rect, time_str, &clock_model, text_col, accent, 42.0);

                let right_x = inner.left() + clock_w + tile_gap * 0.5;
                let cell_w = (inner.right() - right_x - tile_gap) * 0.5;
                let cell_h = (inner.height() - tile_gap) * 0.5;

                let cpu_u = tel_f64(tel, "cpu_usage", 18.0);
                let cpu_t = tel_i64(tel, "cpu_temp_c", 52);
                let gpu_u = tel_f64(tel, "gpu_usage", 24.0);
                let gpu_t = tel_i64(tel, "gpu_temp_c", 49);
                let ram_u = tel_f64(tel, "ram_used_gb", 6.4);
                let ram_t = tel_f64(tel, "ram_total_gb", 16.0);
                let net_d = tel_i64(tel, "net_down_kbs", 120);

                let cards = [
                    ("PROCESSOR", format!("{cpu_u:.0}%"), format!("{cpu_t}°C"), self.get_bool(&["allowed", "cpu"], true)),
                    ("GRAPHICS", format!("{gpu_u:.0}%"), format!("{gpu_t}°C"), self.get_bool(&["allowed", "gpu"], true)),
                    ("MEMORY", format!("{ram_u:.1}G"), format!("/ {ram_t:.0}G"), self.get_bool(&["allowed", "ram"], true)),
                    ("NETWORK", format!("↓{net_d}K"), "2 Hz live".to_string(), self.get_bool(&["allowed", "net"], true)),
                ];

                for (i, (lbl, val, sub, en)) in cards.iter().enumerate() {
                    let col = (i % 2) as f32;
                    let row = (i / 2) as f32;
                    let r = egui::Rect::from_min_size(
                        egui::pos2(right_x + col * (cell_w + tile_gap), inner.top() + row * (cell_h + tile_gap)),
                        egui::vec2(cell_w, cell_h),
                    );
                    p.rect(r, egui::Rounding::same(radius), tile_fill, tile_stroke);
                    let fg = if *en { text_col } else { C_MUTED };
                    p.text(egui::pos2(r.left() + 12.0, r.top() + 16.0), egui::Align2::LEFT_CENTER, *lbl, egui::FontId::proportional(10.5), accent);
                    p.text(egui::pos2(r.left() + 12.0, r.center().y + 4.0), egui::Align2::LEFT_CENTER, if *en { val.as_str() } else { "HIDDEN" }, egui::FontId::proportional(24.0), fg);
                    p.text(egui::pos2(r.right() - 10.0, r.bottom() - 12.0), egui::Align2::RIGHT_CENTER, sub, egui::FontId::proportional(10.5), C_MUTED);
                }
            }
            // 1: Task Manager Preview
            1 => {
                p.rect(inner, egui::Rounding::same(radius), tile_fill, tile_stroke);
                p.text(
                    egui::pos2(inner.left() + 14.0, inner.top() + 18.0),
                    egui::Align2::LEFT_CENTER,
                    "TASK MANAGER — LIVE TOP PROCESSES",
                    egui::FontId::proportional(11.5),
                    accent,
                );
                let procs = tel
                    .as_ref()
                    .and_then(|t| t.get("processes"))
                    .and_then(|v| v.as_array());
                let mut y = inner.top() + 42.0;
                if let Some(list) = procs {
                    for item in list.iter().take(7) {
                        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("proc");
                        let cpu = item.get("cpu").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let mem = item.get("ram_mb").and_then(|v| v.as_u64()).unwrap_or(0);
                        let pid = item.get("pid").and_then(|v| v.as_u64()).unwrap_or(0);
                        p.text(
                            egui::pos2(inner.left() + 14.0, y),
                            egui::Align2::LEFT_CENTER,
                            format!("{name:<24}  PID {pid:<6}  CPU {cpu:4.1}%   RAM {mem} MB"),
                            egui::FontId::monospace(12.0),
                            text_col,
                        );
                        y += 24.0;
                        if y > inner.bottom() - 14.0 {
                            break;
                        }
                    }
                } else {
                    p.text(inner.center(), egui::Align2::CENTER_CENTER, "Waiting for process list...", egui::FontId::proportional(13.0), C_MUTED);
                }
            }
            // 2: Widgets Preview
            2 => {
                let all_w = [
                    ("wFocus", "FOCUS", "25:00"),
                    ("wWorld", "WORLD", "UTC / IST"),
                    ("wTasks", "TASKS", "Quick List"),
                    ("wPower", "POWER", "Thermal OK"),
                    ("wStorage", "STORAGE", "NVMe Health"),
                    ("wHost", "HOST", "USB ADB"),
                    ("wBattery", "BATTERY", "Power State"),
                    ("wMedia", "MEDIA & PC", "◀  ⏯  ▶  🔒"),
                    ("wNotes", "NOTE", "Scratchpad"),
                ];
                let active_w: Vec<(&str, &str)> = all_w
                    .iter()
                    .filter(|&&(k, _, _)| self.get_bool(&["allowed", k], k != "wNotes"))
                    .map(|&(_, t, s)| (t, s))
                    .take(6)
                    .collect();
                let cols = 3_usize;
                let rows = 2_usize;
                let cw = (inner.width() - tile_gap * (cols as f32 - 1.0)) / cols as f32;
                let ch = (inner.height() - tile_gap * (rows as f32 - 1.0)) / rows as f32;
                for (i, (title, sub)) in active_w.iter().enumerate() {
                    let c = (i % cols) as f32;
                    let r_idx = (i / cols) as f32;
                    let r = egui::Rect::from_min_size(
                        egui::pos2(inner.left() + c * (cw + tile_gap), inner.top() + r_idx * (ch + tile_gap)),
                        egui::vec2(cw, ch),
                    );
                    p.rect(r, egui::Rounding::same(radius), tile_fill, tile_stroke);
                    p.text(egui::pos2(r.left() + 12.0, r.top() + 16.0), egui::Align2::LEFT_CENTER, *title, egui::FontId::proportional(10.5), accent);
                    p.text(r.center(), egui::Align2::CENTER_CENTER, *sub, egui::FontId::proportional(16.0), text_col);
                }
            }
            // 3: Focus Clock Preview
            _ => {
                p.rect(inner, egui::Rounding::same(radius), tile_fill, tile_stroke);
                draw_clock_face(&p, inner, time_str, &clock_model, text_col, accent, 68.0);
            }
        }
    }
}

fn draw_clock_face(
    p: &egui::Painter,
    rect: egui::Rect,
    time_str: &str,
    model: &str,
    text_col: egui::Color32,
    accent: egui::Color32,
    font_sz: f32,
) {
    if model == "flip" {
        let flap = egui::Rect::from_center_size(
            rect.center(),
            egui::vec2((rect.width() * 0.84).min(380.0), font_sz * 1.75),
        );
        p.rect(
            flap,
            egui::Rounding::same(8.0),
            egui::Color32::from_rgba_unmultiplied(18, 17, 15, 225),
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 51, 47)),
        );
        p.line_segment(
            [
                egui::pos2(flap.left() + 3.0, flap.center().y),
                egui::pos2(flap.right() - 3.0, flap.center().y),
            ],
            egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(10, 10, 10)),
        );
    }
    p.text(rect.center(), egui::Align2::CENTER_CENTER, time_str, egui::FontId::proportional(font_sz), text_col);
    p.text(
        egui::pos2(rect.center().x, rect.bottom() - 16.0),
        egui::Align2::CENTER_CENTER,
        if model == "flip" { "3D FLIP CLOCK" } else { "DIGITAL CLOCK" },
        egui::FontId::proportional(10.0),
        accent,
    );
}

fn tel_f64(tel: &Option<Value>, key: &str, def: f64) -> f64 {
    tel.as_ref().and_then(|t| t.get(key)).and_then(|v| v.as_f64()).unwrap_or(def)
}

fn tel_i64(tel: &Option<Value>, key: &str, def: i64) -> i64 {
    tel.as_ref().and_then(|t| t.get(key)).and_then(|v| v.as_i64()).unwrap_or(def)
}

fn tel_str(tel: &Option<Value>, key: &str, def: &str) -> String {
    tel.as_ref()
        .and_then(|t| t.get(key))
        .and_then(|v| v.as_str())
        .unwrap_or(def)
        .to_string()
}

fn set_json_value(root: &mut Value, path: &[&str], val: Value) -> bool {
    if path.is_empty() {
        return false;
    }
    let mut cur = root;
    for &k in &path[..path.len() - 1] {
        if !cur.is_object() {
            *cur = json!({});
        }
        cur = cur
            .as_object_mut()
            .unwrap()
            .entry(k.to_string())
            .or_insert_with(|| json!({}));
    }
    if let Some(obj) = cur.as_object_mut() {
        let last = path[path.len() - 1];
        if obj.get(last) != Some(&val) {
            obj.insert(last.to_string(), val);
            return true;
        }
    }
    false
}

fn parse_hex(s: &str) -> Option<egui::Color32> {
    let hex = s.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(egui::Color32::from_rgb(r, g, b))
}

fn rgb_to_hex(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

fn font_label(id: &str) -> &'static str {
    match id {
        "mono" => "Monospace (Cascadia)",
        "sans" => "Sans-Serif (Segoe UI)",
        "serif" => "Serif (Georgia)",
        _ => "Condensed (Bahnschrift)",
    }
}

fn tile_mode_label(id: &str) -> &'static str {
    match id {
        "elevated" => "Soft Elevated",
        "custom" => "Custom Color",
        _ => "Match Background",
    }
}

fn theme_colors(id: &str) -> (egui::Color32, egui::Color32, egui::Color32, egui::Color32) {
    match id {
        "warm-stone" => (
            egui::Color32::from_rgb(32, 29, 25),
            egui::Color32::from_rgb(42, 38, 33),
            egui::Color32::from_rgb(218, 212, 202),
            egui::Color32::from_rgb(192, 178, 158),
        ),
        "cool-slate" => (
            egui::Color32::from_rgb(24, 28, 32),
            egui::Color32::from_rgb(33, 38, 44),
            egui::Color32::from_rgb(208, 214, 220),
            egui::Color32::from_rgb(158, 174, 190),
        ),
        "charcoal-onyx" => (
            egui::Color32::from_rgb(20, 20, 20),
            egui::Color32::from_rgb(30, 30, 30),
            egui::Color32::from_rgb(214, 214, 214),
            egui::Color32::from_rgb(166, 166, 166),
        ),
        _ => (
            C_BG,
            C_CARD,
            C_TEXT,
            C_ACCENT,
        ),
    }
}

fn configure_stone_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = C_BG;
    visuals.window_fill = C_BG;
    visuals.extreme_bg_color = egui::Color32::from_rgb(20, 19, 17);
    visuals.faint_bg_color = C_SIDEBAR;
    visuals.override_text_color = Some(C_TEXT);
    visuals.widgets.inactive.bg_fill = C_CTRL;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.hovered.bg_fill = C_CTRL_HOVER;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.active.bg_fill = C_ACCENT;
    visuals.widgets.active.bg_stroke = egui::Stroke::NONE;
    visuals.selection.bg_fill = egui::Color32::from_rgb(92, 87, 79);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, C_ACCENT);
    ctx.set_visuals(visuals);
}

pub fn run_native_gui(state: Arc<AppState>) {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 740.0])
            .with_min_inner_size([880.0, 560.0]),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Aether Pulse Control",
        options,
        Box::new(move |cc| {
            configure_stone_theme(&cc.egui_ctx);
            Ok(Box::new(ControlApp::new(state)))
        }),
    );
}
