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
    Ok((id, Content::decode(&doc.get_page_content(id)?)?))
}

/// Text runs that can be edited (simple fonts, English characters) and images.
pub fn items(doc: &Document, number: u32) -> Res<Vec<Item>> {
    let (id, content) = page(doc, number)?;
    let res = resources(doc, id);
    let fonts = dict_of(doc, res.get(b"Font").ok());
    let xobjects = dict_of(doc, res.get(b"XObject").ok());
    let mut simple = false;
    let mut found = Vec::new();
    for (i, op) in content.operations.iter().enumerate() {
        let name = op.operands.first().and_then(|o| o.as_name().ok());
        match op.operator.as_str() {
            "Tf" => {
                let font = dict_of(doc, name.and_then(|n| fonts.get(n).ok()));
                simple = font.get(b"Subtype").and_then(|o| o.as_name()).is_ok_and(|s| s != b"Type0");
            }
            "Tj" | "TJ" if simple => {
                let parts: Vec<&Object> = match op.operands.first() {
                    Some(Object::Array(a)) => a.iter().collect(),
                    other => other.into_iter().collect(),
                };
                let bytes: Vec<u8> = parts.iter().filter_map(|o| o.as_str().ok()).flatten().copied().collect();
                if !bytes.is_empty() && bytes.iter().all(|b| (32..127).contains(b)) {
                    found.push(Item::Text(i, String::from_utf8_lossy(&bytes).into_owned()));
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
    if !text.chars().all(|c| c == ' ' || c.is_ascii_graphic()) {
        return Err("Only English characters can be typed for now".into());
    }
    let (id, mut content) = page(doc, number)?;
    let mut res = resources(doc, id);
    let mut fonts = dict_of(doc, res.get(b"Font").ok());
    let current = content.operations.get(..at).ok_or("text not found")?.iter().rev()
        .find(|o| o.operator == "Tf").ok_or("no font")?.operands.clone();
    let name = current.first().ok_or("no font")?.as_name()?;
    let font = dict_of(doc, fonts.get(name).ok());
    let subset = font.get(b"BaseFont").and_then(|o| o.as_name()).is_ok_and(|n| n.contains(&b'+'));
    let show = Operation::new("Tj", vec![Object::string_literal(text)]);
    let new = if subset {
        let helvetica = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1",
            "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
        fonts.set("DocsyF", helvetica);
        res.set("Font", fonts);
        doc.get_object_mut(id)?.as_dict_mut()?.set("Resources", res);
        let size = current.get(1).ok_or("no size")?.clone();
        vec![Operation::new("Tf", vec!["DocsyF".into(), size]), show, Operation::new("Tf", current.clone())]
    } else {
        vec![show]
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
