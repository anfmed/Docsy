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
                ("pdf_export", vec!["path", "output"]), ("pdf_watermark", vec!["path", "text", "output"])]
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
