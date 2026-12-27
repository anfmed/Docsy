use docsy::ops;
use lopdf::Document;

const USAGE: &str = "docsy-cli merge OUT.pdf IN.pdf...
docsy-cli split IN.pdf PAGE OUT.pdf
docsy-cli pages IN.pdf 1-3,5 OUT.pdf
docsy-cli watermark IN.pdf TEXT OUT.pdf
docsy-cli text IN.pdf
docsy-cli search IN.pdf QUERY
docsy-cli export IN.pdf OUT.md|OUT.docx
docsy-cli note IN.pdf PAGE TEXT OUT.pdf
docsy-cli fill IN.pdf FIELD VALUE OUT.pdf
docsy-cli mcp
docsy-cli ocr IN.pdf OUT.pdf
docsy-cli img2pdf OUT.pdf PICTURE...
docsy-cli png IN.pdf PAGE OUT.png
docsy-cli lock IN.pdf PASSWORD OUT.pdf
docsy-cli unlock IN.pdf PASSWORD OUT.pdf";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a[..] {
        ["merge", out, ref inputs @ ..] if !inputs.is_empty() => {
            let docs = inputs.iter().map(Document::load).collect::<Result<Vec<_>, _>>()?;
            ops::merge(docs).save(out)?;
        }
        ["split", input, page, out] => {
            let doc = Document::load(input)?;
            let page: u32 = page.parse()?;
            if !doc.get_pages().contains_key(&page) {
                return Err("no such page".into());
            }
            ops::extract(&doc, page).save(out)?;
        }
        ["watermark", input, text, out] => {
            let mut doc = Document::load(input)?;
            ops::watermark(&mut doc, text)?;
            doc.save(out)?;
        }
        ["text", input] => {
            let doc = Document::load(input)?;
            let pages: Vec<u32> = doc.get_pages().into_keys().collect();
            println!("{}", doc.extract_text(&pages)?);
        }
        ["search", input, query] => println!("{:?}", docsy::tools::search(&Document::load(input)?, query)),
        ["export", input, out] => docsy::tools::export(&Document::load(input)?, out.as_ref())?,
        ["note", input, page, text, out] => {
            let mut doc = Document::load(input)?;
            docsy::tools::add_note(&mut doc, page.parse()?, text)?;
            doc.save(out)?;
        }
        ["fill", input, field, value, out] => {
            let mut doc = Document::load(input)?;
            if !docsy::tools::fill_field(&mut doc, field, value) {
                return Err("no such field".into());
            }
            doc.save(out)?;
        }
        ["lock", input, password, out] => {
            docsy::lock::lock(&Document::load(input)?, password)?.save(out)?;
        }
        ["unlock", input, password, out] => {
            docsy::lock::load(input.as_ref(), password)?.save(out)?;
        }
        ["ocr", input, out] => {
            docsy::extra::searchable(&Document::load(input)?)?.save(out)?;
        }
        ["img2pdf", out, ref files @ ..] => {
            let files: Vec<_> = files.iter().map(std::path::PathBuf::from).collect();
            docsy::convert::images_to_pdf(&files)?.save(out)?;
        }
        ["png", input, page, out] => docsy::convert::page_to_png(&Document::load(input)?, page.parse()?, out.as_ref())?,
        ["pages", input, range, out] => {
            let mut doc = Document::load(input)?;
            let list = docsy::pages::parse_range(range, doc.get_pages().len() as u32)?;
            docsy::pages::keep(&mut doc, &list)?;
            doc.save(out)?;
        }
        ["mcp"] => docsy::mcp::serve()?,
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
