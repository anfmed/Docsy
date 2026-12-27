use lopdf::{dictionary, Document, Object, ObjectId, Stream};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    View,
    Highlight,
    Draw,
    Redact,
    Text,
    Form,
    Write,
    Cover,
    Line,
}

fn inherited(doc: &Document, id: ObjectId, key: &[u8]) -> Option<Object> {
    let mut node = Some(id);
    for _ in 0..32 {
        let dict = doc.get_dictionary(node?).ok()?;
        if let Ok(v) = dict.get(key) {
            return doc.dereference(v).ok().map(|x| x.1.clone());
        }
        node = dict.get(b"Parent").and_then(|o| o.as_reference()).ok();
    }
    None
}

/// Map a point on the displayed page (top-left origin, in points) to PDF space.
pub fn to_pdf(area: [f32; 4], rotate: i64, u: f32, v: f32) -> (f32, f32) {
    let [x0, y0, x1, y1] = area;
    match rotate.rem_euclid(360) {
        90 => (x0 + v, y0 + u),
        180 => (x1 - u, y0 + v),
        270 => (x1 - v, y1 - u),
        _ => (x0 + u, y1 - v),
    }
}

/// The visible box and rotation of a page.
pub fn frame(doc: &Document, id: ObjectId) -> ([f32; 4], i64) {
    let area = inherited(doc, id, b"CropBox")
        .or_else(|| inherited(doc, id, b"MediaBox"))
        .and_then(|o| o.as_array().ok().map(|a| a.iter().filter_map(|n| n.as_float().ok()).collect::<Vec<_>>()))
        .and_then(|a| <[f32; 4]>::try_from(a).ok())
        .unwrap_or([0.0, 0.0, 612.0, 792.0]);
    (area, inherited(doc, id, b"Rotate").and_then(|o| o.as_i64().ok()).unwrap_or(0))
}

/// Draw extra content over a page, registering one resource it uses.
pub fn append(doc: &mut Document, id: ObjectId, ops: &str, kind: &str, name: &str, value: Object) -> Res<()> {
    let mut resources = inherited(doc, id, b"Resources").and_then(|o| o.as_dict().ok().cloned()).unwrap_or_default();
    let mut group = resources
        .get(kind.as_bytes())
        .ok()
        .and_then(|o| doc.dereference(o).ok())
        .and_then(|x| x.1.as_dict().ok().cloned())
        .unwrap_or_default();
    group.set(name, value);
    resources.set(kind, group);
    let mut contents: Vec<Object> = vec![doc.add_object(Stream::new(dictionary! {}, b"q".to_vec())).into()];
    contents.extend(doc.get_page_contents(id).into_iter().map(Object::from));
    contents.push(doc.add_object(Stream::new(dictionary! {}, format!("Q q {ops} Q").into_bytes())).into());
    let dict = doc.get_object_mut(id)?.as_dict_mut()?;
    dict.set("Resources", resources);
    dict.set("Contents", contents);
    Ok(())
}

/// Highlight a dragged box, or draw a freehand line (also used for signatures).
pub fn mark(doc: &mut Document, page: u32, tool: Tool, points: &[(f32, f32)]) -> Res<()> {
    let id = *doc.get_pages().get(&page).ok_or("no such page")?;
    let (area, rotate) = frame(doc, id);
    let p: Vec<(f32, f32)> = points.iter().map(|&(u, v)| to_pdf(area, rotate, u, v)).collect();
    let (Some(&a), Some(&b)) = (p.first(), p.last()) else { return Ok(()) };
    let ops = if tool == Tool::Highlight {
        format!("/DocsyHL gs 1 0.9 0.2 rg {} {} {} {} re f", a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
    } else {
        let line: String = p[1..].iter().map(|q| format!(" {} {} l", q.0, q.1)).collect();
        format!("0.05 0.1 0.45 RG 1.8 w 1 J 1 j {} {} m{line} S", a.0, a.1)
    };

    let multiply = dictionary! { "Type" => "ExtGState", "BM" => "Multiply" };
    append(doc, id, &ops, "ExtGState", "DocsyHL", multiply.into())
}

/// Replace the page with a picture of itself with the box blacked out,
/// so the hidden text and images are no longer in the file.
pub fn redact(doc: &mut Document, page: u32, from: (f32, f32), to: (f32, f32)) -> Res<()> {
    erase(doc, page, from, to, [0, 0, 0])
}

/// Like `redact`, filling the box with any colour.
pub fn erase(doc: &mut Document, page: u32, from: (f32, f32), to: (f32, f32), fill: [u8; 3]) -> Res<()> {
    let id = *doc.get_pages().get(&page).ok_or("no such page")?;
    let mut bytes = Vec::new();
    doc.clone().save_to(&mut bytes)?;
    let pdf = crate::open_pdf(bytes, "")?;
    let index = page as usize - 1;
    let (w, h) = pdf.pages()[index].render_dimensions();
    let image = crate::draw(&pdf, index, 2.0, false);
    let [iw, ih] = image.size;
    let (sx, sy) = (iw as f32 / w, ih as f32 / h);
    let xs = (from.0.min(to.0) * sx).floor()..(from.0.max(to.0) * sx).ceil();
    let ys = (from.1.min(to.1) * sy).floor()..(from.1.max(to.1) * sy).ceil();
    let mut rgb = Vec::with_capacity(iw * ih * 3);
    for (i, c) in image.pixels.iter().enumerate() {
        let hidden = xs.contains(&((i % iw) as f32)) && ys.contains(&((i / iw) as f32));
        rgb.extend(if hidden { fill } else { [c.r(), c.g(), c.b()] });
    }
    let mut picture = Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image",
        "Width" => iw as i64, "Height" => ih as i64, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 }, rgb);
    picture.compress()?;
    let picture = doc.add_object(picture);
    let content = doc.add_object(Stream::new(dictionary! {}, format!("q {w} 0 0 {h} 0 0 cm /Im Do Q").into_bytes()));
    let parent = doc.get_dictionary(id)?.get(b"Parent")?.clone();
    let new = dictionary! { "Type" => "Page", "Parent" => parent, "Contents" => content, "Rotate" => 0,
        "MediaBox" => vec![0.into(), 0.into(), w.into(), h.into()],
        "CropBox" => vec![0.into(), 0.into(), w.into(), h.into()],
        "Resources" => dictionary! { "XObject" => dictionary! { "Im" => picture } } };
    doc.objects.insert(id, new.into());
    // The structure tree can repeat page text.
    doc.catalog_mut()?.remove(b"StructTreeRoot");
    doc.prune_objects();
    Ok(())
}
