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
}

pub fn read(path: &Path) -> Result<Vec<Para>, Box<dyn std::error::Error>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    let mut xml = String::new();
    zip.by_name("word/document.xml")?.take(20_000_000).read_to_string(&mut xml)?;
    Ok(parse(&xml))
}

pub fn parse(xml: &str) -> Vec<Para> {
    let mut all = Vec::new();
    let mut para = Para::default();
    let mut run = Run::default();
    for seg in xml.split('<') {
        let (tag, text) = seg.split_once('>').unwrap_or((seg, ""));
        let name = tag.split([' ', '/']).find(|s| !s.is_empty()).unwrap_or("");
        let off = tag.contains("w:val=\"0\"") || tag.contains("w:val=\"false\"") || tag.contains("w:val=\"none\"");
        let closing = tag.starts_with('/');
        match name {
            "w:p" if closing => all.push(std::mem::take(&mut para)),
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
    }
}
