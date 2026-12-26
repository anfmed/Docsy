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
