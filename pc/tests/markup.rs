use docsy::markup::{self, Tool};
use lopdf::{dictionary, Document, Object, Stream};

#[test]
fn mapping_marks_and_redaction() {
    let area = [0.0, 0.0, 200.0, 100.0];
    assert_eq!(markup::to_pdf(area, 0, 10.0, 20.0), (10.0, 80.0));
    assert_eq!(markup::to_pdf(area, 90, 10.0, 20.0), (20.0, 10.0));

    let mut doc = Document::with_version("1.7");
    let root = doc.new_object_id();
    let text = doc.add_object(Stream::new(dictionary! {}, b"BT (SECRET) Tj ET".to_vec()));
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => root, "Contents" => text });
    doc.objects.insert(root, dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()],
        "MediaBox" => vec![Object::from(0), 0.into(), 200.into(), 100.into()] }.into());
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    doc.trailer.set("Root", catalog);

    markup::mark(&mut doc, 1, Tool::Highlight, &[(10.0, 10.0), (50.0, 30.0)]).unwrap();
    markup::mark(&mut doc, 1, Tool::Draw, &[(5.0, 5.0), (20.0, 25.0)]).unwrap();
    markup::redact(&mut doc, 1, (0.0, 0.0), (100.0, 50.0)).unwrap();
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    assert!(!bytes.windows(6).any(|w| w == b"SECRET"));
    let image = docsy::draw(&docsy::open_pdf(bytes, "").unwrap(), 0, 1.0, false);
    assert_eq!(image.pixels[10 * image.size[0] + 10].r(), 0);
}
