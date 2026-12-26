#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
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
            ui.heading("Tools");
            for (tool, label) in [(Tool::View, "View"), (Tool::Highlight, "Highlight"),
                (Tool::Draw, "Draw / Sign"), (Tool::Redact, "Redact"), (Tool::Text, "Edit text / images"), (Tool::Form, "Fill form")] {
                ui.selectable_value(&mut self.tool, tool, label);
            }
            if self.tool == Tool::Redact {
                ui.small("Turns the page into an image.\nText on it can no longer be selected.");
            }
        });
        if self.tool == Tool::Text {
            let mut action = None;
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
                                if ui.button("Delete image").clicked() {
                                    action = Some((*at, None));
                                }
                            }
                        });
                    }
                });
            });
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
                let mut result = Ok(());
                self.change(|d, page| {
                    result = match tool {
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
    let password = std::env::var("DOCSY_PASSWORD").unwrap_or_default();
    let doc = docsy::lock::load(path.as_ref(), &password)?;
    let app = Editor { doc, undo: Vec::new(), page: 1, tex: None, status: String::new(), mark: "CONFIDENTIAL".into(), tool: Tool::View, stroke: Vec::new(), scale: 1.0, items: Vec::new(), fields: Vec::new(), secret: password };
    eframe::run_native("Docsy Editor", Default::default(), Box::new(|cc| {
        docsy::theme(&cc.egui_ctx);
        Ok(Box::new(app))
    }))?;
    Ok(())
}
