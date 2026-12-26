use std::{io::Read, path::Path};

#[derive(Default, Debug)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Default, Debug)]
pub struct Para {
    /// 0 is body text, 1 and up are heading levels.
    pub heading: u8,
    pub bullet: bool,
    pub runs: Vec<Run>,
    /// Table row: one entry per cell.
    pub cells: Vec<Para>,
    /// Relationship id of a picture, and its file bytes.
    pub image: Option<String>,
    pub picture: Vec<u8>,
}

pub fn read(path: &Path) -> Result<Vec<Para>, Box<dyn std::error::Error>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    let mut part = |name: &str| -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let mut data = Vec::new();
        zip.by_name(name)?.take(20_000_000).read_to_end(&mut data)?;
        Ok(data)
    };
    let mut paras = parse(&String::from_utf8(part("word/document.xml")?)?);
    let rels = String::from_utf8(part("word/_rels/document.xml.rels").unwrap_or_default())?;
    let attr = |tag: &str, key: &str| tag.split(key).nth(1).and_then(|s| s.split('"').next()).map(String::from);
    for para in &mut paras {
        load_pictures(para, &rels, &attr, &mut part);
    }
    Ok(paras)
}

type Part<'a> = dyn FnMut(&str) -> Result<Vec<u8>, Box<dyn std::error::Error>> + 'a;

fn load_pictures(p: &mut Para, rels: &str, attr: &dyn Fn(&str, &str) -> Option<String>, part: &mut Part) {
    if let Some(id) = &p.image {
        let id = format!("Id=\"{id}\"");
        let target = rels.split('<').find(|t| t.contains(&id)).and_then(|t| attr(t, "Target=\""));
        if let Some(target) = target {
            p.picture = part(&format!("word/{}", target.trim_start_matches("/word/"))).unwrap_or_default();
        }
    }
    for cell in &mut p.cells {
        load_pictures(cell, rels, attr, part);
    }
}

pub fn parse(xml: &str) -> Vec<Para> {
    let mut all = Vec::new();
    let mut para = Para::default();
    let mut run = Run::default();
    // The table row being built, while inside one.
    let mut row: Option<Vec<Para>> = None;
    for seg in xml.split('<') {
        let (tag, text) = seg.split_once('>').unwrap_or((seg, ""));
        let name = tag.split([' ', '/']).find(|s| !s.is_empty()).unwrap_or("");
        let off = tag.contains("w:val=\"0\"") || tag.contains("w:val=\"false\"") || tag.contains("w:val=\"none\"");
        let closing = tag.starts_with('/');
        match name {
            "w:tr" if !closing => row = Some(Vec::new()),
            "w:tr" => all.push(Para { cells: row.take().unwrap_or_default(), ..Default::default() }),
            "w:tc" if closing => {
                if let Some(row) = &mut row {
                    row.push(std::mem::take(&mut para));
                }
            }
            "w:p" if closing && row.is_some() => para.runs.push(Run { text: "\n".into(), ..Default::default() }),
            "w:p" if closing => all.push(std::mem::take(&mut para)),
            "a:blip" => para.image = tag.split("r:embed=\"").nth(1).and_then(|s| s.split('"').next()).map(String::from),
            "w:r" if !closing => run = Run::default(),
            "w:b" => run.bold = !off,
            "w:i" => run.italic = !off,
            "w:u" => run.underline = !off,
            "w:numPr" if !closing => para.bullet = true,
            "w:pStyle" => {
                if let Some(level) = tag.split("Heading").nth(1) {
                    para.heading = level.chars().next().and_then(|c| c.to_digit(10)).unwrap_or(1) as u8;
                } else if tag.contains("\"Title\"") {
                    para.heading = 1;
                }
            }
            "w:tab" if !closing => para.runs.push(Run { text: "\t".into(), ..Default::default() }),
            "w:t" if !closing => {
                let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"")
                    .replace("&apos;", "'").replace("&amp;", "&");
                para.runs.push(Run { text, bold: run.bold, italic: run.italic, underline: run.underline });
            }
            _ => {}
        }
    }
    all
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_formatting() {
        let p = super::parse(r#"<w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Hi</w:t></w:r><w:r><w:t> there</w:t></w:r></w:p>"#);
        assert_eq!(p[0].heading, 2);
        assert!(p[0].runs[0].bold && !p[0].runs[1].bold);
        let t = super::parse("<w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl>");
        assert_eq!((t.len(), t[0].cells.len()), (1, 2));
    }
}
