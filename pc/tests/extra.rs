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

#[test]
fn edits_docx_paragraphs() {
    use extra::ParaEdit::*;
    let mut parts = extra::split_texts("<w:body><w:p><w:r><w:t>one</w:t></w:r></w:p></w:body>");
    extra::edit_paragraph(&mut parts, 1, Bold).unwrap();
    assert!(parts[0].contains("<w:rPr><w:b/></w:rPr>"));
    extra::edit_paragraph(&mut parts, 1, AddAfter).unwrap();
    assert_eq!(parts.len(), 5);
    extra::edit_paragraph(&mut parts, 1, Delete).unwrap();
    assert_eq!((parts.len(), parts[1].as_str()), (3, "New text"));
}

#[test]
fn sets_size_font_and_alignment() {
    use extra::ParaEdit::*;
    let mut parts = extra::split_texts("<w:p><w:r><w:t>x</w:t></w:r></w:p>");
    for edit in [Align("left"), Align("center"), Bigger, Bigger, Font("Arial")] {
        extra::edit_paragraph(&mut parts, 1, edit).unwrap();
    }
    assert_eq!(parts[0].matches("<w:jc ").count(), 1);
    assert!(parts[0].contains("<w:sz w:val=\"30\"/>") && parts[0].contains("Arial"));
}

#[test]
fn replaces_a_line_and_removes_the_old_one() {
    let mut doc = docsy::convert::images_to_pdf(&["assets/icon.png".into()]).unwrap();
    let area = [[10.0, 10.0, 60.0, 22.0]];
    extra::replace_line(&mut doc, 1, &area, "নতুন লাইন", true).unwrap();
    extra::replace_line(&mut doc, 1, &area, "New", false).unwrap();
    assert!(extra::replace_line(&mut doc, 1, &[], "x", false).is_err());
    assert!(extra::replace_line(&mut doc, 1, &[[0.0, 0.0, 9.0, 10.0], [0.0, 60.0, 9.0, 70.0]], "x", false).is_err());
}

#[test]
fn bangla_replaces_a_run_by_redrawing_it() {
    let mut doc = docsy::convert::images_to_pdf(&["assets/logo.png".into()]).unwrap();
    let page = doc.get_pages()[&1];
    let text = doc.add_object(lopdf::Stream::new(dictionary! {}, b"BT /F 14 Tf 20 100 Td (Hello) Tj ET".to_vec()));
    let font = dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" };
    let dict = doc.get_object_mut(page).unwrap().as_dict_mut().unwrap();
    dict.set("Contents", text);
    dict.set("Resources", dictionary! { "Font" => dictionary! { "F" => font } });
    assert!(extra::replace_run(&mut doc, 1, 3, "বাংলা").unwrap(), "should be redrawn");
}
