//! Exact Word layout: Microsoft Word itself if installed, otherwise LibreOffice.
use std::{path::{Path, PathBuf}, process::Command};

fn quiet(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console window
    command
}

/// Let Word export the file. Paths go through variables, so a file name is never run as script.
fn with_word(source: &Path, target: &Path) -> bool {
    const SCRIPT: &str = "$ErrorActionPreference='Stop'; $w=New-Object -ComObject Word.Application; try { \
        $w.DisplayAlerts=0; $w.AutomationSecurity=3; $d=$w.Documents.Open($env:DOCSY_IN,$false,$true,$false); \
        $d.ExportAsFixedFormat($env:DOCSY_OUT,17); $d.Close(0) } finally { if ($w.Documents.Count -eq 0) { $w.Quit() } }";
    cfg!(windows)
        && quiet("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
            .env("DOCSY_IN", source)
            .env("DOCSY_OUT", target)
            .status()
            .is_ok_and(|s| s.success())
        && target.exists()
}

fn libreoffice() -> PathBuf {
    [r"C:\Program Files\LibreOffice\program\soffice.exe", r"C:\Program Files (x86)\LibreOffice\program\soffice.exe"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
        .unwrap_or_else(|| "soffice".into())
}

/// Convert to a temporary PDF and return its path.
pub fn to_pdf(source: &Path) -> Result<PathBuf, String> {
    const MISSING: &str = "Install Microsoft Word or LibreOffice for the exact Word layout.";
    let out = std::env::temp_dir().join(format!("docsy-office-{}", std::process::id()));
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let source = std::path::absolute(source).map_err(|e| e.to_string())?;
    let target = out.join(source.file_stem().ok_or("bad file name")?).with_extension("pdf");
    // Never show the result of an earlier conversion.
    let _ = std::fs::remove_file(&target);
    if with_word(&source, &target) {
        return Ok(target);
    }
    let profile = crate::pages::file_url(&std::env::temp_dir().join("docsy-office-profile"));
    let status = quiet(libreoffice())
        .arg(format!("-env:UserInstallation={profile}"))
        .args(["--headless", "--convert-to", "pdf", "--outdir"])
        .arg(&out)
        .arg(&source)
        .status()
        .map_err(|_| MISSING)?;
    if status.success() && target.exists() {
        Ok(target)
    } else {
        Err("The file could not be converted".into())
    }
}
