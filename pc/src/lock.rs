use lopdf::encryption::crypt_filters::{Aes128CryptFilter, CryptFilter};
use lopdf::{Document, EncryptionState, EncryptionVersion, Object, Permissions, StringFormat};
use std::{collections::BTreeMap, path::Path, sync::Arc, time::SystemTime};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Load a PDF, using the password if it has one.
pub fn load(path: &Path, password: &str) -> Res<Document> {
    let doc = if password.is_empty() { Document::load(path)? } else { Document::load_with_password(path, password)? };
    if doc.is_encrypted() {
        return Err("this PDF needs a password".into());
    }
    Ok(doc)
}

/// An AES-128 encrypted copy that needs the password to open.
pub fn lock(doc: &Document, password: &str) -> Res<Document> {
    if password.is_empty() {
        return Err("type a password first".into());
    }
    let mut out = doc.clone();
    out.prune_objects();
    out.compress();
    if out.trailer.get(b"ID").is_err() {
        let seed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH)?.as_nanos();
        let id = Object::String(seed.to_le_bytes().to_vec(), StringFormat::Hexadecimal);
        out.trailer.set("ID", vec![id.clone(), id]);
    }
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes128CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V4 {
        document: &out,
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: password,
        user_password: password,
        permissions: Permissions::all(),
    })?;
    out.encrypt(&state)?;
    Ok(out)
}
