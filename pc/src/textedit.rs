use lopdf::{content::{Content, Operation}, dictionary, Dictionary, Document, Object, ObjectId, Stream};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// Position of the operator in the page content, and its text.
    Text(usize, String),
    Image(usize),
}

fn dict_of(doc: &Document, o: Option<&Object>) -> Dictionary {
    o.and_then(|o| doc.dereference(o).ok()).and_then(|x| x.1.as_dict().ok().cloned()).unwrap_or_default()
}

fn resources(doc: &Document, id: ObjectId) -> Dictionary {
    let mut node = Some(id);
    for _ in 0..32 {
        let Some(dict) = node.and_then(|n| doc.get_dictionary(n).ok()) else { break };
        if let Ok(r) = dict.get(b"Resources") {
            return dict_of(doc, Some(r));
        }
        node = dict.get(b"Parent").and_then(|o| o.as_reference()).ok();
    }
    Dictionary::new()
}

fn page(doc: &Document, number: u32) -> Res<(ObjectId, Content)> {
    let id = *doc.get_pages().get(&number).ok_or("no such page")?;
    Ok((id, Content::decode(&doc.get_page_content(id))?))
}

/// Text runs that can be edited (simple fonts, English characters) and images.
pub fn items(doc: &Document, number: u32) -> Res<Vec<Item>> {
    let (id, content) = page(doc, number)?;
    let res = resources(doc, id);
    let fonts = dict_of(doc, res.get(b"Font").ok());
    let xobjects = dict_of(doc, res.get(b"XObject").ok());
    let mut font = Dictionary::new();
    let mut found = Vec::new();
    for (i, op) in content.operations.iter().enumerate() {
        let name = op.operands.first().and_then(|o| o.as_name().ok());
        match op.operator.as_str() {
            "Tf" => font = dict_of(doc, name.and_then(|n| fonts.get(n).ok())),
            "Tj" | "TJ" => {
                let parts: Vec<&Object> = match op.operands.first() {
                    Some(Object::Array(a)) => a.iter().collect(),
                    other => other.into_iter().collect(),
                };
                let bytes: Vec<u8> = parts.iter().filter_map(|o| o.as_str().ok()).flatten().copied().collect();
                let text = font.get_font_encoding(doc).ok().and_then(|e| Document::decode_text(&e, &bytes).ok());
                if let Some(text) = text.filter(|t| !t.is_empty() && !t.chars().any(|c| c.is_control() || c == '\u{FFFD}')) {
                    found.push(Item::Text(i, text));
                }
            }
            "Do" => {
                let object = dict_of_stream(doc, name.and_then(|n| xobjects.get(n).ok()));
                if object {
                    found.push(Item::Image(i));
                }
            }
            _ => {}
        }
    }
    Ok(found)
}

fn dict_of_stream(doc: &Document, o: Option<&Object>) -> bool {
    o.and_then(|o| doc.dereference(o).ok())
        .and_then(|x| x.1.as_stream().ok())
        .is_some_and(|s| s.dict.get(b"Subtype").and_then(|o| o.as_name()).is_ok_and(|n| n == b"Image"))
}

fn write(doc: &mut Document, id: ObjectId, content: Content) -> Res<()> {
    // A new stream, so pages sharing the old one are not changed.
    let stream = doc.add_object(Stream::new(dictionary! {}, content.encode()?));
    doc.get_object_mut(id)?.as_dict_mut()?.set("Contents", stream);
    Ok(())
}

