#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use docsy::extra;
use docsy::markup::{self, Tool};
use docsy::textedit::{self, Item};
use eframe::egui;
use lopdf::{Document, Object};

struct Editor {
    doc: Document,
    undo: Vec<Document>,
    page: u32,
    tex: Option<egui::TextureHandle>,
    status: String,
    mark: String,
    replacement: String,
    recognised: Option<String>,
    secret: String,
    tool: Tool,
    stroke: Vec<egui::Pos2>,
    scale: f32,
    items: Vec<Item>,
    fields: Vec<(String, String)>,
}

impl Editor {
    fn change(&mut self, f: impl FnOnce(&mut Document, u32)) {
        if self.undo.len() == 10 {
            self.undo.remove(0);
        }
        self.undo.push(self.doc.clone());
        f(&mut self.doc, self.page);
        self.tex = None;
    }
}

impl Editor {
    fn organise(&mut self, f: impl FnOnce(&mut Document, u32) -> Result<u32, Box<dyn std::error::Error>>) {
        let mut result = Ok(self.page);
        self.change(|d, p| result = f(d, p));
        match result {
            Ok(page) => self.page = page,
            Err(err) => self.status = err.to_string(),
        }
    }
}

struct DocxEditor {
    source: std::path::PathBuf,
    parts: Vec<String>,
    status: String,
}

impl eframe::App for DocxEditor {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::TopBottomPanel::top("bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Save as").clicked() {
                    if let Some(out) = rfd::FileDialog::new().add_filter("Word", &["docx"]).save_file() {
                        self.status = extra::save_docx(&self.source, &out, &self.parts)
                            .map_or_else(|err| err.to_string(), |_| "Saved".into());
                    }
                }
                ui.label(&self.status);
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            // Only visible rows are laid out, so long documents stay light.
            let count = self.parts.len() / 2;
            egui::ScrollArea::vertical().show_rows(ui, 24.0, count, |ui, rows| {
                for i in rows {
                    ui.add(egui::TextEdit::singleline(&mut self.parts[i * 2 + 1]).desired_width(f32::INFINITY));
                }
            });
        });
    }
}

fn rotate(doc: &mut Document, page: u32) {
    let Some(&id) = doc.get_pages().get(&page) else { return };
    // Rotation can be inherited from a parent node.
    let mut node = Some(id);
    let mut angle = 0;
    for _ in 0..32 {
        let Some(dict) = node.and_then(|n| doc.get_dictionary(n).ok()) else { break };
        if let Ok(a) = dict.get(b"Rotate").and_then(|o| o.as_i64()) {
            angle = a;
            break;
        }
        node = dict.get(b"Parent").and_then(|o| o.as_reference()).ok();
    }
    if let Ok(dict) = doc.get_object_mut(id).and_then(|o| o.as_dict_mut()) {
        dict.set("Rotate", Object::Integer((angle + 90) % 360));
    }
}

