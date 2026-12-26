#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui;
use hayro::hayro_syntax::Pdf;
use std::path::PathBuf;

#[derive(Default)]
struct Viewer {
    path: Option<PathBuf>,
    pdf: Option<Pdf>,
    text: String,
    page: usize,
    zoom: f32,
    dark: bool,
    tex: Option<egui::TextureHandle>,
}

impl Viewer {
    fn open(&mut self, path: PathBuf) {
        *self = Viewer { zoom: 1.25, dark: self.dark, ..Default::default() };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        let result = match ext.as_str() {
            "docx" => patabahar::docx_text(&path).map(|t| self.text = t),
            "pdf" => std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(patabahar::open_pdf)
                .map(|p| self.pdf = Some(p)),
            _ => Err("Only PDF and DOCX are supported".into()),
        };
        match result {
            Ok(()) => self.path = Some(path),
            Err(e) => self.text = e,
        }
    }

    fn edit(&self, ctx: &egui::Context) {
        let Some(path) = &self.path else { return };
        let name = format!("patabahar-edit{}", std::env::consts::EXE_SUFFIX);
        let started = std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe.with_file_name(name)).arg(path).spawn());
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
        let count = self.pdf.as_ref().map_or(0, |p| p.pages().len());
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
                if ui.button("Open").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Documents", &["pdf", "docx"]).pick_file() {
                        self.open(p);
                    }
                }
                if count > 0 {
                    if ui.button("<").clicked() {
                        page = page.saturating_sub(1);
                    }
                    ui.label(format!("{} / {}", self.page + 1, count));
                    if ui.button(">").clicked() {
                        page += 1;
                    }
                    if ui.button("-").clicked() {
                        zoom /= 1.2;
                    }
                    if ui.button("+").clicked() {
                        zoom *= 1.2;
                    }
                    ui.checkbox(&mut dark, "Night");
                    if ui.button("Edit").clicked() {
                        self.edit(ctx);
                    }
                }
            });
        });
        page = page.min(count.saturating_sub(1));
        if (page, zoom, dark) != (self.page, self.zoom, self.dark) {
            (self.page, self.zoom, self.dark, self.tex) = (page, zoom, dark, None);
        }
        if let (None, Some(pdf)) = (&self.tex, &self.pdf) {
            if !pdf.pages().is_empty() {
                let img = patabahar::draw(pdf, self.page, self.zoom, self.dark);
                self.tex = Some(ctx.load_texture("page", img, Default::default()));
            }
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::both().show(ui, |ui| match &self.tex {
                Some(t) => {
                    ui.image((t.id(), t.size_vec2()));
                }
                None if self.text.is_empty() => {
                    ui.label("Drop a PDF or DOCX here");
                }
                None => {
                    ui.label(&self.text);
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
    eframe::run_native("PataBahar", Default::default(), Box::new(|_| Ok(Box::new(app))))
}
