# Docsy progress (read this first when continuing)
Done: viewer, separate editor, rotate/delete/undo, merge, extract page, watermark, CLI (merge, split, watermark, text), dark theme, manual CI.

Also done: page search, Markdown/DOCX text export, sticky notes, text form fill (CLI), MCP (text, search, export, watermark).

Also done: CI stale-file fix, PC encrypt and password open (viewer, editor, CLI).
Also done: shaped Bangla/bold DOCX view (cosmic-text), Android lock and merge (not compiled yet).
Still open: Bangla editing, Android parity (watermark, markup, text edit), DOCX tables/images/editing, image replace/move, OCR, icons.
Also done: viewer thumbnails, DOCX headings/italic/underline/bullets view, form fill panel, Ctrl+S, Ctrl+Z.
Also done: edit existing text (simple fonts, ASCII), delete images.
Also done: highlight, freehand draw/signature, redaction (page rasterised), tool sidebar.
Still open: encrypt, Type0/non-English text edit, image replace/move, DOCX tables/images/real bold and editing, Bengali font and text shaping, OCR, icons, Android parity.

Old list:
2. Highlight, drawing, signature; form fill in the editor UI
3. Encrypt, redaction (must remove content, not cover it)
4. Existing text and image edit
5. DOCX formatted view and editing
6. OCR
7. MCP server
8. UI polish (icons, sidebar, thumbnails), Android parity

Mandatory in every build: Welcome, About, Support button, AUS links, Feedback, Aethryon Labs branding.
Done: DOCX tables and pictures, PDF image move/resize/replace, Android watermark (not compiled), icons.
Also done: page move/blank/number, find and replace, added Bangla text on PDF, OCR via installed Tesseract, DOCX run-level text editing.
Next: editing existing Bangla PDF text, Android highlight/signature/text edit, tests for welcome/cache.

Batch done: Android markup screen (not compiled), PC erase and rewrite, DOCX add/delete/bold/italic, Windows Open with, welcome/cache tests.
Next: Android OCR and existing text edit, DOCX font/size/alignment, searchable OCR PDF, installer, UI redesign.
Batch done: DOCX font/size/alignment, searchable OCR PDF, Windows installer (CI, untested), UI polish, Android erase and rewrite.
Next: Android OCR, DOCX colour/underline/lists, OCR in background, image to PDF, PDF to image.
Batch done: DOCX colour/underline/typed bullet, pictures<->PDF, background OCR, title, smaller copy, recent files, viewer search.
Next: Android OCR, DOCX save over tables/images insert, highlight search hits, annotations list, keyboard zoom, UI redesign.
Batch done: approximate search highlight, zoom shortcuts and fit width, annotation list/delete, picture extraction, light/dark window.
Next: exact highlight positions, text selection/copy, print, page drag reorder, split by range, Android OCR.
Batch done: page range save/delete/rotate, drag reorder, print through browser, page text copy, Android tall page fit.
Next: exact glyph positions (on-page selection and highlight), thumbnails in editor, UI redesign, Android OCR, installer check.
Batch done: on-page text selection/copy and exact search highlight from renderer glyphs, editor page thumbnails.
Next: real glyph widths, UI redesign, Android OCR, editing existing Bangla text, installer check.
Batch done: PC edit a text line (any script, optional true removal), Android OCR (not compiled).
Open: UI redesign, build check of Android and installer.
Batch done: Android DOCX styles/header/footer/numbering/text box/page width, Android DOCX text edit and page thumbnails (not compiled), PC exact Word and .doc via LibreOffice.
Next: built-in PC fallback styles, Android .doc, sidebar icons, background conversion.
Batch done: Android per-page header/footer, anchored text boxes, live page previews, .doc text (not compiled); PC background conversion, fallback styles, sidebar icons.
Requirement: DOCX must look as made in Word. PC uses Word, then LibreOffice, then a simple view. Android uses docx-preview (assets/word). Old .doc dropped by the owner.
Batch done: Android device documents (PDF/Word/Text) and Docsy folders, edit icon in the title bar (not compiled); PC starts maximized.
Library now uses folders picked by the user (no storage permission, Play Store friendly).
Batch done: Android home sections and grid, DOCX editor crash fix; PC built-in DOCX window (docsy-word, system WebView, no Office), centred pages, smaller restore size.
Batch done: DOCX bold/italic/underline and new paragraph (PC and Android), Android locked PDF, search, copy, move/extract/redact, more CLI/MCP commands.
Batch done: DOCX table/picture insert, Play release setup (API 36, release.yml, PRIVACY.md), more CLI/MCP, editor status bar, size/RAM measured.
Batch done: size build profile, PDF editing with the original font, dialog/sidebar polish, more CLI/MCP, store listing, welcome test.
Batch done: viewer slimmed, redraw fallback for Bangla runs, CLI/MCP reach reference counts, About test, store graphics, 16 KB check.
Batch done: certificate signature (editor, CLI), editor tool grid, Bangla label fix.
Requirement: low RAM and fast. docsy is now the CPU-drawn lite viewer; the egui viewer is docsy-full (More).
All egui windows now draw on the CPU (src/host.rs); eframe and the separate lite viewer are gone.
One docsy executable (viewer, --edit, --word); no built-in fonts on Windows; size profile; LZMA installer.
- Android: smaller Support button, swipeable recents, Recent page with list/grid, one device tile, folders accept device files and folders. PC: maximize on open, leaner Word window.
