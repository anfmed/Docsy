use docsy::{convert, pages};

#[test]
fn ranges_reorder_and_print() {
    assert_eq!(pages::parse_range("3, 1-2", 5).unwrap(), vec![1, 2, 3]);
    assert!(pages::parse_range("4-9", 5).is_err());
    let icon: std::path::PathBuf = "assets/icon.png".into();
    let mut doc = convert::images_to_pdf(&[icon.clone(), icon.clone(), icon]).unwrap();
    let first = doc.get_pages()[&1];
    pages::reorder(&mut doc, 1, 3).unwrap();
    assert_eq!(doc.get_pages()[&3], first);
    pages::rotate(&mut doc, &[1]).unwrap();
    pages::delete(&mut doc, &[2]).unwrap();
    assert_eq!(doc.get_pages().len(), 2);
    assert!(pages::delete(&mut doc, &[1, 2]).is_err());
    let dir = std::env::temp_dir().join(format!("docsy-print-{}", std::process::id()));
    let html = pages::print_page(&doc, &dir).unwrap();
    assert!(std::fs::read_to_string(html).unwrap().contains("2.png"));
}
