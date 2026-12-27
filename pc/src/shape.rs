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
        if !para.cells.is_empty() {
            let cell = (width / para.cells.len()).max(24);
            let parts: Vec<ColorImage> = para.cells.iter().map(|c| self.render(c, cell - 12, zoom, ink)).collect();
            let height = parts.iter().map(|p| p.size[1]).max().unwrap_or(0) + 8;
            let width = width.max(cell * parts.len());
            let mut image = ColorImage::new([width, height], Color32::TRANSPARENT);
            for (i, part) in parts.iter().enumerate() {
                for (y, line) in part.pixels.chunks(part.size[0]).enumerate() {
                    let start = (y + 4) * width + i * cell + 6;
                    image.pixels[start..start + line.len()].copy_from_slice(line);
                }
            }
            for y in 0..height {
                for x in 0..cell * parts.len() {
                    if y == 0 || y == height - 1 || x % cell == 0 || x == cell * parts.len() - 1 {
                        image.pixels[y * width + x] = Color32::GRAY;
                    }
                }
            }
            return image;
        }
        if let Ok(picture) = image::load_from_memory(&para.picture) {
            if !para.runs.is_empty() {
                // Text first, then the picture under it.
                let text = Para { heading: para.heading, bullet: para.bullet, align: para.align, runs: para.runs.clone(), ..Default::default() };
                let mut top = self.render(&text, width, zoom, ink);
                let only = Para { image: para.image.clone(), picture: para.picture.clone(), ..Default::default() };
                let bottom = self.render(&only, width, zoom, ink);
                for line in bottom.pixels.chunks(bottom.size[0]) {
                    top.pixels.extend_from_slice(line);
                    top.pixels.extend(std::iter::repeat(Color32::TRANSPARENT).take(width - line.len()));
                }
                top.size[1] += bottom.size[1];
                return top;
            }
            let max = width as u32;
            let small = if picture.width() > max { picture.thumbnail(max, 2000) } else { picture }.to_rgba8();
            let size = [small.width() as usize, small.height() as usize];
            return ColorImage::from_rgba_unmultiplied(size, &small);
        }
        let largest = para.runs.iter().map(|r| r.size).fold(0.0, f32::max);
        let size = zoom * if largest > 0.0 { largest.min(72.0) * 1.33 } else {
            match para.heading { 0 => 16.0, 1 => 30.0, 2 => 23.0, _ => 19.0 }
        };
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
            // Near black keeps the theme's text colour, so it stays readable on dark pages.
            if let Some([r, g, b]) = run.color.filter(|c| c.iter().any(|&v| v > 60)) {
                attrs = attrs.color(Color::rgb(r, g, b));
            }
            spans.push((&run.text, attrs));
        }
        let line = size * 1.6;
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, line));
        buffer.set_size(&mut self.fonts, Some(width as f32), None);
        buffer.set_rich_text(&mut self.fonts, spans, base, Shaping::Advanced);
        let align = [cosmic_text::Align::Left, cosmic_text::Align::Center, cosmic_text::Align::Right][para.align.min(2) as usize];
        for l in &mut buffer.lines {
            l.set_align(Some(align));
        }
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
