use std::{io::Read, path::Path};

#[derive(Default, Debug, Clone)]
pub struct Run {
    pub color: Option<[u8; 3]>,
    /// Points; 0 means the default.
    pub size: f32,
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
    pub style: String,
    /// 0 left, 1 centre, 2 right.
    pub align: u8,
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
    let styles = String::from_utf8(part("word/styles.xml").unwrap_or_default())?;
    apply_styles(&mut paras, &styles);
    let rels = String::from_utf8(part("word/_rels/document.xml.rels").unwrap_or_default())?;
    let attr = |tag: &str, key: &str| tag.split(key).nth(1).and_then(|s| s.split('"').next()).map(String::from);
    for para in &mut paras {
        load_pictures(para, &rels, &attr, &mut part);
    }
    Ok(paras)
}

/// Fill in colour, size, bold, italic and alignment from the named styles.
pub fn apply_styles(paras: &mut [Para], styles: &str) {
    let blocks: std::collections::HashMap<&str, &str> = styles
        .split("<w:style ")
        .skip(1)
        .filter_map(|b| Some((b.split("w:styleId=\"").nth(1)?.split('"').next()?, b.split("</w:style>").next()?.split_once('>')?.1)))
        .collect();
    for para in paras {
        for cell in &mut para.cells {
            apply_styles(std::slice::from_mut(cell), styles);
        }
        let mut id = if para.style.is_empty() { "Normal".to_string() } else { para.style.clone() };
        for _ in 0..10 {
            let Some(block) = blocks.get(id.as_str()) else { break };
            let found = parse(&format!("<w:p><w:r>{block}<w:t>x</w:t></w:r></w:p>"));
            if let Some((style, run)) = found.first().and_then(|p| Some((p, p.runs.first()?))) {
                if para.align == 0 {
                    para.align = style.align;
                }
                for r in &mut para.runs {
                    r.color = r.color.or(run.color);
                    r.bold |= run.bold;
                    r.italic |= run.italic;
                    if r.size == 0.0 {
                        r.size = run.size;
                    }
                }
            }
            id = block.split("<w:basedOn w:val=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("").into();
        }
    }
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
            "w:color" | "w:sz" | "w:jc" => {
                let val = tag.split("w:val=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("");
                if name == "w:jc" {
                    para.align = match val { "center" => 1, "right" | "end" => 2, _ => 0 };
                } else if name == "w:sz" {
                    run.size = val.parse::<f32>().unwrap_or(0.0) / 2.0;
                } else if let Some(n) = u32::from_str_radix(val, 16).ok().filter(|_| val.len() == 6) {
                    run.color = Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]);
                }
            }
            "w:numPr" if !closing => para.bullet = true,
            "w:pStyle" => {
                para.style = tag.split("w:val=\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("").into();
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
                para.runs.push(Run { text, ..run.clone() });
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
        let mut s = super::parse(r#"<w:p><w:pPr><w:pStyle w:val="X"/></w:pPr><w:r><w:t>a</w:t></w:r></w:p>"#);
        super::apply_styles(&mut s, r#"<w:style w:styleId="X"><w:basedOn w:val="Y"/><w:rPr><w:sz w:val="40"/></w:rPr></w:style><w:style w:styleId="Y"><w:rPr><w:color w:val="FF0000"/></w:rPr></w:style>"#);
        assert_eq!((s[0].runs[0].size, s[0].runs[0].color), (20.0, Some([255, 0, 0])));
        let t = super::parse("<w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl>");
        assert_eq!((t.len(), t[0].cells.len()), (1, 2));
    }
}
