//! The Settings view: category list on the side, form next to it. Edits apply live and are
//! saved to `settings.json` by the engine.

use crate::icons::Icon;
use crate::theme::{self, MUTED, TEXT};
use crate::{UiApp, View};
use eframe::egui;
use screenit_engine::settings::Settings;
use screenit_i18n::{t, tf};
use serde_json::json;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    General,
    Recording,
    Ocr,
    Speech,
    Privacy,
    Updates,
}

fn privacy_form(ui: &mut egui::Ui, s: &mut Settings) {
    ui.heading(t("privacy.title"));
    ui.add_space(8.0);
    let p = &mut s.privacy;
    row(ui, &t("privacy.auto"), |ui| {
        ui.checkbox(&mut p.auto_hide_secrets, "");
    });
    ui.label(
        egui::RichText::new(t("privacy.auto.hint"))
            .size(11.5)
            .color(MUTED),
    );
    ui.add_space(8.0);
    row(ui, &t("privacy.llm"), |ui| {
        ui.checkbox(&mut p.use_llm, "");
    });
    ui.label(
        egui::RichText::new(t("privacy.llm.hint"))
            .size(11.5)
            .color(MUTED),
    );
    ui.add_space(8.0);
    row(ui, &t("privacy.mode"), |ui| {
        combo(
            ui,
            "privacy_mode",
            &mut p.mode,
            &opts(&[
                ("pixelate", t("privacy.mode.pixelate")),
                ("blur", t("privacy.mode.blur")),
            ]),
        );
    });
}

impl UiApp {
    fn updates_form(&mut self, ui: &mut egui::Ui, s: &mut Settings) {
        ui.heading(t("updates.title"));
        ui.add_space(8.0);
        row(ui, &t("updates.auto_check"), |ui| {
            ui.checkbox(&mut s.updates.auto_check, "");
        });
        row(ui, &t("updates.auto_download"), |ui| {
            ui.checkbox(&mut s.updates.auto_download, "");
        });
        ui.label(
            egui::RichText::new(t("updates.hint"))
                .size(11.5)
                .color(MUTED),
        );
        ui.add_space(10.0);
        ui.label(tf("about.version", &[("v", env!("CARGO_PKG_VERSION"))]));
        self.update_check_row(ui);
        // A check records its time; keep it when the form is saved.
        s.updates.last_check_unix = self.session.settings.updates.last_check_unix;
        s.updates.skipped_version = self.session.settings.updates.skipped_version.clone();
    }
}

fn combo(ui: &mut egui::Ui, id: &str, value: &mut String, options: &[(String, String)]) {
    use eframe::egui::AtomExt as _;
    let shown = options
        .iter()
        .find(|(v, _)| v == value)
        .map(|(_, l)| l.as_str())
        .unwrap_or("?");
    // The closed combo paints its text from the left. Grow the label and pin it to the
    // right edge so a visual-order Arabic string starts beside the arrow.
    let mut combo = egui::ComboBox::from_id_salt(id);
    combo = if screenit_i18n::is_rtl() {
        combo.selected_text(shown.atom_grow(true).atom_align(egui::Align2::RIGHT_CENTER))
    } else {
        combo.selected_text(shown)
    };
    combo.show_ui(ui, |ui| {
        let mut fill = |ui: &mut egui::Ui| {
            for (v, label) in options {
                ui.selectable_value(value, v.clone(), label);
            }
        };
        if screenit_i18n::is_rtl() {
            ui.with_layout(egui::Layout::top_down(egui::Align::Max), fill);
        } else {
            fill(ui);
        }
    });
}

/// One line from the clipboard, or nothing when it is empty or not text.
fn clipboard_text(app: &UiApp) -> Option<String> {
    let text = app.session.services.clipboard.as_ref()?.get_text().ok()?;
    let text = text.trim().replace(['\r', '\n'], "");
    if text.is_empty() { None } else { Some(text) }
}

fn opts(list: &[(&str, String)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(v, l)| ((*v).to_string(), l.clone()))
        .collect()
}

fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    let cell = |ui: &mut egui::Ui| {
        ui.allocate_ui_with_layout(egui::vec2(220.0, 22.0), crate::start_layout(), |ui| {
            ui.label(egui::RichText::new(label).color(TEXT))
        });
    };
    crate::h_row(ui, |ui| {
        cell(ui);
        add(ui);
    });
    ui.add_space(4.0);
}

impl UiApp {
    pub(crate) fn settings_view(&mut self, ui: &mut egui::Ui) {
        let mut tab = self.settings_tab;
        let rtl = screenit_i18n::is_rtl();
        let side = if rtl {
            egui::Panel::right("settings_tabs")
        } else {
            egui::Panel::left("settings_tabs")
        };
        side.frame(theme::panel_frame(theme::SURFACE, 12))
            .exact_size(170.0)
            .resizable(false)
            .show(ui, |ui| {
                ui.with_layout(crate::column_layout(), |ui| {
                    for (tb, key) in [
                        (Tab::General, "settings.cat.general"),
                        (Tab::Recording, "settings.cat.recording"),
                        (Tab::Ocr, "settings.cat.ocr"),
                        (Tab::Speech, "settings.cat.speech"),
                        (Tab::Privacy, "settings.cat.privacy"),
                        (Tab::Updates, "settings.cat.updates"),
                    ] {
                        if ui.selectable_label(tab == tb, t(key)).clicked() {
                            tab = tb;
                        }
                    }
                });
            });
        self.settings_tab = tab;

        let mut s = self.session.settings.clone();
        egui::CentralPanel::default()
            .frame(theme::panel_frame(theme::BG, 22))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.with_layout(crate::column_layout(), |ui| match tab {
                        Tab::General => self.general_form(ui, &mut s),
                        Tab::Recording => recording_form(ui, &mut s),
                        Tab::Ocr => self.ocr_form(ui, &mut s),
                        Tab::Speech => self.speech_form(ui, &mut s),
                        Tab::Privacy => privacy_form(ui, &mut s),
                        Tab::Updates => self.updates_form(ui, &mut s),
                    });
                });
            });
        if s != self.session.settings {
            match self.session.replace_settings(s) {
                Ok(()) => {
                    let r = &self.session.settings.recording;
                    self.rec_opts.mic = r.microphone;
                    self.rec_opts.system = r.system_audio;
                }
                Err(e) => self.status = format!("settings: {e}"),
            }
        }
    }

    fn general_form(&mut self, ui: &mut egui::Ui, s: &mut Settings) {
        ui.heading(t("settings.cat.general"));
        ui.add_space(8.0);
        let g = &mut s.general;
        row(ui, &t("settings.language"), |ui| {
            let list: Vec<(String, String)> = screenit_i18n::locales()
                .into_iter()
                .map(|(c, n)| (c, screenit_i18n::display(&n)))
                .collect();
            combo(ui, "language", &mut g.language, &list);
        });
        row(ui, &t("settings.after_capture"), |ui| {
            combo(
                ui,
                "after_capture",
                &mut g.after_capture,
                &opts(&[
                    ("editor", t("settings.after_capture.editor")),
                    ("silent", t("settings.after_capture.silent")),
                ]),
            );
        });
        row(ui, &t("settings.print_screen"), |ui| {
            combo(
                ui,
                "print_screen",
                &mut g.print_screen,
                &opts(&[
                    ("region", t("settings.print_screen.region")),
                    ("fullscreen", t("settings.print_screen.fullscreen")),
                    ("last", t("settings.print_screen.last")),
                ]),
            );
        });
        ui.label(
            egui::RichText::new(t("settings.print_screen.hint"))
                .size(11.5)
                .color(MUTED),
        );
        ui.add_space(4.0);
        row(ui, &t("settings.copy_clipboard"), |ui| {
            ui.checkbox(&mut g.copy_to_clipboard, "");
        });
        row(ui, &t("settings.include_cursor"), |ui| {
            ui.checkbox(&mut g.include_cursor, "");
        });
        row(ui, &t("settings.save_to"), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut g.save_dir)
                    .hint_text(t("settings.save_to.hint"))
                    .desired_width(320.0),
            );
        });
        row(ui, &t("settings.autostart"), |ui| {
            ui.checkbox(&mut g.start_with_windows, "");
        });
        row(ui, &t("settings.minimized"), |ui| {
            ui.checkbox(&mut g.start_minimized, "");
        });
        ui.add_space(10.0);
        crate::h_row(ui, |ui| {
            if ui.button(t("settings.reload")).clicked() {
                self.status = match screenit_i18n::reload() {
                    Ok(()) => t("settings.reload"),
                    Err(e) => tf("settings.translation_error", &[("error", &e)]),
                };
            }
            if ui.button(t("settings.open_translations")).clicked()
                && let Some(dir) = crate::user_locales_dir()
            {
                let _ = screenit_i18n::export_bundled(&dir);
                screenit_platform::shell::reveal(&dir);
            }
        });
        ui.label(
            egui::RichText::new(t("settings.translation_note"))
                .size(11.0)
                .color(MUTED),
        );
        ui.add_space(10.0);
        if let Some(p) = &self.session.settings_path {
            ui.label(
                egui::RichText::new(tf("settings.file", &[("path", &p.display().to_string())]))
                    .size(11.0)
                    .color(MUTED),
            );
        }
        ui.add_space(6.0);
        if theme::pill(ui, Icon::Trash, &t("settings.reset"), false).clicked() {
            *s = Settings {
                presets: s.presets.clone(),
                ..Default::default()
            };
        }
    }
}

