use docsy::textedit::{self, Item};
use lopdf::{dictionary, Document, Stream};

#[test]
fn edits_existing_text() {
    let mut doc = Document::with_version("1.7");
    let root = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "ABCDEF+Arial" });
    let text = doc.add_object(Stream::new(dictionary! {}, b"BT /F1 12 Tf 10 10 Td [(Old) -20 ( text)] TJ ET".to_vec()));
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => root, "Contents" => text,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } } });
    doc.objects.insert(root, dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] }.into());
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    doc.trailer.set("Root", catalog);

    let Item::Text(at, old) = textedit::items(&doc, 1).unwrap()[0].clone() else { panic!() };
    assert_eq!(old, "Old text");
    textedit::replace_text(&mut doc, 1, at, "New text").unwrap();
    assert!(textedit::items(&doc, 1).unwrap().iter().any(|i| matches!(i, Item::Text(_, t) if t == "New text")));
}

#[test]
fn moves_and_replaces_an_image() {
    let mut doc = Document::with_version("1.7");
    let root = doc.new_object_id();
    let image = doc.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 1,
        "Height" => 1, "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8 }, vec![0]));
    let draw = doc.add_object(Stream::new(dictionary! {}, b"q 100 0 0 50 0 0 cm /Im Do Q".to_vec()));
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => root, "Contents" => draw,
        "Resources" => dictionary! { "XObject" => dictionary! { "Im" => image } } });
    doc.objects.insert(root, dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] }.into());
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    doc.trailer.set("Root", catalog);

    let Item::Image(at) = textedit::items(&doc, 1).unwrap()[0].clone() else { panic!() };
    textedit::move_image(&mut doc, 1, at, 10.0, 5.0, 2.0).unwrap();
    let text = String::from_utf8(doc.get_page_content(page)).unwrap();
    assert!(text.contains("0.1 0.1 cm"), "{text}");
    let Item::Image(at) = textedit::items(&doc, 1).unwrap()[0].clone() else { panic!() };
    textedit::replace_image(&mut doc, 1, at, "assets/icon.png".as_ref()).unwrap();
    assert!(matches!(textedit::items(&doc, 1).unwrap()[0], Item::Image(_)));
}
