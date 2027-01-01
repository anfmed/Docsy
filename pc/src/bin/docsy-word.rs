#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! DOCX viewer and on-page editor, drawn by the system WebView. No Office needed.
use std::{borrow::Cow, path::PathBuf};
use tao::{event::{Event, WindowEvent}, event_loop::{ControlFlow, EventLoopBuilder}, window::WindowBuilder};
use wry::{http::Response, WebViewBuilder};

macro_rules! asset { ($name:literal) => { include_bytes!(concat!("../../../android/app/src/main/assets/word/", $name)).as_slice() }; }

fn page(docx: &[u8]) -> Vec<u8> {
    let script = |code: &str| format!("<script>{code}</script>");
    #[cfg(windows)]
    let fonts = String::new(); // Calibri and Cambria come with Windows.
    #[cfg(not(windows))]
    let fonts = {
    let mut fonts = String::new();
    for (family, weight, style, file) in [
        ("Calibri", "normal", "normal", asset!("Carlito-Regular.ttf")), ("Calibri", "bold", "normal", asset!("Carlito-Bold.ttf")),
        ("Calibri", "normal", "italic", asset!("Carlito-Italic.ttf")), ("Cambria", "normal", "normal", asset!("Caladea-Regular.ttf")),
        ("Cambria", "bold", "normal", asset!("Caladea-Bold.ttf")),
    ] {
        fonts += &format!("@font-face{{font-family:'{family}';font-weight:{weight};font-style:{style};src:local('{family}'),url(data:font/ttf;base64,{})}}", base64(file));
    }
        fonts
    };
    let bar = "<nav><button onclick=\"edit(this)\">Edit</button><button onclick=\"build().then(function(d){window.ipc.postMessage(d)})\">Save as</button>\
        <button onclick=\"format('b')\"><b>B</b></button><button onclick=\"format('i')\"><i>I</i></button><button onclick=\"format('u')\"><u>U</u></button>\
        <button onclick=\"addParagraph()\">+ Paragraph</button><button onclick=\"addTable()\">+ Table</button><button onclick=\"addPicture()\">+ Picture</button><button onclick=\"zoom(-.1)\">\u{2212}</button><button onclick=\"zoom(.1)\">+</button></nav>";
    let css = "body{margin:0;background:#191a1f}nav{position:sticky;top:0;z-index:9;display:flex;gap:8px;padding:8px;background:#23262e}\
        button{font:14px 'Segoe UI',sans-serif;background:#4f6ef7;color:#fff;border:0;border-radius:8px;padding:8px 16px}\
        .docx-wrapper{background:#191a1f!important}";
    let tools = "var z=1;function zoom(d){z=Math.min(3,Math.max(.4,z+d));document.getElementById('page').style.zoom=z}\
        function edit(b){document.querySelectorAll('[data-i]').forEach(function(s){s.contentEditable='plaintext-only'});b.textContent='Editing: click any text'}";
    format!(
        "<!doctype html><meta charset=\"utf-8\"><style>{fonts}{css}</style><body>{bar}<div id=\"page\"></div>{}{}{}{}",
        script(std::str::from_utf8(asset!("jszip.min.js")).unwrap_or_default()),
        script(std::str::from_utf8(asset!("docx-preview.min.js")).unwrap_or_default()),
        script(&format!("var EDIT=true,LOCKED=true,DATA='{}';{tools}", base64(docx))),
        script(std::str::from_utf8(asset!("page.js")).unwrap_or_default()),
    )
    .into_bytes()
}

fn base64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() / 3 * 4 + 4);
    for c in data.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// Put the edited pieces back into the file and save it under a new name.
/// The page sends the whole new file as base64.
fn save(source: &std::path::Path, message: &str) -> Result<(), String> {
    let bytes = unbase64(message).filter(|b| b.starts_with(b"PK")).ok_or("The document could not be read back")?;
    let Some(out) = rfd::FileDialog::new().add_filter("Word", &["docx"]).save_file() else { return Ok(()) };
    if std::fs::canonicalize(&out).ok() == std::fs::canonicalize(source).ok() {
        return Err("Save under a new name".into());
    }
    std::fs::write(out, bytes).map_err(|e| e.to_string())
}

fn unbase64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut n, mut bits) = (Vec::new(), 0u32, 0);
    for c in text.bytes().filter(|&c| c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        n = (n << 6 | v as u32) & 0xFFFFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    Some(out)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = PathBuf::from(std::env::args_os().nth(1).ok_or("usage: docsy-word file.docx")?);
    let html = std::sync::Mutex::new(Some(page(&std::fs::read(&path)?)));
    let events = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = events.create_proxy();
    let title = format!("{} - Docsy", path.file_name().unwrap_or_default().to_string_lossy());
    let window = WindowBuilder::new().with_title(title).with_inner_size(tao::dpi::LogicalSize::new(760.0, 460.0))
        .with_maximized(true).build(&events)?;
    window.set_maximized(true);
    let builder = WebViewBuilder::new()
        .with_custom_protocol("docsy".into(), move |_, _| {
            Response::builder().header("Content-Type", "text/html; charset=utf-8")
                .body(Cow::Owned(html.lock().ok().and_then(|mut h| h.take()).unwrap_or_default())).unwrap_or_default()
        })
        // Links inside a document never leave the page.
        .with_navigation_handler(|url| url.starts_with("docsy:") || url.starts_with("http://docsy."))
        .with_ipc_handler(move |request| {
            let _ = proxy.send_event(request.into_body());
        })
        .with_url("docsy://localhost/");
    // Fewer helper processes and no GPU process: this is where WebView2 spends memory.
    #[cfg(windows)]
    let builder = {
        use wry::WebViewBuilderExtWindows;
        builder.with_additional_browser_args(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,BackForwardCache \
             --disable-gpu --disable-gpu-compositing --in-process-gpu --renderer-process-limit=1 \
             --disable-extensions --disable-background-networking --disable-component-update --disable-sync \
             --js-flags=--max-old-space-size=128",
        )
    };
    #[cfg(not(target_os = "linux"))]
    let _view = builder.build(&window)?;
    #[cfg(target_os = "linux")]
    let _view = {
        use {tao::platform::unix::WindowExtUnix, wry::WebViewBuilderExtUnix};
        builder.build_gtk(window.default_vbox().ok_or("no window area")?)?
    };
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(message) => {
                if let Err(e) = save(&path, &message) {
                    rfd::MessageDialog::new().set_description(e).show();
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            // In the background, WebView2 is told to give memory back.
            #[cfg(windows)]
            Event::WindowEvent { event: WindowEvent::Focused(focused), .. } => {
                use wry::{MemoryUsageLevel, WebViewExtWindows};
                let _ = _view.set_memory_usage_level(if focused { MemoryUsageLevel::Normal } else { MemoryUsageLevel::Low });
            }
            _ => {}
        }
    })
}
