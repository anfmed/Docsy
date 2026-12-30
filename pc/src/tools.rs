use lopdf::{dictionary, Document, Object, StringFormat};
use std::{io::Write, path::Path};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

pub fn page_text(doc: &Document, page: u32) -> String {
    doc.extract_text(&[page]).unwrap_or_default()
}

/// 1-based pages containing the query, ignoring case.
pub fn search(doc: &Document, query: &str) -> Vec<u32> {
    let q = query.to_lowercase();
    doc.get_pages().into_keys().filter(|&p| page_text(doc, p).to_lowercase().contains(&q)).collect()
}

/// Text export. The extension picks the format: .docx, otherwise Markdown.
pub fn export(doc: &Document, out: &Path) -> Res<()> {
    let pages: Vec<String> = doc.get_pages().into_keys().map(|p| page_text(doc, p)).collect();
    if !out.extension().is_some_and(|e| e.eq_ignore_ascii_case("docx")) {
        let md: String = pages.iter().enumerate().map(|(i, t)| format!("## Page {}\n\n{t}\n", i + 1)).collect();
        return Ok(std::fs::write(out, md)?);
    }
    let esc = |s: &str| {
        let clean: String = s.chars().filter(|&c| c >= ' ' || c == '\t').collect();
        clean.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    };
    let body: String = pages
        .iter()
        .flat_map(|t| t.lines())
        .map(|l| format!("<w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", esc(l)))
        .collect();
    let parts = [
        ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_string()),
        ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string()),
        ("word/document.xml", format!(r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#)),
    ];
    let mut zip = zip::ZipWriter::new(std::fs::File::create(out)?);
    for (name, data) in parts {
        zip.start_file(name, zip::write::SimpleFileOptions::default())?;
        zip.write_all(data.as_bytes())?;
    }
    zip.finish()?;
    Ok(())
}

fn pdf_string(text: &str) -> Object {
    if text.is_ascii() {
        return Object::string_literal(text);
    }
    let mut bytes = vec![0xFE, 0xFF];
    bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    Object::String(bytes, StringFormat::Hexadecimal)
}

/// Add a sticky note near the top left of a page.
pub fn add_note(doc: &mut Document, page: u32, text: &str) -> Res<()> {
    let id = *doc.get_pages().get(&page).ok_or("no such page")?;
    let note = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Text", "Contents" => pdf_string(text),
        "Rect" => vec![40.into(), 700.into(), 60.into(), 720.into()]
    });
    let old = doc.get_dictionary(id)?.get(b"Annots").ok();
    let mut list = old
        .and_then(|o| doc.dereference(o).ok())
        .and_then(|(_, o)| o.as_array().ok().cloned())
        .unwrap_or_default();
    list.push(note.into());
    doc.get_object_mut(id)?.as_dict_mut()?.set("Annots", list);
    Ok(())
}

/// Fill a text field by its own name. Returns false if there is no such field.
pub fn fill_field(doc: &mut Document, name: &str, value: &str) -> bool {
    let found = doc.objects.iter().find_map(|(id, o)| {
        let d = o.as_dict().ok()?;
        (d.get(b"T").ok()?.as_str().ok()? == name.as_bytes()).then_some(*id)
    });
    let Some(id) = found else { return false };
    if let Ok(d) = doc.get_object_mut(id).and_then(|o| o.as_dict_mut()) {
        d.set("V", pdf_string(value));
        d.remove(b"AP");
    }
    // Ask the reader to redraw field appearances.
    let form = doc.catalog().ok().and_then(|c| c.get(b"AcroForm").ok().cloned());
    match form {
        Some(Object::Reference(r)) => {
            if let Ok(f) = doc.get_object_mut(r).and_then(|o| o.as_dict_mut()) {
                f.set("NeedAppearances", true);
            }
        }
        Some(Object::Dictionary(mut f)) => {
            f.set("NeedAppearances", true);
            if let Ok(c) = doc.catalog_mut() {
                c.set("AcroForm", f);
            }
        }
        _ => {}
    }
    true
}

/// Text form fields as (name, current value).
pub fn text_fields(doc: &Document) -> Vec<(String, String)> {
    let text = |o: &Object| match o.as_str() {
        Ok([0xFE, 0xFF, rest @ ..]) => {
            let units: Vec<u16> = rest.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&units)
        }
        Ok(b) => String::from_utf8_lossy(b).into_owned(),
        Err(_) => String::new(),
    };
    doc.objects
        .values()
        .filter_map(|o| {
            let d = o.as_dict().ok()?;
            if d.get(b"FT").ok()?.as_name().ok()? != b"Tx" {
                return None;
            }
            Some((text(d.get(b"T").ok()?), d.get(b"V").map(text).unwrap_or_default()))
        })
        .collect()
}

fn annotation_list(doc: &Document, page: u32) -> Vec<Object> {
    doc.get_pages().get(&page)
        .and_then(|&id| doc.get_dictionary(id).ok()?.get(b"Annots").ok())
        .and_then(|o| doc.dereference(o).ok())
        .and_then(|x| x.1.as_array().ok().cloned())
        .unwrap_or_default()
}

/// Kind and text of each annotation on a page, in order.
pub fn annotations(doc: &Document, page: u32) -> Vec<String> {
    annotation_list(doc, page).iter().map(|o| {
        let d = doc.dereference(o).ok().and_then(|x| x.1.as_dict().ok());
        let get = |k: &[u8]| d.and_then(|d| d.get(k).ok());
        let kind = get(b"Subtype").and_then(|o| o.as_name().ok()).map(String::from_utf8_lossy).unwrap_or_default();
        let text = get(b"Contents").and_then(|o| o.as_str().ok()).map(String::from_utf8_lossy).unwrap_or_default();
        format!("{kind} {}", text.chars().filter(|c| !c.is_control()).take(40).collect::<String>())
    }).collect()
}

pub fn delete_annotation(doc: &mut Document, page: u32, index: usize) -> Res<()> {
    let mut list = annotation_list(doc, page);
    if index >= list.len() {
        return Err("no such annotation".into());
    }
    list.remove(index);
    let id = *doc.get_pages().get(&page).ok_or("no such page")?;
    doc.get_object_mut(id)?.as_dict_mut()?.set("Annots", list);
    doc.prune_objects();
    Ok(())
}

/// Short facts about a document.
pub fn info(doc: &Document) -> String {
    let fields = text_fields(doc).len();
    format!("PDF {}, {} pages, {fields} text fields", doc.version, doc.get_pages().len())
}
