//! Where every letter sits on a page, for selection and search highlight.
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::kurbo::{Affine, BezPath, Point, Rect};
use hayro::hayro_interpret::{interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps,
    Image, ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask, TransformExt};
use hayro::hayro_syntax::Pdf;

#[derive(Clone, Debug)]
pub struct Letter {
    pub text: String,
    /// left, top, right, bottom in displayed page points.
    pub area: [f32; 4],
}

#[derive(Default)]
struct Collector(Vec<Letter>);

impl<'a> Device<'a> for Collector {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for (i, glyph) in run.glyphs().iter().enumerate() {
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => continue,
            };
            let m = props.transform * glyph.transform();
            // Glyph space has 1000 units per em. The next letter's origin gives the width.
            let width = run.glyphs().get(i + 1)
                .map(|next| m.inverse() * (props.transform * next.transform() * Point::ORIGIN))
                .filter(|p| p.x > 50.0 && p.x < 1500.0 && p.y.abs() < 100.0)
                .map_or(550.0, |p| p.x);
            let corners = [(0.0, -200.0), (width, -200.0), (0.0, 800.0), (width, 800.0)].map(|(x, y)| m * Point::new(x, y));
            let fold = |start: f64, pick: fn(f64, f64) -> f64, x: bool| {
                corners.iter().fold(start, |a, p| pick(a, if x { p.x } else { p.y })) as f32
            };
            let area = [fold(f64::MAX, f64::min, true), fold(f64::MAX, f64::min, false),
                fold(f64::MIN, f64::max, true), fold(f64::MIN, f64::max, false)];
            self.0.push(Letter { text, area });
        }
    }
}

pub fn letters(pdf: &Pdf, index: usize) -> Vec<Letter> {
    let page = &pdf.pages()[index];
    let (w, h) = page.render_dimensions();
    let cache = InterpreterCache::new();
    let transform: Affine = page.initial_transform(true).to_kurbo();
    let mut context = Context::new(transform, Rect::new(0.0, 0.0, w as f64, h as f64), &cache, page.xref(),
        InterpreterSettings::default());
    let mut collector = Collector::default();
    interpret_page(page, &mut context, &mut collector);
    collector.0
}

/// The text of the letters with line breaks and spaces, plus the letter behind each character.
fn joined<'a>(letters: impl Iterator<Item = &'a Letter>) -> (Vec<char>, Vec<Option<&'a Letter>>) {
    let (mut text, mut from) = (Vec::new(), Vec::new());
    let mut last: Option<&Letter> = None;
    for letter in letters {
        if let Some(previous) = last {
            let height = letter.area[3] - letter.area[1];
            if (letter.area[1] - previous.area[1]).abs() > height * 0.5 {
                text.push('\n');
                from.push(None);
            } else if letter.area[0] - previous.area[2] > height * 0.2 && letter.text != " " {
                text.push(' ');
                from.push(None);
            }
        }
        for c in letter.text.chars() {
            text.push(c);
            from.push(Some(letter));
        }
        last = Some(letter);
    }
    (text, from)
}

/// Text of the letters whose centre is inside the box.
pub fn select(letters: &[Letter], a: (f32, f32), b: (f32, f32)) -> (String, Vec<[f32; 4]>) {
    let inside = |l: &&Letter| {
        let (x, y) = ((l.area[0] + l.area[2]) / 2.0, (l.area[1] + l.area[3]) / 2.0);
        x >= a.0.min(b.0) && x <= a.0.max(b.0) && y >= a.1.min(b.1) && y <= a.1.max(b.1)
    };
    let chosen: Vec<&Letter> = letters.iter().filter(inside).collect();
    let areas = chosen.iter().map(|l| l.area).collect();
    (joined(chosen.into_iter()).0.into_iter().collect(), areas)
}

/// Areas of every match, ignoring case.
pub fn search(letters: &[Letter], query: &str) -> Vec<[f32; 4]> {
    let lower = |c: &char| c.to_lowercase().next().unwrap_or(*c);
    let needle: Vec<char> = query.chars().map(|c| lower(&c)).collect();
    let (text, from) = joined(letters.iter());
    let text: Vec<char> = text.iter().map(lower).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    text.windows(needle.len())
        .enumerate()
        .filter(|(_, w)| *w == needle)
        .flat_map(|(i, _)| from[i..i + needle.len()].iter().flatten().map(|l| l.area))
        .collect()
}
