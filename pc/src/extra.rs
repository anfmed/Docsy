//! Page organising, added text in any script, OCR and DOCX editing.
use crate::{docx, markup, ops, shape::Shaper, textedit};
use lopdf::{dictionary, Document, Object, Stream};
use std::{io::{Read, Write}, path::Path};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn set_order(doc: &mut Document, ids: Vec<lopdf::ObjectId>) -> Res<()> {
    let root = doc.catalog()?.get(b"Pages")?.as_reference()?;
    for &id in &ids {
        doc.get_object_mut(id)?.as_dict_mut()?.set("Parent", root);
    }
    let tree = doc.get_object_mut(root)?.as_dict_mut()?;
    tree.set("Count", ids.len() as i64);
    tree.set("Kids", ids.into_iter().map(Object::from).collect::<Vec<_>>());
    doc.prune_objects();
    Ok(())
}

/// Swap a page with its neighbour. Returns the page's new number.
pub fn move_page(doc: &mut Document, page: u32, later: bool) -> Res<u32> {
    ops::flatten(doc);
    let mut ids: Vec<_> = doc.get_pages().into_values().collect();
    let from = page as usize - 1;
    let to = if later { from + 1 } else { from.wrapping_sub(1) };
    if from >= ids.len() || to >= ids.len() {
        return Ok(page);
    }
    ids.swap(from, to);
    set_order(doc, ids)?;
    Ok(to as u32 + 1)
}

