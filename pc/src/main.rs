#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui;
use hayro::hayro_syntax::Pdf;
use std::path::PathBuf;

#[derive(Default)]
struct Viewer {
    path: Option<PathBuf>,
    converted: Option<PathBuf>,
    converting: Option<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
    pdf: Option<Pdf>,
    text: String,
    panels: docsy::about::Panels,
    password: String,
    query: String,
    found: String,
    letters: Vec<docsy::glyphs::Letter>,
    picked_from: Option<egui::Pos2>,
    selected: Vec<[f32; 4]>,
    marks: Vec<[f32; 4]>,
    light: bool,
    page_text: Option<String>,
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
        *self = Viewer { zoom: 1.25, dark: self.dark, panels: std::mem::take(&mut self.panels), light: self.light, password, ..Default::default() };
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        if ext == "docx" {
            let (send, receive) = std::sync::mpsc::channel();
            let source = path.clone();
            std::thread::spawn(move || {
                let _ = send.send(docsy::office::to_pdf(&source));
            });
            (self.converting, self.path) = (Some(receive), Some(path));
            self.text = "Opening...".into();
            return;
        }
        let result = match ext.as_str() {
"pdf" => std::fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|b| docsy::open_pdf(b, &self.password))
                .map(|p| self.pdf = Some(p)),
            _ => Err("Only PDF and DOCX are supported".into()),
        };
        match result {
            Ok(()) => {
                docsy::brand::remember(&path);
                self.path = Some(path);
            }
            Err(e) => {
                self.text = e;
                self.locked = (ext == "pdf").then_some(path);
            }
        }
    }

    /// Show the converted file, or the built-in DOCX view if conversion failed.
    fn finish_conversion(&mut self, result: Result<PathBuf, String>) {
        let Some(path) = self.path.clone() else { return };
        let opened = match result {
            Ok(pdf) => std::fs::read(&pdf)
                .map_err(|e| e.to_string())
                .and_then(|b| docsy::open_pdf(b, ""))
                .map(|p| (self.pdf, self.converted) = (Some(p), Some(pdf))),
            Err(_) if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("docx")) => {
                docsy::docx::read(&path).map_err(|e| e.to_string()).map(|d| self.doc = d)
            }
            Err(e) => Err(e),
        };
        match opened {
            Ok(()) => {
                self.text.clear();
                docsy::brand::remember(&path);
            }
            Err(e) => (self.text, self.path) = (e, None),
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
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.panels.support(ui);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        self.panels.bar(ui);
                ui.menu_button("View", |ui| {
                    ui.checkbox(&mut dark, "Dark pages");
                    if ui.checkbox(&mut self.light, "Light window").changed() {
                        docsy::themed(ctx, !self.light);
                    }
                    if let Some(pdf) = &self.pdf {
                        if ui.button("Fit width").clicked() {
                            let side = if count > 1 { 190.0 } else { 40.0 };
                            zoom = (ctx.screen_rect().width() - side) / pdf.pages()[self.page].render_dimensions().0;
                            ui.close_menu();
                        }
                        if ui.button("Page text").clicked() {
                            self.page_text = Some(match self.converted.as_ref().or(self.path.as_ref()).map(|p| docsy::lock::load(p, &self.password)) {
                                Some(Ok(d)) => docsy::tools::page_text(&d, self.page as u32 + 1),
                                _ => "Cannot read the text".into(),
                            });
                            ui.close_menu();
                        }
                    }
                });
                    if ui.button("Open").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Documents", &["pdf", "docx"]).pick_file() {
                            self.open(p);
                        }
                    }
                    if count == 0 {
                        return;
                    }
                    let edit = egui::Button::new(egui::RichText::new("Edit").color(egui::Color32::WHITE)).fill(ui.visuals().selection.bg_fill);
                    if ui.add(edit).clicked() {
                        self.edit(ctx);
                    }
                    ui.separator();
                    if ui.button("\u{25c0}").clicked() {
                        page = page.saturating_sub(1);
                    }
                    ui.label(format!("{} / {}", self.page + 1, count));
                    if ui.button("\u{25b6}").clicked() {
                        page += 1;
                    }
                    if ui.button("\u{2212}").clicked() {
                        zoom /= 1.2;
                    }
                    ui.label(format!("{:.0}%", zoom * 100.0));
                    if ui.button("+").clicked() {
                        zoom *= 1.2;
                    }
                    if self.pdf.is_some() {
                        let field = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Search").desired_width(140.0));
                        if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !self.query.is_empty() {
                            let loaded = self.converted.as_ref().or(self.path.as_ref()).and_then(|p| docsy::lock::load(p, &self.password).ok());
                            let hits = loaded.map(|d| docsy::tools::search(&d, &self.query)).unwrap_or_default();
                            self.tex = None;
                            match hits.iter().find(|&&p| p as usize > self.page + 1).or(hits.first()) {
                                Some(&p) => {
                                    page = p as usize - 1;
                                    self.found = format!("{} found", hits.len());
                                }
                                None => self.found = "Not found".into(),
                            }
                        }
                        ui.label(&self.found);
                    }
                    });
                });
            });
            ui.add_space(4.0);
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
        if let Some(receive) = &self.converting {
            match receive.try_recv() {
                Ok(result) => {
                    self.converting = None;
                    self.finish_conversion(result);
                    ctx.request_repaint();
                }
                Err(_) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            }
        }
        if let Some(text) = &self.page_text {
            let mut open = true;
            egui::Window::new("Page text").open(&mut open).default_width(460.0).show(ctx, |ui| {
                if ui.button("Copy all").clicked() {
                    ui.output_mut(|o| o.copied_text = text.clone());
                }
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    ui.add(egui::Label::new(text).selectable(true));
                });
            });
            if !open {
                self.page_text = None;
            }
        }
        ctx.input(|i| {
            zoom *= i.zoom_delta();
            if i.modifiers.command && (i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
                zoom *= 1.2;
            }
            if i.modifiers.command && i.key_pressed(egui::Key::Minus) {
                zoom /= 1.2;
            }
            if i.key_pressed(egui::Key::Home) {
                page = 0;
            }
            if i.key_pressed(egui::Key::End) {
                page = count;
            }
        });
        zoom = zoom.clamp(0.2, 6.0);
        page = page.min(count.saturating_sub(1));
        if (page, zoom, dark) != (self.page, self.zoom, self.dark) {
            (self.page, self.zoom, self.dark, self.tex) = (page, zoom, dark, None);
            self.blocks.clear();
        }
        if let (None, Some(pdf)) = (&self.tex, &self.pdf) {
            if !pdf.pages().is_empty() {
                let img = docsy::draw(pdf, self.page, self.zoom, self.dark);
                self.letters = docsy::glyphs::letters(pdf, self.page);
                self.marks = docsy::glyphs::search(&self.letters, &self.query);
                self.selected.clear();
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
        let mut picked = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::both().drag_to_scroll(false).show(ui, |ui| match &self.tex {
                Some(t) => {
                    let image = egui::Image::new((t.id(), t.size_vec2())).sense(egui::Sense::drag());
                    let r = ui.add(image).on_hover_cursor(egui::CursorIcon::Text);
                    let shown = r.rect;
                    if let Some(pdf) = &self.pdf {
                        let k = shown.width() / pdf.pages()[self.page].render_dimensions().0;
                        if r.drag_started() {
                            self.picked_from = ui.input(|i| i.pointer.press_origin());
                        }
                        if let (Some(start), Some(now)) = (self.picked_from, r.interact_pointer_pos()) {
                            let point = |p: egui::Pos2| ((p.x - shown.min.x) / k, (p.y - shown.min.y) / k);
                            let (text, areas) = docsy::glyphs::select(&self.letters, point(start), point(now));
                            self.selected = areas;
                            if r.drag_stopped() {
                                self.picked_from = None;
                                if !text.is_empty() {
                                    self.found = "Copied".into();
                                    ui.output_mut(|o| o.copied_text = text);
                                }
                            }
                        }
                        let yellow = egui::Color32::from_rgba_unmultiplied(255, 200, 0, 80);
                        let blue = egui::Color32::from_rgba_unmultiplied(79, 110, 247, 70);
                        for (list, color) in [(&self.marks, yellow), (&self.selected, blue)] {
                            for b in list {
                                let area = egui::Rect::from_min_max(shown.min + egui::vec2(b[0], b[1]) * k, shown.min + egui::vec2(b[2], b[3]) * k);
                                ui.painter().rect_filled(area, 1.0, color);
                            }
                        }
                    }
                }
                None if !self.doc.is_empty() => {
                    ui.colored_label(egui::Color32::from_rgb(230, 170, 40), "Simple view: the layout differs from Word. Install Microsoft Word or LibreOffice for the exact layout.");
                    // Day mode draws dark text on a white sheet.
                    let paper = if self.dark { ui.visuals().panel_fill } else { egui::Color32::WHITE };
                    egui::Frame::none().fill(paper).inner_margin(24.0).show(ui, |ui| {
                        for t in &self.blocks {
                            ui.image((t.id(), t.size_vec2()));
                        }
                    });
                }
                None if self.text.is_empty() => {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height().min(600.0) * 0.3);
                        ui.heading("Docsy");
                        ui.label("Drop a PDF or DOCX here, or");
                        ui.add_space(8.0);
                        let open = egui::Button::new(egui::RichText::new("Open a file").size(18.0).color(egui::Color32::WHITE))
                            .fill(ui.visuals().selection.bg_fill).min_size(egui::vec2(180.0, 44.0));
                        if ui.add(open).clicked() {
                            picked = rfd::FileDialog::new().add_filter("Documents", &["pdf", "docx"]).pick_file();
                        }
                        ui.add_space(12.0);
                        for path in docsy::brand::recent() {
                            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                            if ui.link(name).clicked() {
                                picked = Some(path);
                            }
                        }
                    });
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
        if let Some(p) = picked {
            self.open(p);
            ctx.request_repaint();
        }
    }
}

fn main() -> eframe::Result {
    let mut app = Viewer { zoom: 1.25, ..Default::default() };
    if let Some(p) = std::env::args_os().nth(1) {
        app.open(p.into());
    }
    let options = docsy::window([1100.0, 750.0]);
    eframe::run_native("Docsy", options, Box::new(|cc| {
        docsy::theme(&cc.egui_ctx);
        Ok(Box::new(app))
    }))
}
