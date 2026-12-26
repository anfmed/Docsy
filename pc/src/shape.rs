//! Shaped text for scripts such as Bangla, using the system fonts.
use crate::docx::Para;
use cosmic_text::{Attrs, Buffer, Color, FontSystem, Metrics, Shaping, Style, SwashCache, Weight};
use eframe::egui::{Color32, ColorImage};

pub struct Shaper {
    fonts: FontSystem,
    cache: SwashCache,
}

impl Default for Shaper {
    fn default() -> Self {
        Shaper { fonts: FontSystem::new(), cache: SwashCache::new() }
    }
}

impl Shaper {
    pub fn render(&mut self, para: &Para, width: usize, zoom: f32, ink: [u8; 3]) -> ColorImage {
        let size = zoom * match para.heading { 0 => 16.0, 1 => 30.0, 2 => 23.0, _ => 19.0 };
        let base = Attrs::new();
        let mut spans: Vec<(&str, Attrs)> = Vec::new();
        if para.bullet {
            spans.push(("\u{2022}  ", base));
        }
        for run in &para.runs {
            let mut attrs = base;
            if run.bold || para.heading > 0 {
                attrs = attrs.weight(Weight::BOLD);
            }
            if run.italic {
                attrs = attrs.style(Style::Italic);
            }
            spans.push((&run.text, attrs));
        }
        let line = size * 1.6;
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, line));
        buffer.set_size(&mut self.fonts, Some(width as f32), None);
        buffer.set_rich_text(&mut self.fonts, spans, base, Shaping::Advanced);
        buffer.shape_until_scroll(&mut self.fonts, false);
        let lines = buffer.layout_runs().count().max(1);
        let height = ((lines as f32 * line).ceil() as usize).min(4000);
        let mut image = ColorImage::new([width, height], Color32::TRANSPARENT);
        let color = Color::rgb(ink[0], ink[1], ink[2]);
        buffer.draw(&mut self.fonts, &mut self.cache, color, |x, y, w, h, c| {
            for py in y..y + h as i32 {
                for px in x..x + w as i32 {
                    if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height && c.a() > 0 {
                        image.pixels[py as usize * width + px as usize] =
                            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), c.a());
                    }
                }
            }
        });
        image
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn draws_bangla() {
        let para = crate::docx::parse("<w:p><w:r><w:t>বাংলা যুক্তাক্ষর ক্ষ</w:t></w:r></w:p>").remove(0);
        let image = super::Shaper::default().render(&para, 400, 1.0, [255, 255, 255]);
        assert!(image.pixels.iter().any(|p| p.a() > 0));
    }
}
