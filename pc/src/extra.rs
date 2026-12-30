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
    write_sized(doc, page, from, to, text, 13.0)
}

fn write_sized(doc: &mut Document, page: u32, from: (f32, f32), to: (f32, f32), text: &str, size: f32) -> Res<()> {
    let id = *doc.get_pages().get(&page).ok_or("no such page")?;
    let (u, v, width) = (from.0.min(to.0), from.1.min(to.1), (from.0 - to.0).abs().max(40.0));
    let para = docx::Para { runs: vec![docx::Run { text: text.into(), ..Default::default() }], ..Default::default() };
    let image = Shaper::default().render(&para, (width * 3.0) as usize, 3.0 * size / 16.0, [0, 0, 0]);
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

/// Every page as a picture with invisible, searchable text (needs Tesseract).
/// The result replaces the original page content, forms and links.
pub fn searchable(doc: &Document) -> Res<Document> {
    let mut bytes = Vec::new();
    doc.clone().save_to(&mut bytes)?;
    let pdf = crate::open_pdf(bytes, "")?;
    let base = std::env::temp_dir().join(format!("docsy-scan-{}", std::process::id()));
    let (png, out) = (base.with_extension("png"), base.with_extension("pdf"));
    let mut pages = Vec::new();
    for index in 0..pdf.pages().len() {
        let image = crate::draw(&pdf, index, 2.0, false);
        let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
        image::save_buffer(&png, &rgba, image.size[0] as u32, image.size[1] as u32, image::ColorType::Rgba8)?;
        let run = |lang: &str| std::process::Command::new("tesseract")
            .arg(&png).arg(&base).args(["--dpi", "144", "-l", lang, "pdf"]).status();
        let mut status = run("ben+eng").map_err(|_| "Install Tesseract OCR and add it to PATH")?;
        if !status.success() {
            status = run("eng")?;
        }
        if !status.success() {
            return Err("Text recognition failed".into());
        }
        pages.push(Document::load(&out)?);
    }
    let _ = (std::fs::remove_file(png), std::fs::remove_file(out));
    Ok(ops::merge(pages))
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

/// White out a box and write new text there. The old text stays inside the file.
pub fn cover_and_write(doc: &mut Document, page: u32, from: (f32, f32), to: (f32, f32), text: &str) -> Res<()> {
    cover(doc, page, from, to)?;
    write_text(doc, page, from, to, text)
}

fn cover(doc: &mut Document, page: u32, from: (f32, f32), to: (f32, f32)) -> Res<()> {
    let id = *doc.get_pages().get(&page).ok_or("no such page")?;
    let (area, rotate) = markup::frame(doc, id);
    let a = markup::to_pdf(area, rotate, from.0, from.1);
    let b = markup::to_pdf(area, rotate, to.0, to.1);
    let white = format!("1 g {} {} {} {} re f", a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs());
    markup::append(doc, id, &white, "ExtGState", "DocsyN", dictionary! { "Type" => "ExtGState" }.into())?;
    Ok(())
}

#[derive(Clone, Copy)]
pub enum ParaEdit {
    AddAfter,
    Delete,
    Bold,
    Italic,
    Bigger,
    Smaller,
    Font(&'static str),
    Align(&'static str),
    Underline,
    Color(&'static str),
    Bullet,
}

fn remove_tag(xml: &mut String, from: usize, to: usize, start: &str) {
    if let Some(p) = xml[from..to].find(start) {
        if let Some(end) = xml[from + p..to].find('>') {
            xml.replace_range(from + p..from + p + end + 1, "");
        }
    }
}

fn last_tag(xml: &str, name: &str) -> Option<usize> {
    xml.rfind(&format!("<{name}>")).max(xml.rfind(&format!("<{name} ")))
}

/// Change the paragraph or run that holds the given text (index into `split_texts`).
pub fn edit_paragraph(parts: &mut Vec<String>, index: usize, edit: ParaEdit) -> Option<()> {
    let join = |p: &[String]| -> String {
        p.iter().enumerate().map(|(i, s)| if i % 2 == 1 { escape(s) } else { s.clone() }).collect()
    };
    let at = join(parts.get(..index)?).len();
    let mut xml = join(parts);
    let start = last_tag(&xml[..at], "w:p")?;
    let end = at + xml[at..].find("</w:p>")? + 6;
    match edit {
        ParaEdit::AddAfter => xml.insert_str(end, "<w:p><w:r><w:t xml:space=\"preserve\">New text</w:t></w:r></w:p>"),
        ParaEdit::Delete => {
            let before = &xml[..start];
            let in_table = before.matches("<w:tc>").count() > before.matches("</w:tc>").count();
            // A table cell or section break needs its paragraph, so only empty the text.
            if in_table || xml[start..end].contains("<w:sectPr") {
                parts[index].clear();
                return Some(());
            }
            xml.replace_range(start..end, "");
        }
        ParaEdit::Align(side) => {
            let value = format!("<w:jc w:val=\"{side}\"/>");
            let body = start + xml[start..].find('>')? + 1;
            match xml[body..at].find("<w:pPr>") {
                Some(p) => {
                    let inner = body + p + 7;
                    let close = inner + xml[inner..].find("</w:pPr>")?;
                    remove_tag(&mut xml, inner, close, "<w:jc ");
                    let close = inner + xml[inner..].find("</w:pPr>")?;
                    let spot = ["<w:rPr", "<w:sectPr"].iter().filter_map(|t| xml[inner..close].find(t)).min().map_or(close, |s| inner + s);
                    xml.insert_str(spot, &value);
                }
                None => xml.insert_str(body, &format!("<w:pPr>{value}</w:pPr>")),
            }
        }
        ParaEdit::Bigger | ParaEdit::Smaller | ParaEdit::Font(_) => {
            let run = last_tag(&xml[..at], "w:r")?;
            let body = run + xml[run..].find('>')? + 1;
            if !xml[body..at].contains("<w:rPr>") {
                xml.insert_str(body, "<w:rPr></w:rPr>");
            }
            let inner = body + xml[body..].find("<w:rPr>")? + 7;
            let close = inner + xml[inner..].find("</w:rPr>")?;
            if let ParaEdit::Font(name) = edit {
                remove_tag(&mut xml, inner, close, "<w:rFonts ");
                let spot = match xml[inner..].strip_prefix("<w:rStyle ") {
                    Some(rest) => inner + 11 + rest.find('>')?,
                    None => inner,
                };
                xml.insert_str(spot, &format!("<w:rFonts w:ascii=\"{name}\" w:hAnsi=\"{name}\" w:cs=\"{name}\"/>"));
            } else {
                // Sizes are in half points.
                let old: u32 = xml[inner..close].split("<w:sz w:val=\"").nth(1)
                    .and_then(|s| s.split('"').next()?.parse().ok()).unwrap_or(22);
                let new = if matches!(edit, ParaEdit::Bigger) { (old + 4).min(192) } else { old.saturating_sub(4).max(12) };
                remove_tag(&mut xml, inner, close, "<w:sz ");
                let close = inner + xml[inner..].find("</w:rPr>")?;
                remove_tag(&mut xml, inner, close, "<w:szCs ");
                let close = inner + xml[inner..].find("</w:rPr>")?;
                let later = ["<w:highlight ", "<w:u ", "<w:shd ", "<w:vertAlign ", "<w:lang "];
                let spot = later.iter().filter_map(|t| xml[inner..close].find(t)).min().map_or(close, |s| inner + s);
                xml.insert_str(spot, &format!("<w:sz w:val=\"{new}\"/><w:szCs w:val=\"{new}\"/>"));
            }
        }
        ParaEdit::Bullet => {
            // A typed bullet, so it works without a numbering definition.
            let text = parts.get_mut(index)?;
            match text.strip_prefix("\u{2022} ") {
                Some(rest) => *text = rest.to_string(),
                None => text.insert_str(0, "\u{2022} "),
            }
            return Some(());
        }
        ParaEdit::Underline | ParaEdit::Color(_) => {
            let run = last_tag(&xml[..at], "w:r")?;
            let body = run + xml[run..].find('>')? + 1;
            if !xml[body..at].contains("<w:rPr>") {
                xml.insert_str(body, "<w:rPr></w:rPr>");
            }
            let inner = body + xml[body..].find("<w:rPr>")? + 7;
            let close = inner + xml[inner..].find("</w:rPr>")?;
            let mut later = vec!["<w:shd ", "<w:vertAlign ", "<w:lang "];
            let (name, value) = if let ParaEdit::Color(hex) = edit {
                later.extend(["<w:sz ", "<w:szCs ", "<w:highlight ", "<w:u "]);
                ("<w:color ", Some(format!("<w:color w:val=\"{hex}\"/>")))
            } else {
                let on = xml[inner..close].contains("<w:u ");
                ("<w:u ", (!on).then(|| "<w:u w:val=\"single\"/>".to_string()))
            };
            remove_tag(&mut xml, inner, close, name);
            if let Some(value) = value {
                let close = inner + xml[inner..].find("</w:rPr>")?;
                let spot = later.iter().filter_map(|t| xml[inner..close].find(t)).min().map_or(close, |s| inner + s);
                xml.insert_str(spot, &value);
            }
        }
        ParaEdit::Bold | ParaEdit::Italic => {
            let tag = if matches!(edit, ParaEdit::Bold) { "<w:b/>" } else { "<w:i/>" };
            let run = last_tag(&xml[..at], "w:r")?;
            let body = run + xml[run..].find('>')? + 1;
            if let Some(found) = xml[body..at].find(tag) {
                xml.replace_range(body + found..body + found + tag.len(), "");
            } else if let Some(props) = xml[body..at].find("<w:rPr>") {
                let mut spot = body + props + 7;
                // Word expects these elements in a fixed order.
                for earlier in ["<w:rStyle ", "<w:rFonts ", "<w:b/>", "<w:bCs/>"] {
                    if earlier == "<w:b/>" && tag == "<w:b/>" {
                        break;
                    }
                    if let Some(p) = xml[spot..at].find(earlier) {
                        spot += p + xml[spot + p..].find('>')? + 1;
                    }
                }
                xml.insert_str(spot, tag);
            } else {
                xml.insert_str(body, &format!("<w:rPr>{tag}</w:rPr>"));
            }
        }
    }
    *parts = split_texts(&xml);
    Some(())
}

/// Put new text where a selected line was. `areas` are its letter boxes.
/// With `remove`, the old text leaves the file and the page becomes a picture.
pub fn replace_line(doc: &mut Document, page: u32, areas: &[[f32; 4]], text: &str, remove: bool) -> Res<()> {
    let first = *areas.first().ok_or("select some text first")?;
    let b = areas.iter().fold(first, |a, r| [a[0].min(r[0]), a[1].min(r[1]), a[2].max(r[2]), a[3].max(r[3])]);
    let size = first[3] - first[1];
    if b[3] - b[1] > size * 1.8 {
        return Err("select one line at a time".into());
    }
    if remove {
        markup::erase(doc, page, (b[0], b[1]), (b[2], b[3]), [255, 255, 255])?;
    } else {
        cover(doc, page, (b[0], b[1]), (b[2], b[3]))?;
    }
    if text.trim().is_empty() {
        return Ok(());
    }
    // Extra width so that a longer line does not wrap.
    let right = b[0] + (b[2] - b[0]).max(text.chars().count() as f32 * size) + size;
    write_sized(doc, page, (b[0], b[1] - size * 0.3), (right, b[3]), text, size)
}

/// Change one text run with its own font if possible, otherwise redraw it in place.
/// Returns true if it had to be redrawn, which turns the page into a picture.
pub fn replace_run(doc: &mut Document, page: u32, at: usize, text: &str) -> Res<bool> {
    let old = textedit::items(doc, page)?.into_iter().find_map(|i| match i {
        textedit::Item::Text(p, t) if p == at => Some(t),
        _ => None,
    }).ok_or("text not found")?;
    if textedit::replace_text(doc, page, at, text).is_ok() {
        return Ok(false);
    }
    let mut bytes = Vec::new();
    doc.clone().save_to(&mut bytes)?;
    let letters = crate::glyphs::letters(&crate::open_pdf(bytes, "")?, page as usize - 1);
    let mut areas = crate::glyphs::search(&letters, &old);
    areas.truncate(old.chars().count());
    replace_line(doc, page, &areas, text, true)?;
    Ok(true)
}
