use docsy::extra::{self, ParaEdit};
use docsy::markup::{self, Tool};
use docsy::textedit::{self, Item};
use egui;
use lopdf::{Document, Object};

struct Editor {
    doc: Document,
    undo: Vec<Vec<u8>>, // saved files: far smaller than whole documents
    page: u32,
    tex: Option<egui::TextureHandle>,
    status: String,
    mark: String,
    replacement: String,
    recognised: Option<String>,
    job: Option<std::sync::mpsc::Receiver<Done>>,
    title: String,
    range: String,
    line: Option<(String, Vec<[f32; 4]>)>,
    remove_old: bool,
    preview: Option<hayro::hayro_syntax::Pdf>,
    thumbs: std::collections::HashMap<u32, egui::TextureHandle>,
    secret: String,
    tool: Tool,
    stroke: Vec<egui::Pos2>,
    scale: f32,
    items: Vec<Item>,
    fields: Vec<(String, String)>,
}

impl Editor {
    /// Run slow work off the UI thread.
    fn start(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Done + Send + 'static) {
        let (send, receive) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send(work());
            ctx.request_repaint();
        });
        self.job = Some(receive);
    }

    fn change(&mut self, f: impl FnOnce(&mut Document, u32)) {
        if self.undo.len() == 10 {
            self.undo.remove(0);
        }
        let mut saved = Vec::new();
        if self.doc.clone().save_to(&mut saved).is_ok() {
            saved.shrink_to_fit();
            self.undo.push(saved);
        }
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

enum Done {
    Text(Result<String, String>),
    Scan(Result<Document, String>),
}

/// Signing runs in docsy-cli, so the editor never loads the cryptography library.
fn sign_with_cli(doc: &Document, cert: &std::path::Path, password: &str) -> Result<Vec<u8>, String> {
    let base = std::env::temp_dir().join(format!("docsy-sign-{}", std::process::id()));
    let (input, output) = (base.with_extension("in.pdf"), base.with_extension("out.pdf"));
    doc.clone().save(&input).map_err(|e| e.to_string())?;
    let cli = std::env::current_exe().map_err(|e| e.to_string())?
        .with_file_name(format!("docsy-cli{}", std::env::consts::EXE_SUFFIX));
    let mut command = std::process::Command::new(cli);
    command.arg("sign").args([&input, &cert.to_path_buf(), &output]).env("DOCSY_CERT_PASSWORD", password);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console window
    let result = command.output();
    let _ = std::fs::remove_file(&input);
    let result = result.map_err(|e| e.to_string())?;
    let signed = std::fs::read(&output).map_err(|_| String::from_utf8_lossy(&result.stderr).into_owned());
    let _ = std::fs::remove_file(&output);
    signed
}

struct DocxEditor {
    source: std::path::PathBuf,
    parts: Vec<String>,
    status: String,
}

impl docsy::host::App for DocxEditor {
    fn update(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Save as").clicked() {
                    if let Some(out) = rfd::FileDialog::new().add_filter("Word", &["docx"]).save_file() {
                        self.status = extra::save_docx(&self.source, &out, &self.parts)
                            .map_or_else(|err| err.to_string(), |_| "Saved".into());
                    }
                }
                            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            // Only visible rows are laid out, so long documents stay light.
            let count = self.parts.len() / 2;
            let mut action = None;
            egui::ScrollArea::vertical().show_rows(ui, 24.0, count, |ui, rows| {
                for i in rows {
                    ui.horizontal(|ui| {
                        for (label, edit) in [("B", ParaEdit::Bold), ("I", ParaEdit::Italic), ("\u{2795}", ParaEdit::AddAfter), ("\u{2796}", ParaEdit::Delete),
                            ("A+", ParaEdit::Bigger), ("A-", ParaEdit::Smaller), ("Left", ParaEdit::Align("left")),
                            ("Center", ParaEdit::Align("center")), ("Right", ParaEdit::Align("right")),
                            ("U", ParaEdit::Underline), ("Red", ParaEdit::Color("C00000")), ("Black", ParaEdit::Color("000000")),
                            ("\u{2022}", ParaEdit::Bullet), ("Arial", ParaEdit::Font("Arial")), ("Times", ParaEdit::Font("Times New Roman"))] {
                            if ui.button(label).clicked() {
                                action = Some((i * 2 + 1, edit));
                            }
                        }
                    ui.add(egui::TextEdit::singleline(&mut self.parts[i * 2 + 1]).desired_width(f32::INFINITY));
                    });
                }
            });
            if let Some((i, edit)) = action {
                if extra::edit_paragraph(&mut self.parts, i, edit).is_none() {
                    self.status = "Cannot change this line".into();
                }
            }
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

impl docsy::host::App for Editor {
    fn update(&mut self, ctx: &egui::Context) {
        let count = self.doc.get_pages().len() as u32;
        self.page = self.page.clamp(1, count.max(1));
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| ui.small(if self.status.is_empty() { "Ready" } else { &self.status }));
        egui::TopBottomPanel::top("bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("\u{25c0}").clicked() {
                    self.page = self.page.saturating_sub(1).max(1);
                    self.tex = None;
                }
                ui.label(format!("{} / {}", self.page, count));
                if ui.button("\u{25b6}").clicked() {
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
                    if let Some(d) = self.undo.pop().and_then(|b| Document::load_mem(&b).ok()) {
                        self.doc = d;
                        self.tex = None;
                    }
                }
                if ui.add(egui::Button::new(egui::RichText::new("Save").color(egui::Color32::WHITE)).fill(ui.visuals().selection.bg_fill)).clicked() {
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
                    self.preview = Some(pdf);
                    self.thumbs.clear();
                }
                Err(e) => self.status = e,
            }
        }
        egui::SidePanel::left("side").exact_width(250.0).show(ctx, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
            ui.heading("Tools");
            // Two columns keep the tools short, so the sections below stay visible.
            let tools = [(Tool::View, "View"), (Tool::Highlight, "Highlight"),
                (Tool::Draw, "Draw"), (Tool::Redact, "Redact"), (Tool::Text, "Edit text"), (Tool::Form, "Fill form"), (Tool::Write, "Add text"), (Tool::Cover, "Rewrite"), (Tool::Line, "Edit line")];
            ui.columns(2, |columns| {
                for (i, (tool, label)) in tools.into_iter().enumerate() {
                    columns[i % 2].selectable_value(&mut self.tool, tool, label);
                }
            });
            if self.tool == Tool::Redact {
                ui.small("Turns the page into an image.\nText on it can no longer be selected.");
            }
            ui.separator();
            egui::CollapsingHeader::new("📄 Pages").default_open(false).show(ui, |ui| {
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
            });
            egui::CollapsingHeader::new("🔍 Text recognition").show(ui, |ui| {
            let idle = self.job.is_none();
            if ui.add_enabled(idle, egui::Button::new("Save searchable PDF")).clicked() {
                let doc = self.doc.clone();
                self.start(ui.ctx(), move || Done::Scan(extra::searchable(&doc).map_err(|e| e.to_string())));
            }
            if ui.add_enabled(idle, egui::Button::new("OCR this page")).clicked() {
                let (doc, page) = (self.doc.clone(), self.page);
                self.start(ui.ctx(), move || Done::Text(extra::ocr(&doc, page).map_err(|e| e.to_string())));
            }
            if !idle {
                ui.spinner();
            }
            });
            egui::CollapsingHeader::new("🔁 Find and replace").show(ui, |ui| {
            ui.label("Find: the bottom text box");
            ui.add(egui::TextEdit::singleline(&mut self.replacement).hint_text("Replace with"));
            if ui.button("Replace all").clicked() {
                let (find, with) = (self.mark.clone(), self.replacement.clone());
                let mut result = Ok(0);
                self.change(|d, _| result = extra::replace_all(d, &find, &with));
                self.status = result.map_or_else(|err| err.to_string(), |n| format!("{n} changed"));
            }
            });
            ui.separator();
            egui::CollapsingHeader::new("💾 Convert and file").show(ui, |ui| {
                if ui.button("Page as picture").clicked() {
                    if let Some(out) = rfd::FileDialog::new().add_filter("PNG", &["png"]).save_file() {
                        self.status = docsy::convert::page_to_png(&self.doc, self.page, &out)
                            .map_or_else(|e| e.to_string(), |_| "Saved".into());
                    }
                }
                if ui.button("Pictures to PDF").clicked() {
                    if let Some(files) = rfd::FileDialog::new().add_filter("Picture", &["png", "jpg", "jpeg"]).pick_files() {
                        self.status = docsy::convert::images_to_pdf(&files).map_or_else(|e| e.to_string(), save);
                    }
                }
                ui.add(egui::TextEdit::singleline(&mut self.title).hint_text("Document title"));
                if ui.button("Set title").clicked() {
                    let title = self.title.clone();
                    let mut result = Ok(());
                    self.change(|d, _| result = docsy::convert::set_title(d, &title));
                    self.status = result.map_or_else(|e| e.to_string(), |_| "Title set. Save to keep it".into());
                }
                if ui.button("Save smaller copy").clicked() {
                    if let Some(out) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).save_file() {
                        let mut copy = self.doc.clone();
                        copy.prune_objects();
                        copy.compress();
                        let result = std::fs::File::create(out).map_err(|e| e.to_string())
                            .and_then(|mut f| copy.save_modern(&mut f).map_err(|e| e.to_string()));
                        self.status = result.map_or_else(|e| e, |_| "Saved".into());
                    }
                }
            });
            egui::CollapsingHeader::new("📝 Annotations and pictures").show(ui, |ui| {
                let list = docsy::tools::annotations(&self.doc, self.page);
                if list.is_empty() {
                    ui.small("No annotations on this page");
                }
                let mut remove = None;
                for (i, label) in list.iter().enumerate() {
                    if ui.button(format!("\u{1f5d1} {label}")).clicked() {
                        remove = Some(i);
                    }
                }
                if let Some(i) = remove {
                    self.change(|d, p| {
                        let _ = docsy::tools::delete_annotation(d, p, i);
                    });
                }
                if ui.button("Extract all pictures").clicked() {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.status = docsy::convert::extract_images(&self.doc, &folder)
                            .map_or_else(|e| e.to_string(), |n| format!("{n} pictures saved"));
                    }
                }
            });
            egui::CollapsingHeader::new("📋 Page range and order").show(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.range).hint_text("1-3,5"));
                let count = self.doc.get_pages().len() as u32;
                let list = docsy::pages::parse_range(&self.range, count);
                let (mut save_range, mut delete, mut turn) = (false, false, false);
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(list.is_ok(), |ui| {
                        save_range = ui.button("Save these").clicked();
                        delete = ui.button("Delete").clicked();
                        turn = ui.button("Rotate").clicked();
                    });
                });
                if let Ok(list) = list {
                    if save_range {
                        let mut part = self.doc.clone();
                        self.status = docsy::pages::keep(&mut part, &list).map_or_else(|e| e.to_string(), |_| save(part));
                    }
                    if delete || turn {
                        let mut result = Ok(());
                        self.change(|d, _| {
                            result = if delete { docsy::pages::delete(d, &list) } else { docsy::pages::rotate(d, &list) };
                        });
                        self.status = result.map_or_else(|e| e.to_string(), |_| String::new());
                    }
                }
                ui.small("Drag a page onto another to move it");
                let mut moved = None;
                egui::ScrollArea::vertical().id_salt("order").max_height(420.0).show_rows(ui, 100.0, count as usize, |ui, rows| {
                    for row in rows {
                        let number = row as u32 + 1;
                        let item = ui.dnd_drag_source(egui::Id::new(("page", number)), number, |ui| {
                            if let Some(pdf) = self.preview.as_ref().filter(|p| row < p.pages().len()) {
                                let tex = self.thumbs.entry(number).or_insert_with(|| {
                                    let (w, h) = pdf.pages()[row].render_dimensions();
                                    let img = docsy::draw(pdf, row, (70.0 / w).min(90.0 / h), false);
                                    ui.ctx().load_texture(format!("t{number}"), img, Default::default())
                                });
                                ui.horizontal(|ui| {
                                    ui.image((tex.id(), tex.size_vec2()));
                                    ui.label(format!("\u{2630} Page {number}"));
                                });
                            }
                        });
                        if let Some(from) = item.response.dnd_release_payload::<u32>() {
                            moved = Some((*from, number));
                        }
                    }
                });
                if let Some((from, to)) = moved {
                    let mut result = Ok(());
                    self.change(|d, _| result = docsy::pages::reorder(d, from, to));
                    self.status = result.map_or_else(|e| e.to_string(), |_| String::new());
                }
            });
            if ui.button("Print").clicked() {
                let folder = std::env::temp_dir().join("docsy-print");
                match docsy::pages::print_page(&self.doc, &folder) {
                    Ok(file) => ui.ctx().open_url(egui::OpenUrl::new_tab(docsy::pages::file_url(&file))),
                    Err(e) => self.status = e.to_string(),
                }
            }
                        egui::CollapsingHeader::new("🔒 Document, security, watermark").show(ui, |ui| {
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
                if ui.button("Sign with certificate").clicked() {
                    if let Some(cert) = rfd::FileDialog::new().add_filter("Certificate", &["p12", "pfx"]).pick_file() {
                        let signed = sign_with_cli(&self.doc, &cert, &self.secret);
                        self.status = match (signed, rfd::FileDialog::new().add_filter("PDF", &["pdf"]).save_file()) {
                            (Ok(data), Some(out)) => std::fs::write(out, data).map_or_else(|e| e.to_string(), |_| "Signed copy saved".into()),
                            (Err(e), _) => e,
                            _ => String::new(),
                        };
                    }
                }
                ui.small("Signing uses the password typed above");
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
        });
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
                let mut note = String::new();
                let mut result = Ok(());
                self.change(|d, page| {
                    result = match text {
                        Some(t) => extra::replace_run(d, page, at, &t).map(|redrawn| {
                            if redrawn {
                                note = "Redrawn as a picture: this font cannot type that text".to_string();
                            }
                        }),
                        None => textedit::delete_image(d, page, at),
                    }
                });
                self.status = result.err().map(|e| e.to_string()).unwrap_or(note);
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
            if let Some(d) = self.undo.pop().and_then(|b| Document::load_mem(&b).ok()) {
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
        if let Some(done) = self.job.as_ref().and_then(|j| j.try_recv().ok()) {
            self.job = None;
            match done {
                Done::Text(Ok(text)) => self.recognised = Some(text),
                Done::Scan(Ok(doc)) => self.status = save(doc),
                Done::Text(Err(e)) | Done::Scan(Err(e)) => self.status = e,
            }
        }
        let mut apply = false;
        let mut open = true;
        if let Some((text, _)) = &mut self.line {
            egui::Window::new("Edit line").open(&mut open).show(ctx, |ui| {
                ui.add(egui::TextEdit::singleline(text).desired_width(420.0));
                ui.small("This box may not draw Bangla correctly. The page preview does.");
                ui.checkbox(&mut self.remove_old, "Remove the old text from the file (page becomes a picture)");
                apply = ui.button("Apply").clicked();
            });
        }
        if apply {
            if let Some((text, areas)) = self.line.take() {
                let remove = self.remove_old;
                let mut result = Ok(());
                self.change(|d, p| result = extra::replace_line(d, p, &areas, &text, remove));
                self.status = result.map_or_else(|e| e.to_string(), |_| String::new());
                ctx.request_repaint();
            }
        } else if !open {
            self.line = None;
        }
        let mut finished = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::both().drag_to_scroll(self.tool == Tool::View).show(ui, |ui| {
                let Some(t) = &self.tex else { return };
                let r = ui.vertical_centered(|ui| ui.add(egui::Image::new((t.id(), t.size_vec2())).sense(egui::Sense::drag()))).inner;
                if matches!(self.tool, Tool::View | Tool::Text | Tool::Form) {
                    return;
                }
                if let (true, Some(p)) = (r.dragged(), r.interact_pointer_pos()) {
                    self.stroke.push(r.rect.clamp(p) - r.rect.min.to_vec2());
                }
                let shown: Vec<egui::Pos2> = self.stroke.iter().map(|p| *p + r.rect.min.to_vec2()).collect();
                if let (Some(&a), Some(&b)) = (shown.first(), shown.last()) {
                    let line = egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(79, 110, 247));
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
            if self.tool == Tool::Line && points.len() > 1 {
                if let Some(pdf) = &self.preview {
                    let letters = docsy::glyphs::letters(pdf, (self.page - 1) as usize);
                    let (text, areas) = docsy::glyphs::select(&letters, points[0], points[points.len() - 1]);
                    if areas.is_empty() {
                        self.status = "No text there".into();
                    } else {
                        self.line = Some((text, areas));
                    }
                }
            } else if points.len() > 1 {
                let tool = self.tool;
                let mark = self.mark.clone();
                let mut result = Ok(());
                self.change(|d, page| {
                    result = match tool {
                        Tool::Write => extra::write_text(d, page, points[0], points[points.len() - 1], &mark),
                        Tool::Cover => extra::cover_and_write(d, page, points[0], points[points.len() - 1], &mark),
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

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args_os().nth(2).ok_or("usage: docsy-edit file.pdf")?;
    if std::path::Path::new(&path).extension().is_some_and(|x| x.eq_ignore_ascii_case("docx")) {
        let app = DocxEditor { parts: extra::load_docx(path.as_ref())?, source: path.into(), status: String::new() };
        docsy::host::run("Docsy Editor", app)?;
        return Ok(());
    }
    let password = std::env::var("DOCSY_PASSWORD").unwrap_or_default();
    let doc = docsy::lock::load(path.as_ref(), &password)?;
    let app = Editor { doc, undo: Vec::new(), page: 1, tex: None, status: String::new(), mark: "CONFIDENTIAL".into(), tool: Tool::View, stroke: Vec::new(), scale: 1.0, items: Vec::new(), fields: Vec::new(), replacement: String::new(), recognised: None, job: None, title: String::new(), range: String::new(), line: None, remove_old: false, preview: None, thumbs: Default::default(), secret: password };
    docsy::host::run("Docsy Editor", app)?;
    Ok(())
}
