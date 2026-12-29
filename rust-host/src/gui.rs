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

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Appearance,
    Widgets,
    Wallpaper,
}

struct ControlApp {
    state: Arc<AppState>,
    draft: Value,
    dirty: bool,
    tab: Tab,
    toast: Arc<Mutex<String>>,
    busy_adb: Arc<Mutex<bool>>,
    // Wallpaper source & GPU texture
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
            tab: Tab::Appearance,
            toast: Arc::new(Mutex::new("Ready — edits stage in preview until Reload APK.".to_string())),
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
            let thumb = img.thumbnail(640, 360).to_rgba8();
            let size = [thumb.width() as usize, thumb.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, thumb.as_raw());
            self.wp_texture = Some(ctx.load_texture(
                "wp_preview",
                color_img,
                egui::TextureOptions::LINEAR,
            ));
            return;
        }

        // Load existing saved data URL from config if present
        let data_url = self.get_str(&["custom", "wallpaperData"], "");
        if let Some(b64) = data_url.split(',').nth(1) {
            if let Ok(bytes) = STANDARD.decode(b64) {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    let thumb = img.thumbnail(640, 360).to_rgba8();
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
                "Cropped 1520x720 ({:.0} KB) staged. Click Reload APK to apply.",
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

    fn draw_phone_preview(&self, ui: &mut egui::Ui, tel: &Option<Value>) {
        let avail_w = ui.available_width().clamp(280.0, 410.0);
        let h = (avail_w * (720.0 / 1520.0)).round();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(avail_w, h), egui::Sense::hover());
        let p = ui.painter_at(rect);

        let theme = self.get_str(&["theme"], "twilight");
        let (bg, elevated, text_col, def_accent) = theme_colors(&theme);
        let custom_accent = self.get_str(&["custom", "customAccent"], "");
        let accent = parse_hex(&custom_accent).unwrap_or(def_accent);

        let radius = (self.get_i64(&["custom", "radius"], 12) as f32 * 0.55).clamp(2.0, 14.0);
        let bw = self.get_i64(&["custom", "borderWidth"], 0) as f32;
        let bcol_str = self.get_str(&["custom", "borderColor"], "");
        let bcol = parse_hex(&bcol_str).unwrap_or(egui::Color32::from_rgb(80, 77, 72));
        let tile_mode = self.get_str(&["custom", "tileMode"], "bg");
        let tile_custom_str = self.get_str(&["custom", "tileColor"], "");
        let tile_opacity = (self.get_i64(&["custom", "tileOpacity"], 100) as f32 / 100.0).clamp(0.25, 1.0);
        let tile_gap = (self.get_i64(&["custom", "tileGap"], 6) as f32 * 0.7).clamp(2.0, 9.0);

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

        // Phone outer frame
        p.rect(
            rect,
            egui::Rounding::same(14.0),
            bg,
            egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(56, 54, 50)),
        );

        // Wallpaper layer
        if let Some(ref tex) = self.wp_texture {
            let zoom = (self.get_i64(&["custom", "wallpaperZoom"], 100) as f32 / 100.0).clamp(1.0, 2.5);
            let px = (self.get_i64(&["custom", "wallpaperPosX"], 50) as f32 / 100.0).clamp(0.0, 1.0);
            let py = (self.get_i64(&["custom", "wallpaperPosY"], 50) as f32 / 100.0).clamp(0.0, 1.0);
            let uv_w = (1.0 / zoom).clamp(0.1, 1.0);
            let uv_h = (1.0 / zoom).clamp(0.1, 1.0);
            let u0 = (1.0 - uv_w) * px;
            let v0 = (1.0 - uv_h) * py;
            let uv = egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u0 + uv_w, v0 + uv_h));
            p.image(tex.id(), rect.shrink(2.0), uv, egui::Color32::WHITE);

            let dim = (self.get_i64(&["custom", "wallpaperDim"], 45) as f32 / 100.0).clamp(0.0, 0.85);
            p.rect_filled(
                rect.shrink(2.0),
                egui::Rounding::same(12.0),
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, (dim * 255.0) as u8),
            );
        }

        // Redmi 8 left waterdrop notch cutout indicator
        let notch = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 6.0, rect.center().y),
            egui::vec2(10.0, 30.0),
        );
        p.rect_filled(notch, egui::Rounding::same(5.0), egui::Color32::from_rgb(8, 8, 8));

        // Inner safe area (notch-aware padding on left)
        let inner = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 18.0, rect.top() + 10.0),
            egui::pos2(rect.right() - 10.0, rect.bottom() - 10.0),
        );
        let tile_stroke = if bw > 0.0 {
            egui::Stroke::new(bw, bcol)
        } else {
            egui::Stroke::NONE
        };

        // Left half: Clock tile
        let clock_w = inner.width() * 0.52;
        let clock_rect = egui::Rect::from_min_max(
            inner.min,
            egui::pos2(inner.left() + clock_w - tile_gap * 0.5, inner.bottom()),
        );
        p.rect(clock_rect, egui::Rounding::same(radius), tile_fill, tile_stroke);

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
        if clock_model == "flip" {
            let flap_rect = egui::Rect::from_center_size(
                clock_rect.center(),
                egui::vec2(clock_rect.width() * 0.84, 54.0),
            );
            p.rect(
                flap_rect,
                egui::Rounding::same(6.0),
                egui::Color32::from_rgba_unmultiplied(18, 17, 15, 220),
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(54, 51, 47)),
            );
            p.line_segment(
                [
                    egui::pos2(flap_rect.left() + 2.0, flap_rect.center().y),
                    egui::pos2(flap_rect.right() - 2.0, flap_rect.center().y),
                ],
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(10, 10, 10)),
            );
        }
        p.text(
            clock_rect.center(),
            egui::Align2::CENTER_CENTER,
            time_str,
            egui::FontId::proportional(24.0),
            text_col,
        );
        p.text(
            egui::pos2(clock_rect.center().x, clock_rect.bottom() - 16.0),
            egui::Align2::CENTER_CENTER,
            if clock_model == "flip" {
                "3D FLIP • REDMI 8"
            } else {
                "DIGITAL • REDMI 8"
            },
            egui::FontId::proportional(9.0),
            accent,
        );

        // Right half: 2x2 Hardware stat tiles
        let right_x = inner.left() + clock_w + tile_gap * 0.5;
        let cell_w = (inner.right() - right_x - tile_gap) * 0.5;
        let cell_h = (inner.height() - tile_gap) * 0.5;

        let cpu_u = tel
            .as_ref()
            .and_then(|t| t.get("cpu_usage").and_then(|v| v.as_f64()))
            .unwrap_or(18.0);
        let gpu_u = tel
            .as_ref()
            .and_then(|t| t.get("gpu_usage").and_then(|v| v.as_f64()))
            .unwrap_or(24.0);
        let ram_u = tel
            .as_ref()
            .and_then(|t| t.get("ram_used_gb").and_then(|v| v.as_f64()))
            .unwrap_or(6.4);
        let net_d = tel
            .as_ref()
            .and_then(|t| t.get("net_down_kbs").and_then(|v| v.as_i64()))
            .unwrap_or(120);

        let cards = [
            ("CPU", format!("{cpu_u:.0}%"), self.get_bool(&["allowed", "cpu"], true)),
            ("GPU", format!("{gpu_u:.0}%"), self.get_bool(&["allowed", "gpu"], true)),
            ("RAM", format!("{ram_u:.1}G"), self.get_bool(&["allowed", "ram"], true)),
            ("NET", format!("{net_d}K"), self.get_bool(&["allowed", "net"], true)),
        ];

        for (i, (lbl, val, enabled)) in cards.iter().enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let r = egui::Rect::from_min_size(
                egui::pos2(right_x + col * (cell_w + tile_gap), inner.top() + row * (cell_h + tile_gap)),
                egui::vec2(cell_w, cell_h),
            );
            let alpha_col = if *enabled { text_col } else { egui::Color32::from_rgb(90, 86, 80) };
            p.rect(r, egui::Rounding::same(radius), tile_fill, tile_stroke);
            p.text(
                egui::pos2(r.left() + 8.0, r.top() + 12.0),
                egui::Align2::LEFT_CENTER,
                *lbl,
                egui::FontId::proportional(9.5),
                accent,
            );
            p.text(
                egui::pos2(r.left() + 8.0, r.center().y + 6.0),
                egui::Align2::LEFT_CENTER,
                if *enabled { val.as_str() } else { "OFF" },
                egui::FontId::proportional(15.0),
                alpha_col,
            );
        }
    }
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

        // Top Bar
        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::none()
                    .fill(egui::Color32::from_rgb(24, 23, 21))
                    .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(44, 42, 38))),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("AETHER PULSE")
                            .size(15.0)
                            .strong()
                            .color(egui::Color32::from_rgb(214, 210, 203)),
                    );
                    ui.label(
                        egui::RichText::new("Native Rust • Zero Browser")
                            .size(11.0)
                            .color(egui::Color32::from_rgb(142, 136, 128)),
                    );
                    ui.separator();
                    let status_col = if adb_connected {
                        egui::Color32::from_rgb(154, 184, 146)
                    } else {
                        egui::Color32::from_rgb(198, 168, 124)
                    };
                    ui.label(
                        egui::RichText::new(format!("ADB: {adb_status}  |  APK WS: {ws_clients}"))
                            .size(11.5)
                            .color(status_col),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let apply_btn = egui::Button::new(
                            egui::RichText::new(if self.dirty {
                                "Reload APK (Apply *)"
                            } else {
                                "Reload APK"
                            })
                            .strong()
                            .color(if self.dirty {
                                egui::Color32::from_rgb(20, 19, 17)
                            } else {
                                egui::Color32::from_rgb(214, 210, 203)
                            }),
                        )
                        .fill(if self.dirty {
                            egui::Color32::from_rgb(181, 174, 163)
                        } else {
                            egui::Color32::from_rgb(44, 42, 38)
                        });
                        if ui.add(apply_btn).clicked() {
                            self.state.apply_config_and_reload(self.draft.clone());
                            self.dirty = false;
                            self.set_toast("Saved config.json & reloaded APK.");
                        }

                        if ui.button("Reverse Change").clicked() {
                            if self.dirty {
                                self.draft = self.state.config.lock().unwrap().clone();
                                self.dirty = false;
                                self.wp_dirty_tex = true;
                                self.set_toast("Reverted unsaved draft edits.");
                            } else {
                                self.draft = self.state.reverse_applied_config();
                                self.wp_dirty_tex = true;
                                self.set_toast("Reversed last applied APK config & reloaded APK.");
                            }
                        }

                        if ui.add_enabled(!busy, egui::Button::new("Disconnect ADB")).clicked() {
                            self.spawn_adb_action("Disconnecting ADB", "disconnect");
                        }
                        if ui.add_enabled(!busy, egui::Button::new("Restart ADB")).clicked() {
                            self.spawn_adb_action("Restarting persistent ADB", "restart");
                        }
                        if ui.add_enabled(!busy, egui::Button::new("Connect ADB")).clicked() {
                            self.spawn_adb_action("Connecting ADB", "connect");
                        }
                    });
                });

                // Live Telemetry Strip
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(ref t) = tel {
                        let cpu = t.get("cpu_usage").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let ct = t.get("cpu_temp_c").and_then(|v| v.as_i64()).unwrap_or(0);
                        let gpu_m = t.get("gpu_model").and_then(|v| v.as_str()).unwrap_or("GPU");
                        let gpu = t.get("gpu_usage").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let gt = t.get("gpu_temp_c").and_then(|v| v.as_i64()).unwrap_or(0);
                        let ru = t.get("ram_used_gb").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let rt = t.get("ram_total_gb").and_then(|v| v.as_f64()).unwrap_or(0.0);
                        let nd = t.get("net_down_kbs").and_then(|v| v.as_i64()).unwrap_or(0);
                        let bp = t.get("battery_pct").and_then(|v| v.as_i64()).unwrap_or(-1);
                        let procs = t.get("proc_total").and_then(|v| v.as_u64()).unwrap_or(0);

                        let bat_txt = if bp >= 0 { format!("BAT {bp}%") } else { "AC".to_string() };
                        ui.label(
                            egui::RichText::new(format!(
                                "CPU {cpu:.1}% ({ct}°C)   •   {gpu_m}: {gpu:.0}% ({gt}°C)   •   RAM {ru:.1}/{rt:.1} GB   •   NET ↓{nd} KB/s   •   {bat_txt}   •   {procs} procs"
                            ))
                            .size(11.5)
                            .color(egui::Color32::from_rgb(174, 168, 159)),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("Telemetry warming up...")
                                .size(11.5)
                                .color(egui::Color32::from_rgb(142, 136, 128)),
                        );
                    }
                });
            });

        // Left Panel: Live 19:9 Preview + Quick Remote Controls
        egui::SidePanel::left("preview_pane")
            .default_width(430.0)
            .min_width(320.0)
            .max_width(460.0)
            .frame(
                egui::Frame::none()
                    .fill(egui::Color32::from_rgb(28, 27, 25))
                    .inner_margin(egui::Margin::same(14.0))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(44, 42, 38))),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("LIVE 19:9 PREVIEW (REDMI 8)")
                        .size(11.5)
                        .strong()
                        .color(egui::Color32::from_rgb(181, 174, 163)),
                );
                ui.add_space(6.0);
                self.draw_phone_preview(ui, &tel);
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(if self.dirty {
                        "Staged changes pending — click Reload APK (Apply) to push to phone."
                    } else {
                        "Preview matches applied APK config."
                    })
                    .size(11.0)
                    .color(if self.dirty {
                        egui::Color32::from_rgb(212, 184, 134)
                    } else {
                        egui::Color32::from_rgb(142, 136, 128)
                    }),
                );

                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("JUMP PHONE SCREEN")
                        .size(11.0)
                        .strong()
                        .color(egui::Color32::from_rgb(181, 174, 163)),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (idx, name) in [(0, "Clock"), (1, "Monitor"), (2, "Widgets"), (3, "Tasks")] {
                        if ui.button(name).clicked() {
                            self.state.send_command("goto", Some(idx));
                            self.set_toast(format!("Switched phone to {name}."));
                        }
                    }
                });

                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("PERSISTENT ADB & LOG")
                        .size(11.0)
                        .strong()
                        .color(egui::Color32::from_rgb(181, 174, 163)),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!("Port: {}  |  ADB stays active if window closes.", self.state.port))
                        .size(11.0)
                        .color(egui::Color32::from_rgb(142, 136, 128)),
                );
                ui.add_space(6.0);
                egui::Frame::none()
                    .fill(egui::Color32::from_rgb(22, 21, 19))
                    .rounding(egui::Rounding::same(6.0))
                    .inner_margin(egui::Margin::same(8.0))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(44, 42, 38)))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(toast_msg)
                                .size(11.5)
                                .color(egui::Color32::from_rgb(200, 195, 186)),
                        );
                    });

                ui.add_space(12.0);
                if ui.button("Reset Draft to Defaults").clicked() {
                    self.draft = default_config();
                    self.dirty = true;
                    self.wp_source = None;
                    self.wp_dirty_tex = true;
                    self.set_toast("Draft reset to defaults. Click Reload APK to apply.");
                }
            });

        // Right Central Panel: Tabbed Controls
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(egui::Color32::from_rgb(28, 27, 25))
                    .inner_margin(egui::Margin::same(16.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.tab, Tab::Appearance, "Appearance, Borders & Tiles");
                    ui.selectable_value(&mut self.tab, Tab::Widgets, "Features, Cards & Widgets");
                    ui.selectable_value(&mut self.tab, Tab::Wallpaper, "Wallpaper Crop (19:9)");
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| match self.tab {
                        Tab::Appearance => self.ui_appearance(ui),
                        Tab::Widgets => self.ui_widgets(ui),
                        Tab::Wallpaper => self.ui_wallpaper(ui),
                    });
            });
    }
}

