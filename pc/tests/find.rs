use docsy::{convert, glyphs, tools};
use lopdf::{dictionary, Document, Stream};

#[test]
fn highlight_annotations_and_pictures() {
    let mut doc = convert::images_to_pdf(&["assets/icon.png".into()]).unwrap();
    let dir = std::env::temp_dir().join(format!("docsy-img-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(convert::extract_images(&doc, &dir).unwrap(), 1);

    tools::add_note(&mut doc, 1, "hello").unwrap();
    assert_eq!(tools::annotations(&doc, 1), vec!["Text hello"]);
    tools::delete_annotation(&mut doc, 1, 0).unwrap();
    assert!(tools::annotations(&doc, 1).is_empty());

    let page = doc.get_pages()[&1];
    let text = doc.add_object(Stream::new(dictionary! {}, b"BT /F 10 Tf 20 30 Td (Hello World) Tj ET".to_vec()));
    let font = dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" };
    let dict = doc.get_object_mut(page).unwrap().as_dict_mut().unwrap();
    dict.set("Contents", text);
    dict.set("Resources", dictionary! { "Font" => dictionary! { "F" => font } });
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    let letters = glyphs::letters(&docsy::open_pdf(bytes, "").unwrap(), 0);
    assert_eq!(glyphs::search(&letters, "world").len(), 5);
    assert_eq!(glyphs::select(&letters, (0.0, 0.0), (500.0, 500.0)).0, "Hello World");
}
