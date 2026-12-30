use docsy::{mcp, tools};
use lopdf::{dictionary, Document};
use serde_json::json;

#[test]
fn note_form_export_mcp() {
    let mut doc = Document::with_version("1.7");
    let root = doc.new_object_id();
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => root });
    doc.objects.insert(root, dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] }.into());
    let field = doc.add_object(dictionary! { "T" => lopdf::Object::string_literal("name") });
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => root,
        "AcroForm" => dictionary! { "Fields" => vec![field.into()] } });
    doc.trailer.set("Root", catalog);

    tools::add_note(&mut doc, 1, "hello").unwrap();
    assert!(tools::add_note(&mut doc, 9, "x").is_err());
    assert!(tools::fill_field(&mut doc, "name", "Rafi"));
    assert!(!tools::fill_field(&mut doc, "missing", "x"));
    let out = std::env::temp_dir().join("docsy_test.docx");
    tools::export(&doc, &out).unwrap();
    assert!(docsy::docx_text(&out).is_ok());
    let reply = mcp::handle(&json!({"id": 1, "method": "tools/list"})).unwrap();
    assert_eq!(reply["result"]["tools"].as_array().unwrap().len(), 22);
    // 18: feedback is checked before anything is sent.
    assert!(docsy::brand::send_feedback("ab", "bug", "").is_err());
    assert!(docsy::brand::send_feedback(&"x".repeat(2001), "bug", "").is_err());
    assert!(tools::info(&doc).contains("1 pages"));
}
