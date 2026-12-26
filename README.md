# PataBahar
Lightweight offline PDF/DOCX viewer with a separate PDF editor.
- `pc/`: pure Rust (egui + hayro + lopdf). `patabahar` views, `patabahar-edit` edits.
- `android/`: Kotlin. The editor runs in its own process.

Push to GitHub; Actions builds both and uploads the binaries as artifacts.