impl ControlApp {
    fn ui_appearance(&mut self, ui: &mut egui::Ui) {
        ui.heading("Theme & Clock");
        ui.add_space(6.0);

        let cur_theme = self.get_str(&["theme"], "twilight");
        let mut sel_theme = cur_theme.clone();
        ui.horizontal(|ui| {
            ui.label("Palette:");
            egui::ComboBox::from_id_source("theme_combo")
                .selected_text(theme_label(&sel_theme))
                .show_ui(ui, |ui| {
                    for id in ["twilight", "warm", "cool", "graphite"] {
                        ui.selectable_value(&mut sel_theme, id.to_string(), theme_label(id));
                    }
                });
        });
        if sel_theme != cur_theme {
            self.set_str(&["theme"], &sel_theme);
        }

        // Custom Accent Color
        let acc_str = self.get_str(&["custom", "customAccent"], "");
        let mut use_custom_acc = !acc_str.is_empty();
        let mut acc_rgb = parse_hex(&acc_str)
            .map(|c| [c.r(), c.g(), c.b()])
            .unwrap_or([181, 174, 163]);
        ui.horizontal(|ui| {
            if ui.checkbox(&mut use_custom_acc, "Custom Accent Color").changed() {
                if use_custom_acc {
                    self.set_str(&["custom", "customAccent"], &rgb_to_hex(acc_rgb));
                } else {
                    self.set_str(&["custom", "customAccent"], "");
                }
            }
            if use_custom_acc && ui.color_edit_button_srgb(&mut acc_rgb).changed() {
                self.set_str(&["custom", "customAccent"], &rgb_to_hex(acc_rgb));
            }
        });

        ui.add_space(6.0);
        let cur_model = self.get_str(&["custom", "clockModel"], "flip");
        let mut sel_model = cur_model.clone();
        ui.horizontal(|ui| {
            ui.label("Clock Style:");
            egui::ComboBox::from_id_source("clock_model_combo")
                .selected_text(if sel_model == "flip" { "3D Flip Clock" } else { "Digital Clock" })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut sel_model, "flip".to_string(), "3D Flip Clock");
                    ui.selectable_value(&mut sel_model, "digital".to_string(), "Digital Clock");
                });
        });
        if sel_model != cur_model {
            self.set_str(&["custom", "clockModel"], &sel_model);
        }

        let cur_font = self.get_str(&["custom", "clockFont"], "condensed");
        let mut sel_font = cur_font.clone();
        ui.horizontal(|ui| {
            ui.label("Clock Font:");
            egui::ComboBox::from_id_source("clock_font_combo")
                .selected_text(font_label(&sel_font))
                .show_ui(ui, |ui| {
                    for f in ["condensed", "grotesk", "mono", "inter"] {
                        ui.selectable_value(&mut sel_font, f.to_string(), font_label(f));
                    }
                });
        });
        if sel_font != cur_font {
            self.set_str(&["custom", "clockFont"], &sel_font);
        }

        ui.horizontal_wrapped(|ui| {
            let mut is24 = self.get_bool(&["is24h"], true);
            if ui.checkbox(&mut is24, "24-Hour").changed() {
                self.set_bool(&["is24h"], is24);
            }
            let mut sec = self.get_bool(&["showSeconds"], true);
            if ui.checkbox(&mut sec, "Seconds").changed() {
                self.set_bool(&["showSeconds"], sec);
            }
            let mut red = self.get_bool(&["custom", "reduceMotion"], false);
            if ui.checkbox(&mut red, "Zero Transitions").changed() {
                self.set_bool(&["custom", "reduceMotion"], red);
            }
            let cur_u = self.get_str(&["custom", "tempUnit"], "C");
            let mut is_f = cur_u == "F";
            if ui.checkbox(&mut is_f, "Use °F").changed() {
                self.set_str(&["custom", "tempUnit"], if is_f { "F" } else { "C" });
            }
        });

        let mut scale = self.get_i64(&["custom", "uiScale"], 90);
        if ui
            .add(egui::Slider::new(&mut scale, 65..=125).text("UI Scale").suffix("%"))
            .changed()
        {
            self.set_i64(&["custom", "uiScale"], scale);
        }

        let mut radius = self.get_i64(&["custom", "radius"], 12);
        if ui
            .add(egui::Slider::new(&mut radius, 4..=20).text("Corner Radius").suffix("px"))
            .changed()
        {
            self.set_i64(&["custom", "radius"], radius);
        }

        ui.add_space(14.0);
        ui.heading("Border Customization");
        ui.add_space(6.0);

        let mut bw = self.get_i64(&["custom", "borderWidth"], 0);
        if ui
            .add(egui::Slider::new(&mut bw, 0..=3).text("Border Width").suffix("px"))
            .changed()
        {
            self.set_i64(&["custom", "borderWidth"], bw);
        }

        let cur_bs = self.get_str(&["custom", "borderStyle"], "solid");
        let mut sel_bs = cur_bs.clone();
        ui.horizontal(|ui| {
            ui.label("Border Style:");
            egui::ComboBox::from_id_source("border_style_combo")
                .selected_text(&sel_bs)
                .show_ui(ui, |ui| {
                    for s in ["solid", "dashed", "dotted"] {
                        ui.selectable_value(&mut sel_bs, s.to_string(), s);
                    }
                });
        });
        if sel_bs != cur_bs {
            self.set_str(&["custom", "borderStyle"], &sel_bs);
        }

        let bc_str = self.get_str(&["custom", "borderColor"], "");
        let mut use_bc = !bc_str.is_empty();
        let mut bc_rgb = parse_hex(&bc_str)
            .map(|c| [c.r(), c.g(), c.b()])
            .unwrap_or([80, 77, 72]);
        ui.horizontal(|ui| {
            if ui.checkbox(&mut use_bc, "Custom Border Color").changed() {
                if use_bc {
                    self.set_str(&["custom", "borderColor"], &rgb_to_hex(bc_rgb));
                } else {
                    self.set_str(&["custom", "borderColor"], "");
                }
            }
            if use_bc && ui.color_edit_button_srgb(&mut bc_rgb).changed() {
                self.set_str(&["custom", "borderColor"], &rgb_to_hex(bc_rgb));
            }
        });

        ui.add_space(14.0);
        ui.heading("Tile Customization");
        ui.add_space(6.0);

        let cur_tm = self.get_str(&["custom", "tileMode"], "bg");
        let mut sel_tm = cur_tm.clone();
        ui.horizontal(|ui| {
            ui.label("Tile Surface:");
            egui::ComboBox::from_id_source("tile_mode_combo")
                .selected_text(tile_mode_label(&sel_tm))
                .show_ui(ui, |ui| {
                    for m in ["bg", "elevated", "custom"] {
                        ui.selectable_value(&mut sel_tm, m.to_string(), tile_mode_label(m));
                    }
                });
        });
        if sel_tm != cur_tm {
            self.set_str(&["custom", "tileMode"], &sel_tm);
        }

        if sel_tm == "custom" {
            let tc_str = self.get_str(&["custom", "tileColor"], "#262421");
            let mut tc_rgb = parse_hex(&tc_str)
                .map(|c| [c.r(), c.g(), c.b()])
                .unwrap_or([38, 36, 33]);
            ui.horizontal(|ui| {
                ui.label("Tile Fill Color:");
                if ui.color_edit_button_srgb(&mut tc_rgb).changed() {
                    self.set_str(&["custom", "tileColor"], &rgb_to_hex(tc_rgb));
                }
            });
        }

        let mut pad = self.get_i64(&["custom", "tilePad"], 8);
        if ui
            .add(egui::Slider::new(&mut pad, 4..=14).text("Tile Padding").suffix("px"))
            .changed()
        {
            self.set_i64(&["custom", "tilePad"], pad);
        }

        let mut gap = self.get_i64(&["custom", "tileGap"], 6);
        if ui
            .add(egui::Slider::new(&mut gap, 2..=12).text("Tile Gap").suffix("px"))
            .changed()
        {
            self.set_i64(&["custom", "tileGap"], gap);
        }

        let mut op = self.get_i64(&["custom", "tileOpacity"], 100);
        if ui
            .add(egui::Slider::new(&mut op, 25..=100).text("Tile Opacity").suffix("%"))
            .changed()
        {
            self.set_i64(&["custom", "tileOpacity"], op);
        }
    }

    fn ui_widgets(&mut self, ui: &mut egui::Ui) {
        ui.heading("Allowed Screens");
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (idx, name) in [(0, "Clock"), (1, "Monitor"), (2, "Widgets"), (3, "Tasks")] {
                let mut en = self.has_screen(idx);
                if ui.checkbox(&mut en, name).changed() {
                    self.set_screen(idx, en);
                }
            }
        });

        ui.add_space(12.0);
        ui.heading("Clock & Hardware Cards");
        ui.add_space(4.0);
        let core_items = [
            ("clock", "Clock Face"),
            ("dayProgress", "Day Progress Bar"),
            ("clockModes", "Clock Mode Switcher"),
            ("quickTasksBtn", "Quick Tasks ↗ Button"),
            ("cpu", "CPU Card & Graph"),
            ("gpu", "Dedicated GPU Card"),
            ("ram", "RAM Card"),
            ("net", "Network Card"),
        ];
        for (key, lbl) in core_items {
            let mut v = self.get_bool(&["allowed", key], true);
            if ui.checkbox(&mut v, lbl).changed() {
                self.set_bool(&["allowed", key], v);
            }
        }

        ui.add_space(12.0);
        ui.heading("Optional Widgets");
        ui.add_space(4.0);
        let widget_items = [
            ("wFocus", "Focus / Pomodoro Timer", true),
            ("wWorld", "World Clock", true),
            ("wTasks", "Mini Task Manager", true),
            ("wPower", "Power & Thermal Summary", true),
            ("wStorage", "Storage Drives", true),
            ("wHost", "Host Info & Uptime", true),
            ("wBattery", "Laptop Battery Status", true),
            ("wMedia", "Media & PC Controls (Play/Mute/Lock)", true),
            ("wNotes", "Quick Scratchpad Note", false),
        ];
        for (key, lbl, def) in widget_items {
            let mut v = self.get_bool(&["allowed", key], def);
            if ui.checkbox(&mut v, lbl).changed() {
                self.set_bool(&["allowed", key], v);
            }
        }
    }

    fn ui_wallpaper(&mut self, ui: &mut egui::Ui) {
        ui.heading("Native 19:9 Wallpaper Cropper");
        ui.label(
            egui::RichText::new("Pick an image, adjust 19:9 crop, stage it, then click Reload APK (Apply).")
                .size(11.5)
                .color(egui::Color32::from_rgb(154, 148, 139)),
        );
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            if ui.button("Pick Image...").clicked() {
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
                            self.set_toast(format!(
                                "Loaded {}. Adjust crop & click Stage Cropped Wallpaper.",
                                self.wp_source_name
                            ));
                        }
                        Err(e) => {
                            self.set_toast(format!("Failed to open image: {e}"));
                        }
                    }
                }
            }

            if ui.button("Stage Cropped 19:9 Wallpaper").clicked() {
                self.stage_cropped_wallpaper();
            }

            if ui.button("Clear Wallpaper").clicked() {
                self.wp_source = None;
                self.wp_texture = None;
                self.wp_source_name.clear();
                self.set_str(&["custom", "wallpaperData"], "");
                self.set_toast("Wallpaper cleared in draft. Click Reload APK to apply.");
            }
        });

        if !self.wp_source_name.is_empty() {
            ui.add_space(4.0);
            ui.label(format!("Loaded: {}", self.wp_source_name));
        }

        ui.add_space(8.0);
        let mut zoom = self.get_i64(&["custom", "wallpaperZoom"], 100);
        if ui
            .add(egui::Slider::new(&mut zoom, 100..=250).text("Crop Zoom").suffix("%"))
            .changed()
        {
            self.set_i64(&["custom", "wallpaperZoom"], zoom);
        }

        let mut px = self.get_i64(&["custom", "wallpaperPosX"], 50);
        if ui
            .add(egui::Slider::new(&mut px, 0..=100).text("Crop Pan X").suffix("%"))
            .changed()
        {
            self.set_i64(&["custom", "wallpaperPosX"], px);
        }

        let mut py = self.get_i64(&["custom", "wallpaperPosY"], 50);
        if ui
            .add(egui::Slider::new(&mut py, 0..=100).text("Crop Pan Y").suffix("%"))
            .changed()
        {
            self.set_i64(&["custom", "wallpaperPosY"], py);
        }

        let mut dim = self.get_i64(&["custom", "wallpaperDim"], 45);
        if ui
            .add(egui::Slider::new(&mut dim, 0..=80).text("Wallpaper Dim").suffix("%"))
            .changed()
        {
            self.set_i64(&["custom", "wallpaperDim"], dim);
        }

        let mut blur = self.get_i64(&["custom", "wallpaperBlur"], 0);
        if ui
            .add(egui::Slider::new(&mut blur, 0..=24).text("Wallpaper Blur").suffix("px"))
            .changed()
        {
            self.set_i64(&["custom", "wallpaperBlur"], blur);
        }
    }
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