impl eframe::App for Editor {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let count = self.doc.get_pages().len() as u32;
        self.page = self.page.clamp(1, count.max(1));
        egui::TopBottomPanel::top("bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("<").clicked() {
                    self.page = self.page.saturating_sub(1).max(1);
                    self.tex = None;
                }
                ui.label(format!("{} / {}", self.page, count));
                if ui.button(">").clicked() {
                    self.page = (self.page + 1).min(count);
                    self.tex = None;
                }
                if ui.button("Rotate").clicked() {
                    self.change(rotate);
                }
                if ui.add_enabled(count > 1, egui::Button::new("Delete page")).clicked() {
                    self.change(|d, p| d.delete_pages(&[p]));
                }
                if ui.button("Undo").clicked() {
                    if let Some(d) = self.undo.pop() {
                        self.doc = d;
                        self.tex = None;
                    }
                }
                if ui.button("Save as (compressed)").clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).save_file() {
                        let mut out = self.doc.clone();
                        out.prune_objects();
                        out.compress();
                        self.status = match out.save(path) {
                            Ok(_) => "Saved".into(),
                            Err(e) => e.to_string(),
                        };
                    }
                }
                ui.label(&self.status);
            });
        });
        if self.tex.is_none() && count > 0 {
            self.fields = docsy::tools::text_fields(&self.doc);
            self.items = textedit::items(&self.doc, self.page).unwrap_or_default();
            let mut bytes = Vec::new();
            let pdf = self
                .doc
                .clone()
                .save_to(&mut bytes)
                .map_err(|e| e.to_string())
                .and_then(|_| docsy::open_pdf(bytes, ""));
            match pdf {
                Ok(pdf) => {
                    let index = (self.page.clamp(1, pdf.pages().len() as u32) - 1) as usize;
                    let img = docsy::draw(&pdf, index, 1.25, false);
                    self.scale = pdf.pages()[index].render_dimensions().0 / img.size[0] as f32;
                    self.tex = Some(ctx.load_texture("page", img, Default::default()));
                }
                Err(e) => self.status = e,
            }
        }
        egui::TopBottomPanel::bottom("tools").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Merge PDFs").clicked() {
                    if let Some(files) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).pick_files() {
                        match files.iter().map(Document::load).collect::<Result<Vec<_>, _>>() {
                            Ok(mut more) => self.change(|d, _| {
                                more.insert(0, d.clone());
                                *d = docsy::ops::merge(more);
                            }),
                            Err(err) => self.status = err.to_string(),
                        }
                    }
                }
                if ui.button("Extract page").clicked() {
                    self.status = save(docsy::ops::extract(&self.doc, self.page));
                }
                ui.add(egui::TextEdit::singleline(&mut self.secret).password(true).hint_text("Password").desired_width(110.0));
                if ui.button("Save locked").clicked() {
                    self.status = match docsy::lock::lock(&self.doc, &self.secret) {
                        Ok(locked) => save(locked),
                        Err(err) => err.to_string(),
                    };
                }
                if ui.button("Export").clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Word or Markdown", &["docx", "md"]).save_file() {
                        self.status = match docsy::tools::export(&self.doc, &path) {
                            Ok(()) => "Exported".into(),
                            Err(err) => err.to_string(),
                        };
                    }
                }
                if ui.button("Add note").clicked() {
                    let text = self.mark.clone();
                    self.change(|d, p| {
                        let _ = docsy::tools::add_note(d, p, &text);
                    });
                    self.status = "Note added. Save to keep it".into();
                }
                if ui.button("Find").clicked() {
                    match docsy::tools::search(&self.doc, &self.mark).into_iter().find(|&p| p > self.page)
                        .or_else(|| docsy::tools::search(&self.doc, &self.mark).first().copied()) {
                        Some(p) => (self.page, self.tex) = (p, None),
                        None => self.status = "Not found".into(),
                    }
                }
                ui.add(egui::TextEdit::singleline(&mut self.mark).desired_width(160.0));
                if ui.button("Watermark").clicked() {
                    let text = self.mark.clone();
                    let mut result = Ok(());
                    self.change(|d, _| result = docsy::ops::watermark(d, &text));
                    self.status = result.err().unwrap_or_default();
                }
            });
        });
        egui::SidePanel::left("side").resizable(false).show(ctx, |ui| {
            ui.heading("Pages");
            if ui.button("\u{2b06} Move earlier").clicked() {
                self.organise(|d, p| extra::move_page(d, p, false));
            }
            if ui.button("\u{2b07} Move later").clicked() {
                self.organise(|d, p| extra::move_page(d, p, true));
            }
            if ui.button("Blank page after").clicked() {
                self.organise(|d, p| extra::blank_after(d, p).map(|_| p + 1));
            }
            if ui.button("Number pages").clicked() {
                self.organise(|d, p| extra::number_pages(d).map(|_| p));
            }
            if ui.button("OCR this page").clicked() {
                self.recognised = Some(extra::ocr(&self.doc, self.page).unwrap_or_else(|err| err.to_string()));
            }
            ui.separator();
            ui.label("Find: use the box below");
            ui.add(egui::TextEdit::singleline(&mut self.replacement).hint_text("Replace with"));
            if ui.button("Replace all").clicked() {
                let (find, with) = (self.mark.clone(), self.replacement.clone());
                let mut result = Ok(0);
                self.change(|d, _| result = extra::replace_all(d, &find, &with));
                self.status = result.map_or_else(|err| err.to_string(), |n| format!("{n} changed"));
            }
            ui.separator();
            ui.heading("Tools");
            for (tool, label) in [(Tool::View, "View"), (Tool::Highlight, "Highlight"),
                (Tool::Draw, "Draw / Sign"), (Tool::Redact, "Redact"), (Tool::Text, "Edit text / images"), (Tool::Form, "Fill form"), (Tool::Write, "Add text / বাংলা")] {
                ui.selectable_value(&mut self.tool, tool, label);
            }
            if self.tool == Tool::Redact {
                ui.small("Turns the page into an image.\nText on it can no longer be selected.");
            }
        });
        if self.tool == Tool::Text {
            let mut action = None;
            let (mut moved, mut replaced) = (None, None);
            egui::SidePanel::right("items").default_width(280.0).show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if self.items.is_empty() {
                        ui.label("No editable text or images on this page.");
                    }
                    for item in &mut self.items {
                        ui.horizontal(|ui| match item {
                            Item::Text(at, text) => {
                                if ui.button("Apply").clicked() {
                                    action = Some((*at, Some(text.clone())));
                                }
                                ui.text_edit_singleline(text);
                            }
                            Item::Image(at) => {
                                ui.label("Image");
                                for (label, dx, dy, scale) in [("\u{2b05}", -10.0, 0.0, 1.0), ("\u{27a1}", 10.0, 0.0, 1.0),
                                    ("\u{2b06}", 0.0, 10.0, 1.0), ("\u{2b07}", 0.0, -10.0, 1.0), ("\u{2795}", 0.0, 0.0, 1.1), ("\u{2796}", 0.0, 0.0, 0.9)] {
                                    if ui.button(label).clicked() {
                                        moved = Some((*at, dx, dy, scale));
                                    }
                                }
                                if ui.button("Replace").clicked() {
                                    if let Some(file) = rfd::FileDialog::new().add_filter("Picture", &["png", "jpg", "jpeg"]).pick_file() {
                                        replaced = Some((*at, file));
                                    }
                                }
                                if ui.button("Delete").clicked() {
                                    action = Some((*at, None));
                                }
                            }
                        });
                    }
                });
            });
            if moved.is_some() || replaced.is_some() {
                let mut result = Ok(());
                self.change(|d, page| {
                    if let Some((at, dx, dy, s)) = moved {
                        result = textedit::move_image(d, page, at, dx, dy, s);
                    } else if let Some((at, file)) = replaced {
                        result = textedit::replace_image(d, page, at, &file);
                    }
                });
                self.status = result.err().map(|e| e.to_string()).unwrap_or_default();
                ctx.request_repaint();
            }
            if let Some((at, text)) = action {
                let mut result = Ok(());
                self.change(|d, page| {
                    result = match text {
                        Some(t) => textedit::replace_text(d, page, at, &t),
                        None => textedit::delete_image(d, page, at),
                    }
                });
                self.status = result.err().map(|e| e.to_string()).unwrap_or_default();
                ctx.request_repaint();
            }
        }
        if self.tool == Tool::Form {
            let mut filled = None;
            egui::SidePanel::right("form").default_width(280.0).show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if self.fields.is_empty() {
                        ui.label("No text fields in this PDF.");
                    }
                    for (name, value) in &mut self.fields {
                        ui.label(name.as_str());
                        ui.text_edit_singleline(value);
                        if ui.button("Apply").clicked() {
                            filled = Some((name.clone(), value.clone()));
                        }
                    }
                });
            });
            if let Some((name, value)) = filled {
                self.change(|d, _| {
                    docsy::tools::fill_field(d, &name, &value);
                });
                self.status = "Field saved in the document. The preview may not show it".into();
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.status = save(self.doc.clone());
        }
        if !ctx.wants_keyboard_input() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
            if let Some(d) = self.undo.pop() {
                (self.doc, self.tex) = (d, None);
            }
        }
        if let Some(text) = &mut self.recognised {
            let mut open = true;
            egui::Window::new("Recognised text").open(&mut open).show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| ui.text_edit_multiline(text));
            });
            if !open {
                self.recognised = None;
            }
        }
        let mut finished = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::both().drag_to_scroll(self.tool == Tool::View).show(ui, |ui| {
                let Some(t) = &self.tex else { return };
                let r = ui.add(egui::Image::new((t.id(), t.size_vec2())).sense(egui::Sense::drag()));
                if matches!(self.tool, Tool::View | Tool::Text | Tool::Form) {
                    return;
                }
                if let (true, Some(p)) = (r.dragged(), r.interact_pointer_pos()) {
                    self.stroke.push(r.rect.clamp(p) - r.rect.min.to_vec2());
                }
                let shown: Vec<egui::Pos2> = self.stroke.iter().map(|p| *p + r.rect.min.to_vec2()).collect();
                if let (Some(&a), Some(&b)) = (shown.first(), shown.last()) {
                    let line = egui::Stroke::new(2.0, egui::Color32::from_rgb(79, 110, 247));
                    if self.tool == Tool::Draw {
                        ui.painter().add(egui::Shape::line(shown, line));
                    } else {
                        ui.painter().rect_stroke(egui::Rect::from_two_pos(a, b), 0.0, line);
                    }
                }
                finished = r.drag_stopped();
            });
        });
        if finished {
            let scale = self.scale;
            let points: Vec<(f32, f32)> = std::mem::take(&mut self.stroke).iter().map(|p| (p.x * scale, p.y * scale)).collect();
            if points.len() > 1 {
                let tool = self.tool;
                let mark = self.mark.clone();
                let mut result = Ok(());
                self.change(|d, page| {
                    result = match tool {
                        Tool::Write => extra::write_text(d, page, points[0], points[points.len() - 1], &mark),
                        Tool::Redact => markup::redact(d, page, points[0], points[points.len() - 1]),
                        _ => markup::mark(d, page, tool, &points),
                    }
                });
                self.status = result.err().map(|e| e.to_string()).unwrap_or_default();
                ctx.request_repaint();
            }
        }
    }
}