fn recording_form(ui: &mut egui::Ui, s: &mut Settings) {
    ui.heading(t("rec.title"));
    ui.add_space(8.0);
    let r = &mut s.recording;
    row(ui, &t("rec.fps"), |ui| {
        ui.add(
            egui::DragValue::new(&mut r.fps)
                .range(1..=120)
                .suffix(" fps"),
        );
    });
    row(ui, &t("rec.codec"), |ui| {
        combo(
            ui,
            "codec",
            &mut r.codec,
            &opts(&[("h264", "H.264".into()), ("h265", "H.265 (HEVC)".into())]),
        );
    });
    row(ui, &t("rec.output"), |ui| {
        combo(
            ui,
            "output",
            &mut r.output,
            &opts(&[
                ("native", t("rec.output.native")),
                ("1080p", "1080p".into()),
                ("1440p", "1440p (2K)".into()),
                ("2160p", "2160p (4K)".into()),
            ]),
        );
    });
    row(ui, &t("rec.mic"), |ui| {
        ui.checkbox(&mut r.microphone, "");
    });
    row(ui, &t("rec.sysaudio"), |ui| {
        ui.checkbox(&mut r.system_audio, "");
    });
}

impl UiApp {
    fn ocr_form(&mut self, ui: &mut egui::Ui, s: &mut Settings) {
        ui.heading(t("ocr.title"));
        ui.add_space(8.0);
        let o = &mut s.ocr;
        row(ui, &t("ocr.engine"), |ui| {
            combo(
                ui,
                "ocr_engine",
                &mut o.engine,
                &opts(&[
                    ("windows", t("ocr.engine.windows")),
                    ("llm", t("ocr.engine.llm")),
                    ("windows_then_llm", t("ocr.engine.both")),
                ]),
            );
        });
        row(ui, &t("ocr.language"), |ui| {
            combo(
                ui,
                "ocr_lang",
                &mut o.language,
                &opts(&[
                    ("auto", t("ocr.auto")),
                    ("en", t("ocr.english")),
                    ("ar", t("ocr.arabic")),
                ]),
            );
        });
        let langs = self
            .win_langs
            .get_or_insert_with(|| {
                self.session
                    .services
                    .ocr
                    .as_ref()
                    .map(|o| o.languages())
                    .unwrap_or_default()
            })
            .clone();
        let has_ar = langs
            .iter()
            .any(|l| l.to_ascii_lowercase().starts_with("ar"));
        ui.label(
            egui::RichText::new(tf("ocr.installed", &[("list", &langs.join(", "))]))
                .size(11.5)
                .color(MUTED),
        );
        if !has_ar && o.language == "ar" {
            ui.colored_label(egui::Color32::from_rgb(250, 204, 21), t("ocr.missing_ar"));
        }
        if ui.small_button(t("ocr.open_lang")).clicked() {
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", "", "ms-settings:regionlanguage"])
                .spawn();
        }
        ui.add_space(14.0);
        ui.label(egui::RichText::new(t("ocr.server")).strong());
        ui.add_space(4.0);
        row(ui, &t("ocr.url"), |ui| {
            // Left to right even in an Arabic layout: a URL is Latin, and a right-to-left
            // row makes this field drop pasted text.
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::TextEdit::singleline(&mut o.llm_url).desired_width(320.0));
                if ui.small_button(t("ocr.paste")).clicked()
                    && let Some(text) = clipboard_text(self)
                {
                    o.llm_url = text;
                }
            });
        });
        row(ui, &t("ocr.model"), |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut o.llm_model)
                    .hint_text(t("ocr.model.hint"))
                    .desired_width(320.0),
            );
        });
        row(ui, &t("ocr.api_key"), |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut o.llm_api_key)
                        .password(true)
                        .hint_text(t("ocr.api_key.hint"))
                        .desired_width(320.0),
                );
                if ui.small_button(t("ocr.paste")).clicked()
                    && let Some(text) = clipboard_text(self)
                {
                    o.llm_api_key = text;
                }
            });
        });
        row(ui, &t("ocr.timeout"), |ui| {
            ui.add(
                egui::DragValue::new(&mut o.llm_timeout_secs)
                    .range(1..=600)
                    .suffix(" s"),
            );
        });
        let models = self.llm_models.clone();
        if !models.is_empty() {
            row(ui, &t("ocr.available"), |ui| {
                egui::ComboBox::from_id_salt("llm_models")
                    .selected_text(t("ocr.pick"))
                    .show_ui(ui, |ui| {
                        for m in &models {
                            ui.selectable_value(&mut o.llm_model, m.clone(), m);
                        }
                    });
            });
        }
        let url = o.llm_url.clone();
        let model = o.llm_model.clone();
        let timeout = o.llm_timeout_secs;
        let api_key = o.llm_api_key.clone();
        crate::h_row(ui, |ui| {
            if ui
                .add_enabled(self.llm_rx.is_none(), egui::Button::new(t("ocr.test")))
                .clicked()
                && let Some(llm) = self.session.services.llm.clone()
            {
                let (tx, rx) = std::sync::mpsc::channel();
                self.llm_rx = Some(rx);
                self.llm_msg = t("ocr.connecting");
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let cfg = screenit_capture::LlmConfig {
                        url,
                        model,
                        api_key,
                        timeout_secs: timeout.min(10),
                    };
                    let _ = tx.send(llm.models(&cfg).map_err(|e| e.to_string()));
                    ctx.request_repaint();
                });
            }
            ui.label(egui::RichText::new(&self.llm_msg).size(11.5).color(MUTED));
        });
    }

    fn speech_form(&mut self, ui: &mut egui::Ui, s: &mut Settings) {
        self.transcription_form(ui, s);
        ui.add_space(12.0);
        let sp = &mut s.speech;
        ui.label(egui::RichText::new("Speech servers").strong());
        ui.label(
            egui::RichText::new(
                "Local servers that speak the OpenAI audio API (whisper.cpp server, Speaches). \
                 Used for subtitles, silence and filler cuts, and narration.",
            )
            .size(11.5)
            .color(MUTED),
        );
        ui.add_space(6.0);
        let field = |ui: &mut egui::Ui, label: &str, v: &mut String, hint: &str| {
            row(ui, label, |ui| {
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(v)
                            .hint_text(hint)
                            .desired_width(320.0),
                    );
                });
            });
        };
        field(
            ui,
            "Speech-to-text URL",
            &mut sp.stt_url,
            "empty or windows = Windows recognizer (basic); or http://localhost:8000/v1",
        );
        field(
            ui,
            "Speech-to-text model",
            &mut sp.stt_model,
            "e.g. whisper-1",
        );
        field(
            ui,
            "Spoken language",
            &mut sp.stt_language,
            "empty = detect, or en / ar",
        );
        field(
            ui,
            "Text-to-speech URL",
            &mut sp.tts_url,
            "empty or windows = Windows voice",
        );
        field(ui, "Text-to-speech model", &mut sp.tts_model, "e.g. tts-1");
        field(ui, "Voice", &mut sp.tts_voice, "e.g. alloy");
        row(ui, "API key", |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut sp.api_key)
                        .password(true)
                        .hint_text("optional")
                        .desired_width(320.0),
                );
            });
        });
        row(ui, "Timeout", |ui| {
            ui.add(
                egui::DragValue::new(&mut sp.timeout_secs)
                    .range(1..=1800)
                    .suffix(" s"),
            );
        });
        let cfg = sp.stt_config();
        crate::h_row(ui, |ui| {
            if ui
                .add_enabled(
                    self.speech_rx.is_none(),
                    egui::Button::new("Test connection"),
                )
                .clicked()
                && let Some(llm) = self.session.services.llm.clone()
            {
                let (tx, rx) = std::sync::mpsc::channel();
                self.speech_rx = Some(rx);
                self.speech_msg = t("ocr.connecting");
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let cfg = screenit_capture::LlmConfig {
                        url: cfg.url,
                        model: cfg.model,
                        api_key: cfg.api_key,
                        timeout_secs: cfg.timeout_secs.min(10),
                    };
                    let _ = tx.send(llm.models(&cfg).map(|m| m.len()).map_err(|e| e.to_string()));
                    ctx.request_repaint();
                });
            }
            ui.label(
                egui::RichText::new(&self.speech_msg)
                    .size(11.5)
                    .color(MUTED),
            );
        });
    }

    /// Which transcriber to use, and the built-in Whisper models.
    fn transcription_form(&mut self, ui: &mut egui::Ui, s: &mut Settings) {
        const ENGINES: [(&str, &str); 4] = [
            ("auto", "Automatic"),
            ("whisper", "Built-in Whisper (best, offline)"),
            ("windows", "Windows recognizer (basic)"),
            ("server", "Speech server (below)"),
        ];
        let sp = &mut s.speech;
        ui.label(egui::RichText::new("Transcription").strong());
        ui.label(
            egui::RichText::new(
                "Automatic uses the speech server when its URL is set, otherwise built-in Whisper \
                 once a model is downloaded, otherwise the Windows recognizer.",
            )
            .size(11.5)
            .color(MUTED),
        );
        ui.add_space(6.0);
        row(ui, "Transcribe with", |ui| {
            let cur = ENGINES
                .iter()
                .find(|(k, _)| sp.stt_engine.eq_ignore_ascii_case(k))
                .map_or("Automatic", |(_, l)| *l);
            egui::ComboBox::from_id_salt("stt_engine")
                .selected_text(cur)
                .width(260.0)
                .show_ui(ui, |ui| {
                    for (k, l) in ENGINES {
                        if ui.selectable_label(sp.stt_engine == k, l).clicked() {
                            sp.stt_engine = k.to_string();
                        }
                    }
                });
        });
        if self.model_dl {
            self.poll_model_download(ui.ctx());
        }
        let models: Vec<(String, u64, String, bool)> = self
            .session
            .services
            .stt_local
            .as_ref()
            .map(|l| l.models())
            .unwrap_or_default()
            .into_iter()
            .map(|m| (m.name, m.size_mb, m.note, m.installed))
            .collect();
        if models.is_empty() {
            return;
        }
        row(ui, "Whisper model", |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let label = |m: &(String, u64, String, bool)| {
                    format!(
                        "{} - {} MB, {}{}",
                        m.0,
                        m.1,
                        m.2,
                        if m.3 { " (downloaded)" } else { "" }
                    )
                };
                let cur = models
                    .iter()
                    .find(|m| m.0 == sp.whisper_model)
                    .map_or_else(|| sp.whisper_model.clone(), label);
                egui::ComboBox::from_id_salt("whisper_model")
                    .selected_text(cur)
                    .width(300.0)
                    .show_ui(ui, |ui| {
                        for m in &models {
                            if ui
                                .selectable_label(sp.whisper_model == m.0, label(m))
                                .clicked()
                            {
                                sp.whisper_model = m.0.clone();
                            }
                        }
                    });
                let have = models.iter().any(|m| m.0 == sp.whisper_model && m.3);
                if !have
                    && ui
                        .add_enabled(!self.model_dl, egui::Button::new("Download"))
                        .on_hover_text("One-time download from Hugging Face; then works offline")
                        .clicked()
                {
                    match self.session.dispatch(
                        "speech.model.download",
                        &json!({ "model": sp.whisper_model }),
                    ) {
                        Ok(_) => {
                            self.model_dl = true;
                            self.model_msg = format!("Downloading {}...", sp.whisper_model);
                        }
                        Err(e) => self.model_msg = e.to_string(),
                    }
                }
                if have && !self.model_dl {
                    ui.label(egui::RichText::new("Ready").color(theme::ACCENT2));
                }
            });
        });
        if !self.model_msg.is_empty() {
            ui.label(egui::RichText::new(&self.model_msg).size(11.5).color(MUTED));
        }
    }

    fn poll_model_download(&mut self, ctx: &egui::Context) {
        ctx.request_repaint_after(std::time::Duration::from_millis(300));
        let Ok(st) = self.session.dispatch("tutor.status", &json!({})) else {
            return;
        };
        if st["running"].as_bool().unwrap_or(false) {
            let (d, t) = (
                st["progress_done"].as_u64().unwrap_or(0),
                st["progress_total"].as_u64().unwrap_or(0),
            );
            if t > 0 {
                self.model_msg = format!("Downloading... {d} of {t} MB");
            }
            return;
        }
        self.model_dl = false;
        self.model_msg = match st["error"].as_str() {
            Some(e) => format!("Download failed: {e}"),
            None => "Downloaded. Transcribe now uses built-in Whisper.".into(),
        };
    }

    /// Collect finished background jobs (connection test, OCR).
    pub(crate) fn poll_ocr_jobs(&mut self) {
        if let Some(rx) = &self.speech_rx
            && let Ok(r) = rx.try_recv()
        {
            self.speech_rx = None;
            self.speech_msg = match r {
                Ok(n) => tf("ocr.connected", &[("n", &n.to_string())]),
                Err(e) => tf("ocr.failed", &[("error", &e)]),
            };
        }
        if let Some(rx) = &self.llm_rx
            && let Ok(r) = rx.try_recv()
        {
            self.llm_rx = None;
            match r {
                Ok(models) => {
                    self.llm_msg = tf("ocr.connected", &[("n", &models.len().to_string())]);
                    self.llm_models = models;
                }
                Err(e) => self.llm_msg = tf("ocr.failed", &[("error", &e)]),
            }
        }
        if let Some(rx) = &self.secret_rx
            && let Ok(r) = rx.try_recv()
        {
            self.secret_rx = None;
            self.status = match r {
                Ok(scan) if scan.found.is_empty() => scan
                    .warning
                    .map(|w| tf("status.hide_failed", &[("error", &w)]))
                    .unwrap_or_else(|| t("status.no_secrets")),
                Ok(scan) => {
                    let n = scan.found.len();
                    let rects: Vec<[i32; 4]> = scan
                        .found
                        .iter()
                        .map(|f| [f.rect.x, f.rect.y, f.rect.w as i32, f.rect.h as i32])
                        .collect();
                    let mode = self.session.settings.privacy.mode.clone();
                    // `run` (not a raw dispatch) so the canvas redraws. A raw dispatch adds the
                    // blur objects and the status says they were hidden, but the picture stays.
                    if self
                        .run("editor.redact.apply", json!({"rects": rects, "mode": mode}))
                        .is_some()
                    {
                        tf("status.hid_secrets", &[("n", &n.to_string())])
                    } else {
                        self.status.clone()
                    }
                }
                Err(e) => tf("status.hide_failed", &[("error", &e)]),
            };
        }
        if let Some(rx) = &self.ocr_rx
            && let Ok(r) = rx.try_recv()
        {
            self.ocr_rx = None;
            match r {
                Ok(out) => {
                    let text = out.text();
                    let n = text.chars().count();
                    if let Some(cb) = &self.session.services.clipboard {
                        let _ = cb.set_text(&text);
                    }
                    if n == 0 {
                        self.status = t("status.no_text");
                    } else {
                        let saved = self.session.store_text(&text).is_ok();
                        self.status = tf(
                            "status.copied_text",
                            &[("n", &n.to_string()), ("engine", out.engine)],
                        );
                        self.toast = Some(crate::toast::Notice::copied(&text, saved));
                    }
                }
                Err(e) => self.status = tf("status.ocr_failed", &[("error", &e)]),
            }
        }
    }

    /// Find secrets in the open document on a worker thread, then cover them with editable
    /// blur objects (one undo step).
    pub(crate) fn hide_document_secrets(&mut self, ctx: &egui::Context) {
        let Some(doc) = self.session.doc.as_ref() else {
            return;
        };
        if self.secret_rx.is_some() {
            return;
        }
        let image = screenit_compose::flatten(doc);
        let job = self.session.secret_scan(Vec::new(), None);
        let (tx, rx) = std::sync::mpsc::channel();
        self.secret_rx = Some(rx);
        self.status = t("status.hiding");
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job.run(&image).map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
    }

    /// Recognise the text in the open document on a worker thread and copy it to the clipboard.
    pub(crate) fn grab_document_text(&mut self, ctx: &egui::Context) {
        let Some(doc) = self.session.doc.as_ref() else {
            return;
        };
        if self.ocr_rx.is_some() {
            return;
        }
        let image = screenit_compose::flatten(doc);
        self.start_ocr(ctx, image);
    }

    /// The text overlay picked an area (or a window): read its text and copy it, no editor.
    pub(crate) fn finish_text_pick(
        &mut self,
        ctx: &egui::Context,
        frozen: &screenit_capture::FrozenScreen,
        sel: Option<screenit_capture::Selection>,
    ) {
        use screenit_capture::{ScreenSource, Selection};
        let rect = match sel {
            Some(Selection::Region { rect }) => Some(rect),
            Some(Selection::Window { id }) => frozen
                .windows_snapshot()
                .iter()
                .find(|w| w.id == id)
                .map(|w| w.rect),
            _ => None,
        };
        if let Some(r) = rect.filter(|r| !r.is_empty()) {
            match frozen.grab(r) {
                Ok(image) => self.start_ocr(ctx, image),
                Err(e) => self.status = tf("status.ocr_failed", &[("error", &e.to_string())]),
            }
        }
        if self.tray {
            self.settle_after_capture();
        } else {
            self.restore_window(ctx);
        }
    }

    fn start_ocr(&mut self, ctx: &egui::Context, image: screenit_raster::Raster) {
        if self.ocr_rx.is_some() {
            return;
        }
        let job = self.session.ocr_job(None);
        let (tx, rx) = std::sync::mpsc::channel();
        self.ocr_rx = Some(rx);
        self.status = t("status.recognising");
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job.run(&image).map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
    }

    pub(crate) fn open_settings(&mut self, ctx: &egui::Context) {
        self.enter_view(ctx, View::Settings);
    }
}
