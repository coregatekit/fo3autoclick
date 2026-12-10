use std::sync::Arc;
use std::time::Duration;

use eframe::egui;

use crate::config::{BotConfig, InputMode};
use crate::worker::{BotHandle, RunStatus, WorkerCommand};

const THAI_FONT_CANDIDATES: &[&str] = &[
    r"C:\Windows\Fonts\leelawui.ttf",
    r"C:\Windows\Fonts\tahoma.ttf",
    r"C:\Windows\Fonts\segoeui.ttf",
];

pub fn status_badge(status: RunStatus) -> (&'static str, egui::Color32) {
    match status {
        RunStatus::Stopped => ("หยุดทำงาน", egui::Color32::from_rgb(150, 155, 165)),
        RunStatus::Running => ("กำลังทำงาน", egui::Color32::from_rgb(46, 204, 113)),
        RunStatus::Paused => ("พักชั่วคราว", egui::Color32::from_rgb(241, 196, 15)),
        RunStatus::Alerted => ("แจ้งเตือน!", egui::Color32::from_rgb(231, 76, 60)),
    }
}

pub fn format_duration(secs: u64) -> String {
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

pub fn configure_thai_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for path in THAI_FONT_CANDIDATES {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                "thai_font".to_owned(),
                Arc::new(egui::FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "thai_font".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push("thai_font".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

pub struct Fo3App {
    config: BotConfig,
    bot: BotHandle,
}

impl Fo3App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_thai_fonts(&cc.egui_ctx);
        let config = BotConfig::default();
        let bot = BotHandle::spawn_win32(config.clone());
        Self { config, bot }
    }
}

impl eframe::App for Fo3App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(200));
        let snap = self.bot.snapshot();

        egui::CentralPanel::default().show(ctx, |ui| {
            // Header & status badge
            ui.horizontal(|ui| {
                ui.heading("FO3 League Autoclick");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (label, color) = status_badge(snap.status);
                    ui.label(egui::RichText::new(label).strong().color(color).size(15.0));
                });
            });
            ui.separator();

            // Active alert banner
            if let Some(alert_msg) = &snap.active_alert {
                egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(95, 28, 28))
                    .stroke(egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(231, 76, 60)))
                    .corner_radius(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("⚠ แจ้งเตือนระบบหยุดชั่วคราว")
                                .strong()
                                .color(egui::Color32::from_rgb(255, 220, 120)),
                        );
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(alert_msg).color(egui::Color32::WHITE));
                        ui.add_space(6.0);
                        if ui.button("รับทราบ (Dismiss)").clicked() {
                            self.bot.send(WorkerCommand::DismissAlert);
                        }
                    });
                ui.add_space(8.0);
            }

            // Target window status
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new("สถานะหน้าต่างเกม").strong());
                if !snap.window_found {
                    ui.label(
                        egui::RichText::new("• ไม่พบหน้าต่างเกม (เปิดเกมก่อนเริ่มทำงาน)")
                            .color(egui::Color32::from_rgb(231, 76, 60)),
                    );
                } else if snap.window_minimized {
                    ui.label(
                        egui::RichText::new(
                            "• หน้าต่างเกมถูกพับอยู่ (Minimized) — กรุณาเปิดไว้ด้านหลังโปรแกรมอื่นแทนการพับ",
                        )
                        .color(egui::Color32::from_rgb(241, 196, 15)),
                    );
                } else {
                    ui.label(
                        egui::RichText::new(format!(
                            "• พบหน้าต่างเกม ({}x{})",
                            snap.window_size.0, snap.window_size.1
                        ))
                        .color(egui::Color32::from_rgb(46, 204, 113)),
                    );
                    if !snap.window_title_actual.is_empty() {
                        ui.small(&snap.window_title_actual);
                    }
                }
            });

            ui.add_space(8.0);

            // Main control buttons
            ui.horizontal(|ui| {
                let start_label = match snap.status {
                    RunStatus::Paused | RunStatus::Alerted => "▶ ทำต่อ",
                    _ => "▶ เริ่มทำงาน",
                };
                if ui
                    .add_enabled(
                        snap.status != RunStatus::Running,
                        egui::Button::new(start_label).min_size(egui::vec2(120.0, 34.0)),
                    )
                    .clicked()
                {
                    self.bot
                        .send(WorkerCommand::UpdateConfig(self.config.sanitized()));
                    self.bot.send(WorkerCommand::Start);
                }

                if ui
                    .add_enabled(
                        snap.status == RunStatus::Running,
                        egui::Button::new("⏸ พักชั่วคราว").min_size(egui::vec2(110.0, 34.0)),
                    )
                    .clicked()
                {
                    self.bot.send(WorkerCommand::Pause);
                }

                if ui
                    .add_enabled(
                        snap.status != RunStatus::Stopped,
                        egui::Button::new("⏹ หยุด & รีเซ็ต").min_size(egui::vec2(110.0, 34.0)),
                    )
                    .clicked()
                {
                    self.bot.send(WorkerCommand::Stop);
                }
            });

            ui.add_space(8.0);

            // Live telemetry
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(egui::RichText::new("ข้อมูลการทำงาน").strong());
                egui::Grid::new("telemetry_grid")
                    .num_columns(2)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("หน้าจอที่ตรวจพบ:");
                        ui.label(egui::RichText::new(snap.current_state.label_th()).strong());
                        ui.end_row();

                        ui.label("จำลองจบแล้ว:");
                        let matches_text = if self.config.max_matches > 0 {
                            format!("{} / {} นัด", snap.matches_completed, self.config.max_matches)
                        } else {
                            format!("{} นัด (ไม่จำกัด)", snap.matches_completed)
                        };
                        ui.label(egui::RichText::new(matches_text).strong());
                        ui.end_row();

                        ui.label("เวลาทำงานรวม:");
                        ui.label(format_duration(snap.elapsed_secs));
                        ui.end_row();
                    });
            });

            ui.add_space(6.0);

            // Diagnostic buttons
            ui.horizontal(|ui| {
                if ui.button("🔍 ทดสอบจับภาพ").clicked() {
                    self.bot
                        .send(WorkerCommand::UpdateConfig(self.config.sanitized()));
                    self.bot.send(WorkerCommand::TestCapture);
                }
                if ui.button("🖱 ทดสอบคลิก (1 ครั้ง)").clicked() {
                    self.bot
                        .send(WorkerCommand::UpdateConfig(self.config.sanitized()));
                    self.bot.send(WorkerCommand::TestClick);
                }
            });

            ui.add_space(6.0);

            // Collapsible Settings panel
            egui::CollapsingHeader::new("⚙ การตั้งค่า")
                .default_open(false)
                .show(ui, |ui| {
                    let mut changed = false;

                    egui::Grid::new("settings_grid")
                        .num_columns(2)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("คำค้นชื่อหน้าต่าง:");
                            changed |= ui
                                .text_edit_singleline(&mut self.config.window_title)
                                .changed();
                            ui.end_row();

                            ui.label("โหมดส่งคลิก:");
                            egui::ComboBox::from_id_salt("input_mode_combo")
                                .selected_text(match self.config.input_mode {
                                    InputMode::BackgroundPostMessage => {
                                        "พื้นหลัง (PostMessage - ไม่แย่งเมาส์)"
                                    }
                                    InputMode::ForegroundSendInput => {
                                        "ดึงหน้าต่างขึ้นมากด (SendInput)"
                                    }
                                })
                                .show_ui(ui, |ui| {
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.input_mode,
                                            InputMode::BackgroundPostMessage,
                                            "พื้นหลัง (PostMessage - ไม่แย่งเมาส์)",
                                        )
                                        .changed();
                                    changed |= ui
                                        .selectable_value(
                                            &mut self.config.input_mode,
                                            InputMode::ForegroundSendInput,
                                            "ดึงหน้าต่างขึ้นมากด (SendInput)",
                                        )
                                        .changed();
                                });
                            ui.end_row();

                            ui.label("ความถี่ตรวจหน้าจอ (ms):");
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut self.config.poll_interval_ms)
                                        .range(100..=5000)
                                        .speed(50),
                                )
                                .changed();
                            ui.end_row();

                            ui.label("หน่วงหลังคลิก (ms):");
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut self.config.click_cooldown_ms)
                                        .range(300..=10000)
                                        .speed(50),
                                )
                                .changed();
                            ui.end_row();

                            ui.label("เตือนเมื่อไม่รู้จักหน้าจอ (วินาที):");
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut self.config.unknown_timeout_secs)
                                        .range(3..=600),
                                )
                                .changed();
                            ui.end_row();

                            ui.label("เตือนเมื่อหน้าจอดำขณะโหลดเกิน (วินาที):");
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut self.config.black_screen_timeout_secs)
                                        .range(5..=600),
                                )
                                .changed();
                            ui.end_row();

                            ui.label("เตือนเมื่อจำลองนานเกิน (วินาที):");
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut self.config.sim_timeout_secs)
                                        .range(15..=600),
                                )
                                .changed();
                            ui.end_row();

                            ui.label("เตือนเมื่อคลิกซ้ำไม่เปลี่ยนหน้า:");
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut self.config.max_same_state_clicks)
                                        .range(2..=30),
                                )
                                .changed();
                            ui.end_row();

                            ui.label("จำกัดจำนวนนัด (0 = ไม่จำกัด):");
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut self.config.max_matches)
                                        .range(0..=999),
                                )
                                .changed();
                            ui.end_row();
                        });

                    changed |= ui
                        .checkbox(
                            &mut self.config.auto_renew_contract,
                            "ต่อสัญญาสตาฟ/นักเตะอัตโนมัติ (ใช้ EP) — หากปิดไว้จะหยุดและแจ้งเตือนทันที",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(
                            &mut self.config.popup_alert_enabled,
                            "แสดงป๊อปอัปแจ้งเตือน (MessageBox)",
                        )
                        .changed();
                    changed |= ui
                        .checkbox(&mut self.config.sound_enabled, "เปิดเสียงแจ้งเตือน")
                        .changed();

                    if ui.small_button("คืนค่าเริ่มต้น").clicked() {
                        self.config = BotConfig::default();
                        changed = true;
                    }

                    if changed {
                        self.bot
                            .send(WorkerCommand::UpdateConfig(self.config.sanitized()));
                    }
                });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("บันทึกการทำงาน (Log)").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(!snap.logs.is_empty(), egui::Button::new("📋 คัดลอก Log").small())
                        .clicked()
                    {
                        ui.ctx().copy_text(snap.logs.join("\n"));
                    }
                });
            });

            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .max_height(ui.available_height().max(110.0))
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if snap.logs.is_empty() {
                            ui.weak("ยังไม่มีกิจกรรม...");
                        } else {
                            for line in &snap.logs {
                                ui.label(line);
                            }
                        }
                    });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_badge_returns_expected_thai_labels_for_all_run_statuses() {
        let (stopped, _) = status_badge(RunStatus::Stopped);
        let (running, _) = status_badge(RunStatus::Running);
        let (paused, _) = status_badge(RunStatus::Paused);
        let (alerted, _) = status_badge(RunStatus::Alerted);

        assert!(stopped.contains("หยุด"));
        assert!(running.contains("กำลังทำงาน"));
        assert!(paused.contains("พักชั่วคราว"));
        assert!(alerted.contains("แจ้งเตือน"));

        assert_eq!(format_duration(0), "00:00:00");
        assert_eq!(format_duration(3665), "01:01:05");
    }
}
