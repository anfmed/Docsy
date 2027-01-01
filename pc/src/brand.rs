//! Aethryon Labs links, first-launch state and feedback. All URLs come from here.
use serde_json::{json, Value};
use std::{io::Read, path::PathBuf, time::Duration};

pub const AUS: &str = "https://aus-update-server.anfat-ahmed.workers.dev";

#[derive(Clone, Debug, PartialEq)]
pub struct Links {
    pub get_in_touch: String,
    pub support: String,
}

impl Default for Links {
    fn default() -> Self {
        Links {
            get_in_touch: "https://aethryon-labs.sh010.workers.dev/".into(),
            support: "https://aethryon-labs.sh010.workers.dev/support/".into(),
        }
    }
}

/// HTTPS only, no credentials, public host name.
pub fn safe_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let name = host.split(':').next().unwrap_or("");
    !url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\')
        && !host.contains('@')
        && name.contains('.')
        && name.chars().any(|c| c.is_ascii_alphabetic())
        && !name.ends_with(".local")
        && !name.ends_with(".localhost")
}

/// A published document as (version, links), if every field is valid.
pub fn parse(body: &str) -> Option<(u64, Links)> {
    let v: Value = serde_json::from_str(body).ok().filter(|_| body.len() <= 8192)?;
    let url = |k: &str| v["links"][k].as_str().filter(|u| safe_url(u)).map(String::from);
    let version = v["config_version"].as_u64().filter(|&n| n >= 1)?;
    (v["schema_version"] == 1)
        .then_some(())
        .and_then(|_| Some((version, Links { get_in_touch: url("get_in_touch_url")?, support: url("support_url")? })))
}

fn dir() -> PathBuf {
    if let Some(home) = std::env::var_os("DOCSY_HOME") {
        return home.into();
    }
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("docsy")
}

fn save(name: &str, data: &str) {
    let _ = std::fs::create_dir_all(dir()).and_then(|_| std::fs::write(dir().join(name), data));
}

fn cached() -> Option<(u64, Links)> {
    parse(&std::fs::read_to_string(dir().join("links.json")).ok()?)
}

/// Latest valid cached links, else the defaults.
pub fn links() -> Links {
    cached().map(|c| c.1).unwrap_or_default()
}

pub fn first_launch() -> bool {
    !dir().join("welcomed").exists()
}

pub fn set_welcomed() {
    save("welcomed", "1");
}

fn agent() -> ureq::Agent {
    let builder = ureq::AgentBuilder::new().timeout(Duration::from_secs(10));
    #[cfg(windows)]
    let builder = match native_tls::TlsConnector::new() {
        Ok(tls) => builder.tls_connector(std::sync::Arc::new(tls)),
        Err(_) => builder,
    };
    builder.build()
}

/// Background refresh, at most every 6 hours.
pub fn refresh() {
    std::thread::spawn(|| {
        let fresh = std::fs::metadata(dir().join("checked"))
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(6 * 3600)));
        if fresh {
            return;
        }
        let mut request = agent().get(&format!("{AUS}/v1/links"));
        let etag = std::fs::read_to_string(dir().join("etag")).ok().filter(|_| cached().is_some());
        if let Some(etag) = &etag {
            request = request.set("If-None-Match", etag);
        }
        let Ok(response) = request.call() else { return };
        save("checked", "");
        if response.status() != 200 {
            return;
        }
        let etag = response.header("ETag").map(String::from);
        let mut body = String::new();
        if response.into_reader().take(8193).read_to_string(&mut body).is_err() {
            return;
        }
        if parse(&body).is_some_and(|new| cached().is_none_or(|old| new.0 >= old.0)) {
            save("links.json", &body);
            save("etag", &etag.unwrap_or_default());
        }
    });
}

pub fn send_feedback(message: &str, category: &str, contact: &str) -> Result<(), String> {
    if !(3..=2000).contains(&message.chars().count()) {
        return Err("Write 3 to 2000 characters".into());
    }
    let mut body = json!({"source": "app.docsy", "message": message, "category": category,
        "appVersion": env!("CARGO_PKG_VERSION"), "platform": std::env::consts::OS, "website": ""});
    if !contact.is_empty() {
        body["contact"] = contact.into();
    }
    match agent().post(&format!("{AUS}/v1/feedback")).set("Content-Type", "application/json").send_string(&body.to_string()) {
        Ok(r) if r.status() == 202 => Ok(()),
        Err(ureq::Error::Status(429, _)) => Err("Too many messages. Wait a minute".into()),
        _ => Err("Could not send. Try again".into()),
    }
}

/// Windows: list Docsy under "Open with" for PDF and DOCX (current user only).
pub fn register_file_types() -> std::io::Result<()> {
    // Files open in the lightweight viewer, even when registered from the full one.
    let exe = std::env::current_exe()?.with_file_name(format!("docsy{}", std::env::consts::EXE_SUFFIX));
    let command = format!("\"{}\" \"%1\"", exe.display());
    let reg = |args: &[&str]| -> std::io::Result<()> {
        let ok = std::process::Command::new("reg").arg("add").args(args).arg("/f").status()?.success();
        ok.then_some(()).ok_or_else(|| std::io::Error::other("registry update failed"))
    };
    for ext in ["pdf", "docx"] {
        let class = format!("HKCU\\Software\\Classes\\Docsy.{ext}");
        reg(&[&format!("{class}\\shell\\open\\command"), "/ve", "/d", &command])?;
        reg(&[&format!("HKCU\\Software\\Classes\\.{ext}\\OpenWithProgids"), "/v", &format!("Docsy.{ext}")])?;
    }
    Ok(())
}

/// Recently opened files, newest first. Missing files are left out.
pub fn recent() -> Vec<PathBuf> {
    let list = std::fs::read_to_string(dir().join("recent")).unwrap_or_default();
    list.lines().map(PathBuf::from).filter(|p| p.exists()).collect()
}

pub fn remember(path: &std::path::Path) {
    let mut list = recent();
    list.retain(|p| p != path);
    list.insert(0, path.into());
    list.truncate(8);
    let text: Vec<String> = list.iter().map(|p| p.display().to_string()).collect();
    save("recent", &text.join("\n"));
}