fn theme_label(id: &str) -> &'static str {
    match id {
        "warm" => "Warm Neutral",
        "cool" => "Cool Neutral",
        "graphite" => "Graphite",
        _ => "Neutral Stone",
    }
}

fn font_label(id: &str) -> &'static str {
    match id {
        "grotesk" => "Space Grotesk",
        "mono" => "JetBrains Mono",
        "inter" => "Inter",
        _ => "Bahnschrift Condensed",
    }
}

fn tile_mode_label(id: &str) -> &'static str {
    match id {
        "elevated" => "Soft Elevated",
        "custom" => "Custom Color",
        _ => "Match Background (Seamless)",
    }
}

fn theme_colors(id: &str) -> (egui::Color32, egui::Color32, egui::Color32, egui::Color32) {
    match id {
        "warm" => (
            egui::Color32::from_rgb(32, 29, 25),
            egui::Color32::from_rgb(42, 38, 33),
            egui::Color32::from_rgb(218, 212, 202),
            egui::Color32::from_rgb(192, 178, 158),
        ),
        "cool" => (
            egui::Color32::from_rgb(24, 28, 32),
            egui::Color32::from_rgb(33, 38, 44),
            egui::Color32::from_rgb(208, 214, 220),
            egui::Color32::from_rgb(158, 174, 190),
        ),
        "graphite" => (
            egui::Color32::from_rgb(20, 20, 20),
            egui::Color32::from_rgb(30, 30, 30),
            egui::Color32::from_rgb(214, 214, 214),
            egui::Color32::from_rgb(166, 166, 166),
        ),
        _ => (
            egui::Color32::from_rgb(28, 27, 25),
            egui::Color32::from_rgb(38, 36, 33),
            egui::Color32::from_rgb(214, 210, 203),
            egui::Color32::from_rgb(181, 174, 163),
        ),
    }
}

fn configure_stone_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = egui::Color32::from_rgb(28, 27, 25);
    visuals.window_fill = egui::Color32::from_rgb(28, 27, 25);
    visuals.extreme_bg_color = egui::Color32::from_rgb(20, 19, 17);
    visuals.faint_bg_color = egui::Color32::from_rgb(34, 32, 29);
    visuals.override_text_color = Some(egui::Color32::from_rgb(214, 210, 203));
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(40, 38, 35);
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(52, 49, 45);
    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(66, 62, 57);
    visuals.selection.bg_fill = egui::Color32::from_rgb(92, 87, 79);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(181, 174, 163));
    ctx.set_visuals(visuals);
}

pub fn run_native_gui(state: Arc<AppState>) {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1160.0, 720.0])
            .with_min_inner_size([860.0, 560.0]),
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
