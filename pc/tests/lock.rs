use lopdf::{dictionary, Document};

#[test]
fn locked_file_needs_password() {
    let mut doc = Document::with_version("1.7");
    let root = doc.new_object_id();
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => root });
    doc.objects.insert(root, dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()],
        "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()] }.into());
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root });
    doc.trailer.set("Root", catalog);

    let path = std::env::temp_dir().join("docsy_lock.pdf");
    docsy::lock::lock(&doc, "s3cret").unwrap().save(&path).unwrap();
    assert!(docsy::lock::load(&path, "").is_err());
    assert!(docsy::lock::load(&path, "wrong").is_err());
    assert_eq!(docsy::lock::load(&path, "s3cret").unwrap().get_pages().len(), 1);
    let bytes = std::fs::read(&path).unwrap();
    assert!(docsy::open_pdf(bytes.clone(), "wrong").is_err());
    assert_eq!(docsy::open_pdf(bytes, "s3cret").unwrap().pages().len(), 1);
}