/// Replace one text run. Embedded subset fonts may lack letters, so those use Helvetica.
pub fn replace_text(doc: &mut Document, number: u32, at: usize, text: &str) -> Res<()> {
    let (id, mut content) = page(doc, number)?;
    let mut res = resources(doc, id);
    let mut fonts = dict_of(doc, res.get(b"Font").ok());
    let current = content.operations.get(..at).ok_or("text not found")?.iter().rev()
        .find(|o| o.operator == "Tf").ok_or("no font")?.operands.clone();
    let name = current.first().ok_or("no font")?.as_name()?;
    let font = dict_of(doc, fonts.get(name).ok());
    let composite = font.get(b"Subtype").and_then(|o| o.as_name()).is_ok_and(|s| s == b"Type0");
    let subset = font.get(b"BaseFont").and_then(|o| o.as_name()).is_ok_and(|n| n.contains(&b'+'));
    // Indic scripts need shaping, which writing character codes cannot do.
    let shaped = text.chars().any(|c| ('\u{0900}'..='\u{0DFF}').contains(&c));
    let own = font.get_font_encoding(doc).ok().and_then(|e| {
        let bytes = Document::encode_text(&e, text);
        Document::decode_text(&e, &bytes).is_ok_and(|back| back == text).then_some(bytes)
    });
    let new = match own.filter(|_| !shaped && (composite || !subset)) {
        Some(bytes) => vec![Operation::new("Tj", vec![Object::String(bytes, lopdf::StringFormat::Hexadecimal)])],
        None if text.chars().all(|c| c == ' ' || c.is_ascii_graphic()) => {
            let helvetica = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1",
                "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
            fonts.set("DocsyF", helvetica);
            res.set("Font", fonts);
            doc.get_object_mut(id)?.as_dict_mut()?.set("Resources", res);
            let size = current.get(1).ok_or("no size")?.clone();
            vec![Operation::new("Tf", vec!["DocsyF".into(), size]), Operation::new("Tj", vec![Object::string_literal(text)]),
                Operation::new("Tf", current.clone())]
        }
        None => return Err("This font lacks those letters. Use 'Edit a text line' instead".into()),
    };
    content.operations.splice(at..=at, new);
    write(doc, id, content)
}

/// Stop drawing an image on this page. This is not redaction.
pub fn delete_image(doc: &mut Document, number: u32, at: usize) -> Res<()> {
    let (id, mut content) = page(doc, number)?;
    if content.operations.get(at).is_none_or(|o| o.operator != "Do") {
        return Err("image not found".into());
    }
    content.operations.remove(at);
    write(doc, id, content)
}

/// Current transform (a b c d) in effect at an operator.
fn matrix_at(ops: &[Operation], at: usize) -> [f32; 4] {
    let mut m = [1.0, 0.0, 0.0, 1.0];
    let mut stack = Vec::new();
    for op in &ops[..at] {
        match op.operator.as_str() {
            "q" => stack.push(m),
            "Q" => m = stack.pop().unwrap_or(m),
            "cm" => {
                let n: Vec<f32> = op.operands.iter().filter_map(|o| o.as_float().ok()).collect();
                if let [a, b, c, d, ..] = n[..] {
                    m = [a * m[0] + b * m[2], a * m[1] + b * m[3], c * m[0] + d * m[2], c * m[1] + d * m[3]];
                }
            }
            _ => {}
        }
    }
    m
}

/// Move an image by (dx, dy) in page units (y up) and resize it from its lower left corner.
pub fn move_image(doc: &mut Document, number: u32, at: usize, dx: f32, dy: f32, scale: f32) -> Res<()> {
    let (id, mut content) = page(doc, number)?;
    let op = content.operations.get(at).filter(|o| o.operator == "Do").ok_or("image not found")?.clone();
    let [a, b, c, d] = matrix_at(&content.operations, at);
    let det = a * d - b * c;
    if det.abs() < 1e-6 || scale <= 0.0 {
        return Err("this image cannot be moved".into());
    }
    let (x, y) = ((dx * d - dy * c) / det, (dy * a - dx * b) / det);
    let cm = Operation::new("cm", [scale, 0.0, 0.0, scale, x, y].map(Object::from).to_vec());
    content.operations.splice(at..=at, [Operation::new("q", vec![]), cm, op, Operation::new("Q", vec![])]);
    write(doc, id, content)
}

/// Show a different picture in the same place.
pub fn replace_image(doc: &mut Document, number: u32, at: usize, file: &std::path::Path) -> Res<()> {
    let (id, mut content) = page(doc, number)?;
    if content.operations.get(at).is_none_or(|o| o.operator != "Do") {
        return Err("image not found".into());
    }
    let rgba = image::open(file)?.to_rgba8();
    let (w, h) = rgba.dimensions();
    // Transparent areas become white.
    let rgb: Vec<u8> = rgba.pixels().flat_map(|p| {
        let a = p[3] as u32;
        [0, 1, 2].map(|i| ((p[i] as u32 * a + 255 * (255 - a)) / 255) as u8)
    }).collect();
    let mut stream = Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64,
        "Height" => h as i64, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 }, rgb);
    stream.compress()?;
    let picture = doc.add_object(stream);
    let name = format!("DocsyIm{}", picture.0);
    let mut res = resources(doc, id);
    let mut xobjects = dict_of(doc, res.get(b"XObject").ok());
    xobjects.set(name.as_str(), picture);
    res.set("XObject", xobjects);
    doc.get_object_mut(id)?.as_dict_mut()?.set("Resources", res);
    content.operations[at].operands = vec![Object::Name(name.into_bytes())];
    write(doc, id, content)
}
