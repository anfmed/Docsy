use lopdf::{dictionary, Document, Object, ObjectId, Stream};

/// Copy attributes inherited from parent nodes onto each page.
pub fn flatten(doc: &mut Document) {
    for id in doc.get_pages().into_values() {
        for key in [&b"Resources"[..], b"MediaBox", b"CropBox", b"Rotate"] {
            let mut node = Some(id);
            for _ in 0..32 {
                let Some(dict) = node.and_then(|n| doc.get_dictionary(n).ok()) else { break };
                if let Ok(value) = dict.get(key).cloned() {
                    if let Ok(page) = doc.get_object_mut(id).and_then(|o| o.as_dict_mut()) {
                        page.set(key, value);
                    }
                    break;
                }
                node = dict.get(b"Parent").and_then(|o| o.as_reference()).ok();
            }
        }
    }
}

pub fn merge(docs: Vec<Document>) -> Document {
    let mut out = Document::with_version("1.7");
    let mut pages: Vec<ObjectId> = Vec::new();
    let mut next = 1;
    for mut doc in docs {
        flatten(&mut doc);
        doc.renumber_objects_with(next);
        next = doc.max_id + 1;
        pages.extend(doc.get_pages().into_values());
        out.objects.extend(doc.objects);
    }
    out.max_id = next;
    let root = (next, 0);
    for &id in &pages {
        if let Ok(page) = out.get_object_mut(id).and_then(|o| o.as_dict_mut()) {
            page.set("Parent", root);
        }
    }
    let kids: Vec<Object> = pages.iter().map(|&id| id.into()).collect();
    let tree = dictionary! { "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids };
    out.objects.insert(root, tree.into());
    let catalog = out.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    out.trailer.set("Root", catalog);
    out.prune_objects();
    out.renumber_objects();
    out
}

/// A new document holding only the given page (1-based).
pub fn extract(doc: &Document, page: u32) -> Document {
    let mut out = doc.clone();
    flatten(&mut out);
    let others: Vec<u32> = out.get_pages().into_keys().filter(|&p| p != page).collect();
    out.delete_pages(&others);
    out.prune_objects();
    out
}

pub fn watermark(doc: &mut Document, text: &str) -> Result<(), String> {
    if !text.chars().all(|c| c == ' ' || c.is_ascii_graphic()) {
        return Err("Watermark supports English letters only for now".into());
    }
    let text = text.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
    flatten(doc);
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
    for id in doc.get_pages().into_values() {
        let page = doc.get_dictionary(id).map_err(|e| e.to_string())?;
        let resolve = |o: &Object| doc.dereference(o).ok().and_then(|(_, v)| v.as_dict().ok().cloned());
        let mut resources = page.get(b"Resources").ok().and_then(resolve).unwrap_or_default();
        let mut fonts = resources.get(b"Font").ok().and_then(resolve).unwrap_or_default();
        let area: Vec<f32> = page
            .get(b"MediaBox")
            .and_then(|o| o.as_array())
            .map(|a| a.iter().filter_map(|n| n.as_float().ok()).collect())
            .unwrap_or_default();
        let (x, y) = match area[..] {
            [x0, y0, x1, y1] => ((x0 + x1) / 2.0, (y0 + y1) / 2.0),
            _ => (306.0, 396.0),
        };
        let shift = text.len() as f32 * 48.0 * 0.3 * 0.707;
        let mark = format!(
            "Q q BT /DocsyWM 48 Tf 0.75 g 0.707 0.707 -0.707 0.707 {} {} Tm ({text}) Tj ET Q",
            x - shift,
            y - shift
        );
        let mut contents: Vec<Object> = vec![doc.add_object(Stream::new(dictionary! {}, b"q".to_vec())).into()];
        contents.extend(doc.get_page_contents(id).into_iter().map(Object::from));
        contents.push(doc.add_object(Stream::new(dictionary! {}, mark.into_bytes())).into());
        fonts.set("DocsyWM", font);
        resources.set("Font", fonts);
        let page = doc.get_object_mut(id).and_then(|o| o.as_dict_mut()).map_err(|e| e.to_string())?;
        page.set("Resources", resources);
        page.set("Contents", contents);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Document {
        let mut doc = Document::with_version("1.7");
        let root = doc.new_object_id();
        let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => root });
        let tree = dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()],
            "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()] };
        doc.objects.insert(root, tree.into());
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
        doc.trailer.set("Root", catalog);
        doc
    }

    #[test]
    fn merge_watermark_extract_render() {
        let mut doc = merge(vec![sample(), sample()]);
        assert_eq!(doc.get_pages().len(), 2);
        watermark(&mut doc, "DRAFT (1)").unwrap();
        let mut one = extract(&doc, 2);
        assert_eq!(one.get_pages().len(), 1);
        let mut bytes = Vec::new();
        one.save_to(&mut bytes).unwrap();
        let image = crate::draw(&crate::open_pdf(bytes, "").unwrap(), 0, 1.0, false);
        assert_eq!(image.size, [200, 200]);
        assert!(image.pixels.iter().any(|p| p.r() < 250), "watermark not drawn");
    }
}
