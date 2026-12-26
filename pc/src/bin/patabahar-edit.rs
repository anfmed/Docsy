#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use eframe::egui;
use lopdf::{Document, Object};

struct Editor {
    doc: Document,
    undo: Vec<Document>,
    page: u32,
    tex: Option<egui::TextureHandle>,
    status: String,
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
            let mut bytes = Vec::new();
            let pdf = self
                .doc
                .clone()
                .save_to(&mut bytes)
                .map_err(|e| e.to_string())
                .and_then(|_| patabahar::open_pdf(bytes));
            match pdf {
                Ok(pdf) => {
                    let index = (self.page.clamp(1, pdf.pages().len() as u32) - 1) as usize;
                    let img = patabahar::draw(&pdf, index, 1.25, false);
                    self.tex = Some(ctx.load_texture("page", img, Default::default()));
                }
                Err(e) => self.status = e,
            }
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::both().show(ui, |ui| {
                if let Some(t) = &self.tex {
                    ui.image((t.id(), t.size_vec2()));
                }
            });
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(1).ok_or("usage: patabahar-edit file.pdf")?;
    let doc = Document::load(path)?;
    let app = Editor { doc, undo: Vec::new(), page: 1, tex: None, status: String::new() };
    eframe::run_native("PataBahar Editor", Default::default(), Box::new(|_| Ok(Box::new(app))))?;
    Ok(())
}
