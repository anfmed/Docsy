use docsy::ops;
use lopdf::Document;

const USAGE: &str = "docsy-cli merge OUT.pdf IN.pdf...
docsy-cli split IN.pdf PAGE OUT.pdf
docsy-cli watermark IN.pdf TEXT OUT.pdf
docsy-cli text IN.pdf
docsy-cli search IN.pdf QUERY
docsy-cli export IN.pdf OUT.md|OUT.docx
docsy-cli note IN.pdf PAGE TEXT OUT.pdf
docsy-cli fill IN.pdf FIELD VALUE OUT.pdf
docsy-cli mcp";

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
        ["mcp"] => docsy::mcp::serve()?,
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
