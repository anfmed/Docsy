//! Welcome, About, Support and Feedback UI for the viewer.
use crate::brand;
use egui::{self, Color32};
use std::sync::mpsc::{channel, Receiver};

#[derive(Default)]
pub struct Panels {
    started: bool,
    welcome: bool,
    about: bool,
    feedback: bool,
    logo: Option<egui::TextureHandle>,
    message: String,
    contact: String,
    category: usize,
    status: String,
    sending: Option<Receiver<Result<(), String>>>,
}

const CATEGORIES: [&str; 5] = ["general", "bug", "idea", "praise", "other"];
const DEVELOPERS: [&str; 1] = ["Md. Shakil Hossain"];

fn credits(ui: &mut egui::Ui, logo: &egui::TextureHandle) {
    // The logo has dark lettering, so it sits on white in every theme.
    egui::Frame::none().fill(Color32::WHITE).rounding(10.0).inner_margin(6.0).show(ui, |ui| {
        ui.image((logo.id(), egui::vec2(120.0, 120.0)));
    });
    ui.small("DEVELOPED BY");
    ui.strong("Aethryon Labs");
    ui.add_space(6.0);
    ui.small("DEVELOPER");
    for name in DEVELOPERS {
        ui.strong(name);
    }
    ui.add_space(6.0);
    ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
}

/// The main action of a dialog: wide and filled.
fn primary(ui: &mut egui::Ui, label: &str) -> bool {
    let text = egui::RichText::new(label).size(16.0).color(Color32::WHITE);
    let fill = ui.visuals().selection.bg_fill;
    ui.add(egui::Button::new(text).fill(fill).min_size(egui::vec2(220.0, 40.0))).clicked()
}

fn open(ctx: &egui::Context, url: String) {
    ctx.open_url(egui::OpenUrl::new_tab(url));
}

impl Panels {
    pub fn show_about(&mut self) {
        self.about = true;
    }

    pub fn welcome_open(&self) -> bool {
        self.welcome
    }

    /// Buttons for the right end of the top bar.
    pub fn bar(&mut self, ui: &mut egui::Ui) {
        {
            ui.menu_button("Menu", |ui| {
                if cfg!(windows) && ui.button("Add to \"Open with\"").clicked() {
                    let _ = brand::register_file_types();
                    ui.close_menu();
                }
                if ui.button("Feedback").clicked() {
                    self.feedback = true;
                    ui.close_menu();
                }
                if ui.button("About").clicked() {
                    self.about = true;
                    ui.close_menu();
                }
            });
        }
    }

    pub fn support(&mut self, ui: &mut egui::Ui) {
        {
            let accent = ui.visuals().selection.bg_fill;
            let text = egui::RichText::new("\u{2665} Support").color(Color32::WHITE);
            if ui.add(egui::Button::new(text).fill(accent)).clicked() {
                open(ui.ctx(), brand::links().support);
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.started {
            self.started = true;
            self.welcome = brand::first_launch();
            brand::refresh();
        }
        if !(self.welcome || self.about || self.feedback) {
            return;
        }
        let logo = self
            .logo
            .get_or_insert_with(|| {
                let img = image::load_from_memory(include_bytes!("../assets/logo.png")).unwrap_or_default().to_rgba8();
                let size = [img.width() as usize, img.height() as usize];
                ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied(size, &img), egui::TextureOptions::LINEAR)
            })
            .clone();
        let window = |title: &str| {
            egui::Window::new(title).frame(egui::Frame::window(&ctx.style()).inner_margin(22.0)).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        };
        if self.welcome {
            let mut done = false;
            window("Welcome!").show(ctx, |ui| {
                ui.set_width(340.0);
                let room = (ui.ctx().screen_rect().height() - 110.0).max(200.0);
                egui::ScrollArea::vertical().max_height(room).show(ui, |ui| ui.vertical_centered(|ui| {
                    ui.heading("Thank You for Choosing Our App");
                    ui.label("We're delighted to have you here! We hope you enjoy using the app and find it helpful. Your experience matters to us, and we'd love to hear your thoughts after you've had a chance to explore it.");
                    ui.separator();
                    credits(ui, &logo);
                    ui.add_space(8.0);
                    done = primary(ui, "Get Started");
                }));
            });
            if done {
                self.welcome = false;
                brand::set_welcomed();
            }
            return;
        }
        let mut about = self.about;
        window("About Docsy").open(&mut about).show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                credits(ui, &logo);
                if let Some(repo) = option_env!("GITHUB_REPOSITORY") {
                    ui.hyperlink_to("Source code", format!("https://github.com/{repo}"));
                }
                ui.horizontal(|ui| {
                    if ui.button("Get In Touch").clicked() {
                        open(ctx, brand::links().get_in_touch);
                    }
                    if ui.button("Support").clicked() {
                        open(ctx, brand::links().support);
                    }
                });
            });
        });
        self.about = about;

        if let Some(result) = self.sending.as_ref().and_then(|r| r.try_recv().ok()) {
            self.sending = None;
            self.status = match result {
                Ok(()) => {
                    self.message.clear();
                    "Thank you!".into()
                }
                Err(e) => e,
            };
        }
        let mut feedback = self.feedback;
        window("Feedback").open(&mut feedback).show(ctx, |ui| {
            egui::ComboBox::from_label("Category").show_index(ui, &mut self.category, CATEGORIES.len(), |i| CATEGORIES[i]);
            ui.add(egui::TextEdit::multiline(&mut self.message).char_limit(2000).hint_text("Your message"));
            ui.add(egui::TextEdit::singleline(&mut self.contact).hint_text("Contact (optional)"));
            if self.sending.is_none() && primary(ui, "Send") {
                let (tx, rx) = channel();
                let (m, c, k, repaint) = (self.message.clone(), self.contact.clone(), CATEGORIES[self.category], ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(brand::send_feedback(&m, k, &c));
                    repaint.request_repaint();
                });
                self.sending = Some(rx);
                self.status = "Sending...".into();
            }
            ui.label(&self.status);
        });
        self.feedback = feedback;
    }
}
