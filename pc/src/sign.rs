//! Certificate (PKCS#12) signatures: a detached PKCS#7 signature over the whole file.
use lopdf::{dictionary, Document, Object, StringFormat};
use openssl::{pkcs12::Pkcs12, pkcs7::{Pkcs7, Pkcs7Flags}, stack::Stack};

type Res<T> = Result<T, Box<dyn std::error::Error>>;
const ROOM: usize = 16384;
const BIG: i64 = 9_999_999_999;

fn find(data: &[u8], from: usize, what: &[u8]) -> Res<usize> {
    data[from..].windows(what.len()).position(|w| w == what).map(|p| p + from).ok_or_else(|| "cannot place the signature".into())
}

/// The signed file. Any later change makes the signature invalid.
pub fn sign(doc: &Document, certificate: &[u8], password: &str) -> Res<Vec<u8>> {
    let identity = Pkcs12::from_der(certificate)?.parse2(password).map_err(|_| "wrong certificate password or file")?;
    let (Some(key), Some(cert)) = (identity.pkey, identity.cert) else { return Err("the file holds no key and certificate".into()) };
    let mut doc = doc.clone();
    let page = *doc.get_pages().get(&1).ok_or("no pages")?;
    let signature = doc.add_object(dictionary! { "Type" => "Sig", "Filter" => "Adobe.PPKLite", "SubFilter" => "adbe.pkcs7.detached",
        "ByteRange" => vec![0.into(), BIG.into(), BIG.into(), BIG.into()],
        "Contents" => Object::String(vec![0; ROOM], StringFormat::Hexadecimal) });
    let name = format!("DocsySignature{}", signature.0);
    let field = doc.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => "Sig",
        "T" => Object::string_literal(name), "V" => signature, "P" => page, "F" => 132,
        "Rect" => vec![0.into(), 0.into(), 0.into(), 0.into()] });
    let list = |doc: &Document, value: Option<&Object>| -> Vec<Object> {
        value.and_then(|o| doc.dereference(o).ok()).and_then(|x| x.1.as_array().ok().cloned()).unwrap_or_default()
    };
    let mut annots = list(&doc, doc.get_dictionary(page)?.get(b"Annots").ok());
    annots.push(field.into());
    doc.get_object_mut(page)?.as_dict_mut()?.set("Annots", annots);
    let mut form = doc.catalog()?.get(b"AcroForm").ok().and_then(|o| doc.dereference(o).ok())
        .and_then(|x| x.1.as_dict().ok().cloned()).unwrap_or_default();
    let mut fields = list(&doc, form.get(b"Fields").ok());
    fields.push(field.into());
    form.set("Fields", fields);
    form.set("SigFlags", 3);
    doc.catalog_mut()?.set("AcroForm", form);

    let mut data = Vec::new();
    doc.save_to(&mut data)?;
    // The signature covers everything except its own hex string.
    let mut hole = vec![b'<'];
    hole.resize(1 + ROOM * 2, b'0');
    hole.push(b'>');
    let start = find(&data, 0, &hole)?;
    let end = start + hole.len();
    let open = find(&data, find(&data, 0, b"/ByteRange")?, b"[")?;
    let close = find(&data, open, b"]")?;
    let range = format!("0 {start} {end} {}", data.len() - end);
    let width = close - open - 1;
    if range.len() > width {
        return Err("file too large to sign".into());
    }
    data[open + 1..close].copy_from_slice(format!("{range:width$}").as_bytes());
    let mut signed = data[..start].to_vec();
    signed.extend_from_slice(&data[end..]);
    let mut chain = Stack::new()?;
    for extra in identity.ca.into_iter().flatten() {
        chain.push(extra)?;
    }
    let der = Pkcs7::sign(&cert, &key, &chain, &signed, Pkcs7Flags::DETACHED | Pkcs7Flags::BINARY)?.to_der()?;
    if der.len() > ROOM {
        return Err("certificate chain is too large".into());
    }
    let hex: String = der.iter().map(|b| format!("{b:02X}")).collect();
    data[start + 1..start + 1 + hex.len()].copy_from_slice(hex.as_bytes());
    Ok(data)
}
