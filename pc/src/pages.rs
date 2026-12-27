//! Page ranges, reordering and printing.
use crate::{extra, ops};
use lopdf::{Document, Object};
use std::path::{Path, PathBuf};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// "1-3,5" as sorted page numbers, each within 1..=count.
pub fn parse_range(text: &str, count: u32) -> Res<Vec<u32>> {
    let mut pages = std::collections::BTreeSet::new();
    for part in text.split(',') {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let (a, b): (u32, u32) = (a.trim().parse()?, b.trim().parse()?);
        if a == 0 || a > b || b > count {
            return Err(format!("pages must be between 1 and {count}").into());
        }
        pages.extend(a..=b);
    }
    Ok(pages.into_iter().collect())
}

/// Keep only the listed pages.
pub fn keep(doc: &mut Document, pages: &[u32]) -> Res<()> {
    if pages.is_empty() {
        return Err("at least one page must remain".into());
    }
    ops::flatten(doc);
    let others: Vec<u32> = doc.get_pages().into_keys().filter(|p| !pages.contains(p)).collect();
    doc.delete_pages(&others);
    doc.prune_objects();
    Ok(())
}

pub fn delete(doc: &mut Document, pages: &[u32]) -> Res<()> {
    let rest: Vec<u32> = doc.get_pages().into_keys().filter(|p| !pages.contains(p)).collect();
    keep(doc, &rest)
}

pub fn rotate(doc: &mut Document, pages: &[u32]) -> Res<()> {
    ops::flatten(doc);
    for (number, id) in doc.get_pages() {
        if pages.contains(&number) {
            let page = doc.get_object_mut(id)?.as_dict_mut()?;
            let angle = page.get(b"Rotate").and_then(|o| o.as_i64()).unwrap_or(0);
            page.set("Rotate", Object::Integer((angle + 90).rem_euclid(360)));
        }
    }
    Ok(())
}

/// Move page `from` so that it becomes page `to`.
pub fn reorder(doc: &mut Document, from: u32, to: u32) -> Res<()> {
    let mut at = from;
    while at != to && (1..=doc.get_pages().len() as u32).contains(&to) {
        let next = extra::move_page(doc, at, to > at)?;
        if next == at {
            break;
        }
        at = next;
    }
    Ok(())
}

/// Write page pictures and an HTML page that opens the browser's print dialog.
pub fn print_page(doc: &Document, folder: &Path) -> Res<PathBuf> {
    let _ = std::fs::remove_dir_all(folder);
    std::fs::create_dir_all(folder)?;
    let mut html = String::from("<!doctype html><meta charset=\"utf-8\"><title>Print</title><style>@page{margin:0}body{margin:0}img{display:block;width:100%;max-height:100vh;object-fit:contain;break-after:page}</style>");
    for page in doc.get_pages().into_keys() {
        crate::convert::page_to_png(doc, page, &folder.join(format!("{page}.png")))?;
        html.push_str(&format!("<img src=\"{page}.png\">"));
    }
    html.push_str("<script>onload=()=>print()</script>");
    let file = folder.join("print.html");
    std::fs::write(&file, html)?;
    Ok(file)
}

pub fn file_url(path: &Path) -> String {
    let text = path.display().to_string().replace('\\', "/").replace('%', "%25").replace(' ', "%20").replace('#', "%23").replace('?', "%3F");
    format!("file:///{}", text.trim_start_matches('/'))
}
