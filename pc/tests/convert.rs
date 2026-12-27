use docsy::{brand, convert, extra};

#[test]
fn pictures_title_recent_and_run_style() {
    let mut doc = convert::images_to_pdf(&["assets/icon.png".into()]).unwrap();
    convert::set_title(&mut doc, "বাংলা").unwrap();
    let out = std::env::temp_dir().join("docsy_page.png");
    convert::page_to_png(&doc, 1, &out).unwrap();
    assert!(convert::page_to_png(&doc, 2, &out).is_err());
    let mut small = Vec::new();
    doc.save_modern(&mut small).unwrap();
    assert_eq!(docsy::open_pdf(small, "").unwrap().pages().len(), 1);

    std::env::set_var("DOCSY_HOME", std::env::temp_dir().join(format!("docsy-recent-{}", std::process::id())));
    brand::remember(&out);
    brand::remember(&out);
    assert_eq!(brand::recent(), vec![out]);

    let mut parts = extra::split_texts("<w:p><w:r><w:t>x</w:t></w:r></w:p>");
    for edit in [extra::ParaEdit::Underline, extra::ParaEdit::Color("C00000"), extra::ParaEdit::Bullet] {
        extra::edit_paragraph(&mut parts, 1, edit).unwrap();
    }
    assert!(parts[0].contains("<w:color w:val=\"C00000\"/><w:u w:val=\"single\"/>"), "{}", parts[0]);
    assert!(parts[1].starts_with('\u{2022}'));
}
