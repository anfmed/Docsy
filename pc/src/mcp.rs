//! Minimal MCP server over stdio (newline-delimited JSON-RPC).
use crate::{ops, tools};
use lopdf::Document;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

fn call(name: &str, a: &Value) -> Result<String, Box<dyn std::error::Error>> {
    let s = |k: &str| a[k].as_str().ok_or_else(|| format!("missing {k}"));
    let doc = Document::load(s("path")?)?;
    // Never overwrite an existing file.
    let out = || -> Result<&str, String> {
        let o = s("output")?;
        if std::path::Path::new(o).exists() { Err("output already exists".into()) } else { Ok(o) }
    };
    match name {
        "pdf_text" => return Ok(doc.get_pages().into_keys().map(|p| tools::page_text(&doc, p)).collect()),
        "pdf_search" => return Ok(format!("pages: {:?}", tools::search(&doc, s("query")?))),
        "pdf_export" => tools::export(&doc, out()?.as_ref())?,
        "pdf_watermark" => {
            let mut doc = doc;
            ops::watermark(&mut doc, s("text")?)?;
            doc.save(out()?)?;
        }
        "pdf_extract_pages" | "pdf_rotate" | "pdf_delete_pages" => {
            let mut doc = doc;
            let list = crate::pages::parse_range(s("pages")?, doc.get_pages().len() as u32)?;
            match name {
                "pdf_extract_pages" => crate::pages::keep(&mut doc, &list)?,
                "pdf_rotate" => crate::pages::rotate(&mut doc, &list)?,
                _ => crate::pages::delete(&mut doc, &list)?,
            }
            doc.save(out()?)?;
        }
        "pdf_form_fields" => return Ok(tools::text_fields(&doc).iter().map(|(n, v)| format!("{n}={v}\n")).collect()),
        "pdf_fill_field" => {
            let mut doc = doc;
            if !tools::fill_field(&mut doc, s("field")?, s("value")?) {
                return Err("no such field".into());
            }
            doc.save(out()?)?;
        }
        "pdf_merge" => {
            crate::ops::merge(vec![doc, Document::load(s("path2")?)?]).save(out()?)?;
        }
        "pdf_lock" => {
            crate::lock::lock(&doc, s("password")?)?.save(out()?)?;
        }
        "pdf_annotations" => return Ok(tools::annotations(&doc, s("page")?.parse()?).join("\n")),
        "pdf_extract_images" => return Ok(format!("{} saved", crate::convert::extract_images(&doc, s("folder")?.as_ref())?)),
        "pdf_blank_page" | "pdf_move_page" | "pdf_title" | "pdf_compress" => {
            let mut doc = doc;
            match name {
                "pdf_blank_page" => crate::extra::blank_after(&mut doc, s("page")?.parse()?)?,
                "pdf_move_page" => crate::pages::reorder(&mut doc, s("page")?.parse()?, s("to")?.parse()?)?,
                "pdf_title" => crate::convert::set_title(&mut doc, s("title")?)?,
                _ => {
                    doc.prune_objects();
                    doc.compress();
                }
            }
            doc.save(out()?)?;
        }
        "pdf_redact" => {
            let mut doc = doc;
            let n = |k: &str| -> Result<f32, Box<dyn std::error::Error>> { Ok(s(k)?.parse()?) };
            crate::markup::redact(&mut doc, s("page")?.parse()?, (n("left")?, n("top")?), (n("right")?, n("bottom")?))?;
            doc.save(out()?)?;
        }
        "pdf_info" => return Ok(tools::info(&doc)),
        "pdf_replace_text" => {
            let mut doc = doc;
            let n = crate::extra::replace_all(&mut doc, s("find")?, s("new")?)?;
            doc.save(out()?)?;
            return Ok(format!("{n} changed"));
        }
        "pdf_add_note" => {
            let mut doc = doc;
            tools::add_note(&mut doc, s("page")?.parse()?, s("text")?)?;
            doc.save(out()?)?;
        }
        "pdf_number_pages" => {
            let mut doc = doc;
            crate::extra::number_pages(&mut doc)?;
            doc.save(out()?)?;
        }
        _ => return Err("unknown tool".into()),
    }
    Ok("done".into())
}

pub fn handle(req: &Value) -> Option<Value> {
    let id = req.get("id")?;
    let result = match req["method"].as_str()? {
        "initialize" => json!({"protocolVersion": "2024-11-05", "capabilities": {"tools": {}},
            "serverInfo": {"name": "docsy", "version": env!("CARGO_PKG_VERSION")}}),
        "tools/list" => {
            let list: Vec<Value> = [("pdf_text", vec!["path"]), ("pdf_search", vec!["path", "query"]),
                ("pdf_export", vec!["path", "output"]), ("pdf_watermark", vec!["path", "text", "output"]),
                ("pdf_extract_pages", vec!["path", "pages", "output"]), ("pdf_rotate", vec!["path", "pages", "output"]),
                ("pdf_delete_pages", vec!["path", "pages", "output"]), ("pdf_number_pages", vec!["path", "output"]), ("pdf_info", vec!["path"]), ("pdf_annotations", vec!["path", "page"]),
                ("pdf_extract_images", vec!["path", "folder"]), ("pdf_blank_page", vec!["path", "page", "output"]),
                ("pdf_move_page", vec!["path", "page", "to", "output"]), ("pdf_title", vec!["path", "title", "output"]),
                ("pdf_compress", vec!["path", "output"]), ("pdf_redact", vec!["path", "page", "left", "top", "right", "bottom", "output"]), ("pdf_form_fields", vec!["path"]),
                ("pdf_fill_field", vec!["path", "field", "value", "output"]), ("pdf_merge", vec!["path", "path2", "output"]),
                ("pdf_lock", vec!["path", "password", "output"]),
                ("pdf_replace_text", vec!["path", "find", "new", "output"]), ("pdf_add_note", vec!["path", "page", "text", "output"])]
                .iter()
                .map(|(name, keys)| {
                    let props: serde_json::Map<String, Value> =
                        keys.iter().map(|k| (k.to_string(), json!({"type": "string"}))).collect();
                    json!({"name": name, "description": name.replace('_', " "),
                        "inputSchema": {"type": "object", "properties": props, "required": keys}})
                })
                .collect();
            json!({ "tools": list })
        }
        "tools/call" => {
            let p = &req["params"];
            let (text, failed) = match call(p["name"].as_str().unwrap_or(""), &p["arguments"]) {
                Ok(t) => (t, false),
                Err(e) => (e.to_string(), true),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": failed})
        }
        "ping" => json!({}),
        _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "unknown method"}})),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

pub fn serve() -> std::io::Result<()> {
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        if let Some(reply) = serde_json::from_str(&line?).ok().and_then(|r| handle(&r)) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}
