use docsy::extra;
use lopdf::{dictionary, Document};

#[test]
fn pages_text_and_docx() {
    let mut doc = Document::with_version("1.7");
    let root = doc.new_object_id();
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => root });
    doc.objects.insert(root, dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()],
        "MediaBox" => vec![0.into(), 0.into(), 300.into(), 300.into()] }.into());
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    doc.trailer.set("Root", catalog);

    extra::blank_after(&mut doc, 1).unwrap();
    assert_eq!(extra::move_page(&mut doc, 1, true).unwrap(), 2);
    assert_eq!(doc.get_pages()[&2], page);
    extra::number_pages(&mut doc).unwrap();
    extra::write_text(&mut doc, 1, (20.0, 20.0), (200.0, 60.0), "বাংলা লেখা").unwrap();
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    let image = docsy::draw(&docsy::open_pdf(bytes, "").unwrap(), 0, 1.0, false);
    assert!(image.pixels.iter().take(300 * 100).any(|p| p.r() < 120), "text not drawn");

    let parts = extra::split_texts(r#"<w:tab/><w:t xml:space="preserve">a &amp; b</w:t><w:t/>"#);
    assert_eq!((parts.len(), parts[1].as_str()), (3, "a & b"));
}
