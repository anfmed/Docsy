#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui;
use hayro::hayro_syntax::Pdf;
use std::path::PathBuf;

#[derive(Default)]
struct Viewer {
    path: Option<PathBuf>,
    pdf: Option<Pdf>,
    text: String,
    panels: docsy::about::Panels,
    password: String,
    locked: Option<PathBuf>,
    doc: Vec<docsy::docx::Para>,
    shaper: Option<docsy::shape::Shaper>,
    blocks: Vec<egui::TextureHandle>,
    thumbs: std::collections::HashMap<usize, egui::TextureHandle>,
    page: usize,
    zoom: f32,
    dark: bool,
    tex: Option<egui::TextureHandle>,
}

impl Viewer {
    fn open(&mut self, path: PathBuf) {
        self.open_with(path, String::new());
    }

    fn open_with(&mut self, path: PathBuf, password: String) {
        *self = Viewer { zoom: 1.25, dark: self.dark, panels: std::mem::take(&mut self.panels), password, ..Default::default() };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let result = match ext.as_str() {
            "docx" => docsy::docx::read(&path).map_err(|e| e.to_string()).map(|d| self.doc = d),
            "pdf" => std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| docsy::open_pdf(b, &self.password))
                .map(|p| self.pdf = Some(p)),
            _ => Err("Only PDF and DOCX are supported".into()),
        };
        match result {
            Ok(()) => self.path = Some(path),
            Err(e) => {
                self.text = e;
                self.locked = (ext == "pdf").then_some(path);
            }
        }
    }

    fn edit(&self, ctx: &egui::Context) {
        let Some(path) = &self.path else { return };
        let name = format!("docsy-edit{}", std::env::consts::EXE_SUFFIX);
        let started = std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe.with_file_name(name)).arg(path).env("DOCSY_PASSWORD", &self.password).spawn());
        if started.is_ok() {
            // Close the viewer so only the editor uses RAM.
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for Viewer {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone())) {
            self.open(p);
        }
        // DOCX is shown 30 paragraphs at a time to keep memory low.
        let count = self.pdf.as_ref().map_or(self.doc.len().div_ceil(30), |p| p.pages().len());
        let (mut page, mut zoom, mut dark) = (self.page, self.zoom, self.dark);
        ctx.input(|i| {
            if i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::PageDown) {
                page += 1;
            }
            if i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::PageUp) {
                page = page.saturating_sub(1);
            }
        });
        egui::TopBottomPanel::top("bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("\u{1f4c2} Open").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Documents", &["pdf", "docx"]).pick_file() {
                        self.open(p);
                    }
                }
                if count > 0 {
                    if ui.button("\u{25c0}").clicked() {
                        page = page.saturating_sub(1);
                    }
                    ui.label(format!("{} / {}", self.page + 1, count));
                    if ui.button("\u{25b6}").clicked() {
                        page += 1;
                    }
                    if ui.button("-").clicked() {
                        zoom /= 1.2;
                    }
                    if ui.button("+").clicked() {
                        zoom *= 1.2;
                    }
                    ui.checkbox(&mut dark, "Night");
                    if (self.pdf.is_some() || !self.doc.is_empty()) && ui.button("\u{270f} Edit").clicked() {
                        self.edit(ctx);
                    }
                }
                self.panels.bar(ui);
            });
        });
        if let Some(pdf) = self.pdf.as_ref().filter(|_| count > 1) {
            let thumbs = &mut self.thumbs;
            egui::SidePanel::left("pages").exact_width(140.0).resizable(false).show(ctx, |ui| {
                egui::ScrollArea::vertical().show_rows(ui, 170.0, count, |ui, rows| {
                    // Only thumbnails on screen stay in memory.
                    thumbs.retain(|i, _| rows.contains(i));
                    for i in rows {
                        let tex = thumbs.entry(i).or_insert_with(|| {
                            let (w, h) = pdf.pages()[i].render_dimensions();
                            let img = docsy::draw(pdf, i, (110.0 / w).min(150.0 / h), false);
                            ctx.load_texture(format!("thumb{i}"), img, Default::default())
                        });
                        ui.allocate_ui(egui::vec2(120.0, 170.0), |ui| {
                            ui.vertical_centered(|ui| {
                                let image = egui::Image::new((tex.id(), tex.size_vec2())).sense(egui::Sense::click());
                                if ui.add(image).clicked() {
                                    page = i;
                                }
                                ui.small(format!("{}", i + 1));
                            });
                        });
                    }
                });
            });
        }
        self.panels.show(ctx);
        page = page.min(count.saturating_sub(1));
        if (page, zoom, dark) != (self.page, self.zoom, self.dark) {
            (self.page, self.zoom, self.dark, self.tex) = (page, zoom, dark, None);
            self.blocks.clear();
        }
        if let (None, Some(pdf)) = (&self.tex, &self.pdf) {
            if !pdf.pages().is_empty() {
                let img = docsy::draw(pdf, self.page, self.zoom, self.dark);
                self.tex = Some(ctx.load_texture("page", img, Default::default()));
            }
        }
        if self.blocks.is_empty() && !self.doc.is_empty() {
            let shaper = self.shaper.get_or_insert_with(Default::default);
            let ink = if self.dark { [225, 225, 225] } else { [20, 20, 20] };
            for (i, para) in self.doc.iter().skip(self.page * 30).take(30).enumerate() {
                let img = shaper.render(para, 760, self.zoom / 1.25, ink);
                self.blocks.push(ctx.load_texture(format!("para{i}"), img, Default::default()));
            }
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::both().show(ui, |ui| match &self.tex {
                Some(t) => {
                    ui.image((t.id(), t.size_vec2()));
                }
                None if !self.doc.is_empty() => {
                    // Day mode draws dark text on a white sheet.
                    let paper = if self.dark { ui.visuals().panel_fill } else { egui::Color32::WHITE };
                    egui::Frame::none().fill(paper).inner_margin(24.0).show(ui, |ui| {
                        for t in &self.blocks {
                            ui.image((t.id(), t.size_vec2()));
                        }
                    });
                }
                None if self.text.is_empty() => {
                    ui.label("Drop a PDF or DOCX here");
                }
                None => {
                    ui.label(&self.text);
                    if let Some(path) = self.locked.clone() {
                        ui.add(egui::TextEdit::singleline(&mut self.password).password(true).hint_text("Password"));
                        if ui.button("Unlock").clicked() {
                            let password = std::mem::take(&mut self.password);
                            self.open_with(path, password);
                        }
                    }
                }
            });
        });
    }
}

fn main() -> eframe::Result {
    let mut app = Viewer { zoom: 1.25, ..Default::default() };
    if let Some(p) = std::env::args_os().nth(1) {
        app.open(p.into());
    }
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).unwrap_or_default().to_rgba8();
    let icon = egui::IconData { width: icon.width(), height: icon.height(), rgba: icon.into_raw() };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_icon(icon).with_inner_size([1100.0, 750.0]),
        ..Default::default()
    };
    eframe::run_native("Docsy", options, Box::new(|cc| {
        docsy::theme(&cc.egui_ctx);
        Ok(Box::new(app))
    }))
}
