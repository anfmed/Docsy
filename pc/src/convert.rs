//! Pictures to PDF, PDF to pictures, and document title.
use lopdf::{dictionary, Document, Object, Stream, StringFormat};
use std::path::{Path, PathBuf};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// One page per picture, sized for 150 dots per inch.
pub fn images_to_pdf(files: &[PathBuf]) -> Res<Document> {
    if files.is_empty() {
        return Err("no pictures chosen".into());
    }
    let mut doc = Document::with_version("1.7");
    let root = doc.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    for file in files {
        let rgb = image::open(file)?.to_rgb8();
        let (w, h) = rgb.dimensions();
        let mut picture = Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64,
            "Height" => h as i64, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 }, rgb.into_raw());
        picture.compress()?;
        let picture = doc.add_object(picture);
        let (pw, ph) = (w as f32 * 0.48, h as f32 * 0.48);
        let draw = format!("q {pw} 0 0 {ph} 0 0 cm /Im Do Q").into_bytes();
        let content = doc.add_object(Stream::new(dictionary! {}, draw));
        kids.push(doc.add_object(dictionary! { "Type" => "Page", "Parent" => root, "Contents" => content,
            "MediaBox" => vec![0.into(), 0.into(), pw.into(), ph.into()],
            "Resources" => dictionary! { "XObject" => dictionary! { "Im" => picture } } }).into());
    }
    doc.objects.insert(root, dictionary! { "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids }.into());
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    doc.trailer.set("Root", catalog);
    Ok(doc)
}

/// Save one page (1-based) as a PNG at twice its size.
pub fn page_to_png(doc: &Document, page: u32, out: &Path) -> Res<()> {
    let mut bytes = Vec::new();
    doc.clone().save_to(&mut bytes)?;
    let pdf = crate::open_pdf(bytes, "")?;
    if page == 0 || page as usize > pdf.pages().len() {
        return Err("no such page".into());
    }
    let image = crate::draw(&pdf, page as usize - 1, 2.0, false);
    let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
    image::save_buffer_with_format(out, &rgba, image.size[0] as u32, image.size[1] as u32,
        image::ColorType::Rgba8, image::ImageFormat::Png)?;
    Ok(())
}

pub fn set_title(doc: &mut Document, title: &str) -> Res<()> {
    let mut bytes = vec![0xFE, 0xFF];
    bytes.extend(title.encode_utf16().flat_map(u16::to_be_bytes));
    let value = Object::String(bytes, StringFormat::Hexadecimal);
    let existing = doc.trailer.get(b"Info").and_then(|o| o.as_reference()).ok();
    match existing {
        Some(id) => doc.get_object_mut(id)?.as_dict_mut()?.set("Title", value),
        None => {
            let info = doc.add_object(dictionary! { "Title" => value });
            doc.trailer.set("Info", info);
        }
    }
    Ok(())
}

/// Save the pictures stored in the PDF (JPEG, or 8 bit RGB and grey). Returns how many.
pub fn extract_images(doc: &Document, folder: &Path) -> Res<usize> {
    let mut count = 0;
    for (id, object) in &doc.objects {
        let Ok(stream) = object.as_stream() else { continue };
        let name = |k: &[u8]| stream.dict.get(k).and_then(|o| o.as_name()).ok();
        let number = |k: &[u8]| stream.dict.get(k).and_then(|o| o.as_i64()).unwrap_or(0) as u32;
        if name(b"Subtype") != Some(b"Image") {
            continue;
        }
        let file = folder.join(format!("image-{}", id.0));
        if name(b"Filter") == Some(b"DCTDecode") {
            std::fs::write(file.with_extension("jpg"), &stream.content)?;
            count += 1;
            continue;
        }
        let color = match name(b"ColorSpace") {
            Some(b"DeviceRGB") => image::ColorType::Rgb8,
            Some(b"DeviceGray") => image::ColorType::L8,
            _ => continue,
        };
        let data = if stream.dict.get(b"Filter").is_ok() { stream.decompressed_content() } else { Ok(stream.content.clone()) };
        let (w, h) = (number(b"Width"), number(b"Height"));
        let expected = w as u64 * h as u64 * color.bytes_per_pixel() as u64;
        if let Ok(data) = data {
            if number(b"BitsPerComponent") == 8 && data.len() as u64 == expected {
                image::save_buffer(file.with_extension("png"), &data, w, h, color)?;
                count += 1;
            }
        }
    }
    Ok(count)
}
