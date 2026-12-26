use eframe::egui::ColorImage;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};
use std::{io::Read, path::Path};

pub fn open_pdf(bytes: Vec<u8>) -> Result<Pdf, String> {
    Pdf::new(bytes).map_err(|_| "Cannot open this PDF (damaged or password protected)".into())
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
