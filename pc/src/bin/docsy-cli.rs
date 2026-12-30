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
docsy-cli highlight|redact IN.pdf PAGE LEFT TOP RIGHT BOTTOM OUT.pdf
docsy-cli delete-note IN.pdf PAGE INDEX OUT.pdf
docsy-cli version
docsy-cli sign IN.pdf CERT.p12 OUT.pdf   (password from DOCSY_CERT_PASSWORD)
docsy-cli fields IN.pdf
docsy-cli annotations IN.pdf PAGE
docsy-cli blank IN.pdf PAGE OUT.pdf
docsy-cli info IN.pdf
docsy-cli replace IN.pdf FIND NEW OUT.pdf
docsy-cli images IN.pdf FOLDER
docsy-cli move IN.pdf FROM TO OUT.pdf
docsy-cli rotate|delete IN.pdf 1-3,5 OUT.pdf
docsy-cli number IN.pdf OUT.pdf
docsy-cli compress IN.pdf OUT.pdf
docsy-cli title IN.pdf TITLE OUT.pdf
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
        [action @ ("rotate" | "delete"), input, range, out] => {
            let mut doc = Document::load(input)?;
            let list = docsy::pages::parse_range(range, doc.get_pages().len() as u32)?;
            if action == "rotate" { docsy::pages::rotate(&mut doc, &list)?; } else { docsy::pages::delete(&mut doc, &list)?; }
            doc.save(out)?;
        }
        ["number", input, out] => {
            let mut doc = Document::load(input)?;
            docsy::extra::number_pages(&mut doc)?;
            doc.save(out)?;
        }
        ["compress", input, out] => {
            let mut doc = Document::load(input)?;
            doc.prune_objects();
            doc.compress();
            doc.save_modern(&mut std::fs::File::create(out)?)?;
        }
        ["title", input, title, out] => {
            let mut doc = Document::load(input)?;
            docsy::convert::set_title(&mut doc, title)?;
            doc.save(out)?;
        }
        ["info", input] => println!("{}", docsy::tools::info(&Document::load(input)?)),
        ["replace", input, find, new, out] => {
            let mut doc = Document::load(input)?;
            println!("{} changed", docsy::extra::replace_all(&mut doc, find, new)?);
            doc.save(out)?;
        }
        ["images", input, folder] => println!("{}", docsy::convert::extract_images(&Document::load(input)?, folder.as_ref())?),
        ["move", input, from, to, out] => {
            let mut doc = Document::load(input)?;
            docsy::pages::reorder(&mut doc, from.parse()?, to.parse()?)?;
            doc.save(out)?;
        }
        ["fields", input] => {
            for (name, value) in docsy::tools::text_fields(&Document::load(input)?) {
                println!("{name}\t{value}");
            }
        }
        ["annotations", input, page] => println!("{}", docsy::tools::annotations(&Document::load(input)?, page.parse()?).join("\n")),
        ["blank", input, page, out] => {
            let mut doc = Document::load(input)?;
            docsy::extra::blank_after(&mut doc, page.parse()?)?;
            doc.save(out)?;
        }
        [action @ ("highlight" | "redact"), input, page, l, t, r, b, out] => {
            let mut doc = Document::load(input)?;
            let (from, to) = ((l.parse()?, t.parse()?), (r.parse()?, b.parse()?));
            if action == "redact" {
                docsy::markup::redact(&mut doc, page.parse()?, from, to)?;
            } else {
                docsy::markup::mark(&mut doc, page.parse()?, docsy::markup::Tool::Highlight, &[from, to])?;
            }
            doc.save(out)?;
        }
        ["delete-note", input, page, index, out] => {
            let mut doc = Document::load(input)?;
            docsy::tools::delete_annotation(&mut doc, page.parse()?, index.parse()?)?;
            doc.save(out)?;
        }
        ["version"] => println!("{}", env!("CARGO_PKG_VERSION")),
        ["sign", input, cert, out] => {
            let password = std::env::var("DOCSY_CERT_PASSWORD").unwrap_or_default();
            std::fs::write(out, docsy::sign::sign(&Document::load(input)?, &std::fs::read(cert)?, &password)?)?;
        }
        ["mcp"] => docsy::mcp::serve()?,
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