pub fn blank_after(doc: &mut Document, page: u32) -> Res<()> {
    ops::flatten(doc);
    let mut ids: Vec<_> = doc.get_pages().into_values().collect();
    let id = doc.add_object(dictionary! { "Type" => "Page", "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()] });
    ids.insert((page as usize).min(ids.len()), id);
    set_order(doc, ids)
}

pub fn number_pages(doc: &mut Document) -> Res<()> {
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
    for (number, id) in doc.get_pages() {
        let (area, rotate) = markup::frame(doc, id);
        let (w, h) = (area[2] - area[0], area[3] - area[1]);
        let (w, h) = if rotate % 180 == 0 { (w, h) } else { (h, w) };
        let (x, y) = markup::to_pdf(area, rotate, w / 2.0 - 5.0, h - 24.0);
        let angle = (rotate as f32).to_radians();
        let (s, c) = (angle.sin().round(), angle.cos().round());
        let text = format!("BT /DocsyNo 11 Tf 0 g {c} {s} {} {c} {x} {y} Tm ({number}) Tj ET", -s);
        markup::append(doc, id, &text, "Font", "DocsyNo", font.into())?;
    }
    Ok(())
}

/// Place text in any script (Bangla too) in a box given in displayed page points.
/// It is drawn as a picture, so it cannot be selected later.
pub fn write_text(doc: &mut Document, page: u32, from: (f32, f32), to: (f32, f32), text: &str) -> Res<()> {
    let id = *doc.get_pages().get(&page).ok_or("no such page")?;
    let (u, v, width) = (from.0.min(to.0), from.1.min(to.1), (from.0 - to.0).abs().max(40.0));
    let para = docx::Para { runs: vec![docx::Run { text: text.into(), ..Default::default() }], ..Default::default() };
    let image = Shaper::default().render(&para, (width * 3.0) as usize, 3.0 * 0.8, [0, 0, 0]);
    let [w, h] = image.size;
    let alpha: Vec<u8> = image.pixels.iter().map(|p| p.a()).collect();
    let spec = |space: &str| dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64,
        "Height" => h as i64, "ColorSpace" => space, "BitsPerComponent" => 8 };
    let mut mask = Stream::new(spec("DeviceGray"), alpha);
    mask.compress()?;
    let mut dict = spec("DeviceGray");
    dict.set("SMask", doc.add_object(mask));
    let mut ink = Stream::new(dict, vec![0; w * h]);
    ink.compress()?;
    let picture = doc.add_object(ink);
    let (area, rotate) = markup::frame(doc, id);
    let height = h as f32 / 3.0;
    let o = markup::to_pdf(area, rotate, u, v + height);
    let x = markup::to_pdf(area, rotate, u + w as f32 / 3.0, v + height);
    let y = markup::to_pdf(area, rotate, u, v);
    let name = format!("DocsyT{}", picture.0);
    let content = format!("q {} {} {} {} {} {} cm /{name} Do Q", x.0 - o.0, x.1 - o.1, y.0 - o.0, y.1 - o.1, o.0, o.1);
    markup::append(doc, id, &content, "XObject", &name, picture.into())
}

/// Text recognition with the Tesseract program, if it is installed.
pub fn ocr(doc: &Document, page: u32) -> Res<String> {
    let mut bytes = Vec::new();
    doc.clone().save_to(&mut bytes)?;
    let image = crate::draw(&crate::open_pdf(bytes, "")?, page as usize - 1, 3.0, false);
    let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
    let file = std::env::temp_dir().join(format!("docsy-ocr-{}.png", std::process::id()));
    image::save_buffer(&file, &rgba, image.size[0] as u32, image.size[1] as u32, image::ColorType::Rgba8)?;
    let run = |lang: &str| std::process::Command::new("tesseract").arg(&file).args(["stdout", "-l", lang]).output();
    let result = run("ben+eng").and_then(|o| if o.status.success() { Ok(o) } else { run("eng") });
    let _ = std::fs::remove_file(&file);
    let output = result.map_err(|_| "Install Tesseract OCR and add it to PATH")?;
    if !output.status.success() {
        return Err("Text recognition failed".into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The XML split so that odd entries are the contents of text elements.
pub fn split_texts(xml: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut rest = xml;
    while let Some(start) = rest.find("<w:t") {
        let tail = &rest[start..];
        let Some(open) = tail.find('>') else { break };
        let is_text = matches!(tail.as_bytes().get(4), Some(b'>' | b' ')) && !tail[..open].ends_with('/');
        parts.last_mut().unwrap().push_str(&rest[..start + open + 1]);
        rest = &rest[start + open + 1..];
        if is_text {
            let end = rest.find("</w:t>").unwrap_or(rest.len());
            parts.push(rest[..end].replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&"));
            parts.push(String::new());
            rest = &rest[end..];
        }
    }
    parts.last_mut().unwrap().push_str(rest);
    parts
}

pub fn load_docx(path: &Path) -> Res<Vec<String>> {
    let mut xml = String::new();
    zip::ZipArchive::new(std::fs::File::open(path)?)?.by_name("word/document.xml")?.take(20_000_000).read_to_string(&mut xml)?;
    Ok(split_texts(&xml))
}

/// Save to a new file, keeping all formatting and every other part.
pub fn save_docx(source: &Path, out: &Path, parts: &[String]) -> Res<()> {
    if out.exists() && std::fs::canonicalize(out)? == std::fs::canonicalize(source)? {
        return Err("Save under a new name".into());
    }
    let xml: String = parts.iter().enumerate().map(|(i, p)| if i % 2 == 1 { escape(p) } else { p.clone() }).collect();
    let mut input = zip::ZipArchive::new(std::fs::File::open(source)?)?;
    let mut output = zip::ZipWriter::new(std::fs::File::create(out)?);
    for i in 0..input.len() {
        let entry = input.by_index_raw(i)?;
        if entry.name() != "word/document.xml" {
            output.raw_copy_file(entry)?;
        }
    }
    output.start_file("word/document.xml", zip::write::SimpleFileOptions::default())?;
    output.write_all(xml.as_bytes())?;
    output.finish()?;
    Ok(())
}

/// Find and replace on every page. Returns how many text runs changed.
pub fn replace_all(doc: &mut Document, find: &str, with: &str) -> Res<usize> {
    let mut count = 0;
    if find.is_empty() {
        return Ok(0);
    }
    for page in doc.get_pages().into_keys() {
        // Last first, so earlier positions stay correct.
        for item in textedit::items(doc, page)?.into_iter().rev() {
            if let textedit::Item::Text(at, text) = item {
                if text.contains(find) {
                    textedit::replace_text(doc, page, at, &text.replace(find, with))?;
                    count += 1;
                }
            }
        }
    }
    Ok(count)
}
