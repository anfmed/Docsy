#[test]
fn converts_word_when_libreoffice_exists() {
    let dir = std::env::temp_dir().join(format!("docsy-office-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let doc = docsy::convert::images_to_pdf(&["assets/icon.png".into()]).unwrap();
    let file = dir.join("sample name.docx");
    docsy::tools::export(&doc, &file).unwrap();
    match docsy::office::to_pdf(&file) {
        Ok(pdf) => assert!(docsy::open_pdf(std::fs::read(pdf).unwrap(), "").is_ok()),
        Err(e) => assert!(e.contains("Install Microsoft Word"), "{e}"),
    }
}