fn save(mut doc: Document) -> String {
    let Some(path) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).save_file() else { return String::new() };
    if !doc.is_encrypted() {
        doc.compress();
    }
    match doc.save(path) {
        Ok(_) => "Saved".into(),
        Err(e) => e.to_string(),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("usage: docsy-edit file.pdf")?;
    if std::path::Path::new(&path).extension().is_some_and(|x| x.eq_ignore_ascii_case("docx")) {
        let app = DocxEditor { parts: extra::load_docx(path.as_ref())?, source: path.into(), status: String::new() };
        eframe::run_native("Docsy Editor", Default::default(), Box::new(|cc| {
            docsy::theme(&cc.egui_ctx);
            Ok(Box::new(app))
        }))?;
        return Ok(());
    }
    let password = std::env::var("DOCSY_PASSWORD").unwrap_or_default();
    let doc = docsy::lock::load(path.as_ref(), &password)?;
    let app = Editor { doc, undo: Vec::new(), page: 1, tex: None, status: String::new(), mark: "CONFIDENTIAL".into(), tool: Tool::View, stroke: Vec::new(), scale: 1.0, items: Vec::new(), fields: Vec::new(), replacement: String::new(), recognised: None, secret: password };
    eframe::run_native("Docsy Editor", Default::default(), Box::new(|cc| {
        docsy::theme(&cc.egui_ctx);
        Ok(Box::new(app))
    }))?;
    Ok(())
}
