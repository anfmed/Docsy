pub mod about;
pub mod brand;
pub mod convert;
pub mod docx;
pub mod extra;
pub mod glyphs;
pub mod lock;
pub mod markup;
pub mod mcp;
pub mod office;
pub mod ops;
pub mod pages;
pub mod shape;
pub mod textedit;
pub mod tools;

use eframe::egui::{self, Color32, ColorImage};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};
use std::{io::Read, path::Path};

/// Shared look: soft dark surfaces, one accent, roomy controls.
pub fn theme(ctx: &egui::Context) {
    // Ctrl +/- zooms the page, not the whole window.
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    // The Windows interface font, when present.
    if let Ok(data) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("system".into(), egui::FontData::from_owned(data));
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "system".into());
        ctx.set_fonts(fonts);
    }
    themed(ctx, true);
}

pub fn themed(ctx: &egui::Context, dark: bool) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(14.0, 7.0);
    let v = &mut style.visuals;
    *v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = if dark { Color32::from_rgb(24, 26, 32) } else { Color32::from_rgb(246, 247, 250) };
    v.selection.bg_fill = Color32::from_rgb(79, 110, 247);
    v.widgets.hovered.weak_bg_fill = if dark { Color32::from_rgb(58, 66, 92) } else { Color32::from_rgb(220, 226, 250) };
    style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(14.5));
    style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(14.5));
    style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(21.0));
    v.window_rounding = 14.0.into();
    v.extreme_bg_color = if dark { Color32::from_rgb(16, 18, 23) } else { Color32::WHITE };
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.rounding = 8.0.into();
    }
    ctx.set_style(style);
}

pub fn open_pdf(bytes: Vec<u8>, password: &str) -> Result<Pdf, String> {
    Pdf::new_with_password(bytes, password).map_err(|_| "Cannot open this PDF. It is damaged or needs a password.".into())
}

pub fn draw(pdf: &Pdf, index: usize, zoom: f32, invert: bool) -> ColorImage {
    let page = &pdf.pages()[index];
    let (w, h) = page.render_dimensions();
    let scale = zoom.min(4000.0 / w.max(h).max(1.0));
    let map = render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE },
    );
    let size = [map.width() as usize, map.height() as usize];
    let mut rgba = map.data_as_u8_slice().to_vec();
    if invert {
        for p in rgba.chunks_exact_mut(4) {
            for c in &mut p[..3] {
                *c = 255 - *c;
            }
        }
    }
    ColorImage::from_rgba_premultiplied(size, &rgba)
}

pub fn docx_text(path: &Path) -> Result<String, String> {
    let err = |e: &dyn std::fmt::Display| e.to_string();
    let file = std::fs::File::open(path).map_err(|e| err(&e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| err(&e))?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")
        .map_err(|e| err(&e))?
        .read_to_string(&mut xml)
        .map_err(|e| err(&e))?;
    Ok(xml_text(&xml))
}

fn xml_text(xml: &str) -> String {
    let mut out = String::new();
    for seg in xml.split('<') {
        if seg.starts_with("w:t>") || seg.starts_with("w:t ") {
            out.push_str(seg.split_once('>').map_or("", |x| x.1));
        } else if seg.starts_with("/w:p>") {
            out.push('\n');
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_paragraphs() {
        let xml = "<w:p><w:r><w:t>A &amp; B</w:t></w:r></w:p>";
        assert_eq!(super::xml_text(xml), "A & B\n");
    }
}

pub fn window(size: [f32; 2]) -> eframe::NativeOptions {
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).unwrap_or_default().to_rgba8();
    let icon = egui::IconData { width: icon.width(), height: icon.height(), rgba: icon.into_raw() };
    let viewport = egui::ViewportBuilder::default().with_icon(icon).with_inner_size(size)
        // Maximized always fits the screen, whatever the display scaling is.
        .with_maximized(true)
        .with_min_inner_size([640.0, 420.0]);
    eframe::NativeOptions { viewport, ..Default::default() }
}
