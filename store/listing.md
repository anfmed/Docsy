# Play Store listing draft
Title (30 max): Docsy: PDF & DOCX Editor
Short description (80 max): View and edit PDF and Word files on your phone. No account, no ads.

Full description:
Docsy opens PDF and DOCX files quickly and keeps them on your device.
- Read PDF files, search them and copy page text
- Highlight, sign, write, redact, rotate, delete and extract pages
- Open locked PDFs and add a password or watermark
- View Word files and edit their text, add paragraphs, tables and pictures
- Recognise Bangla and English text in scanned pages
- Keep documents organised in your own folders

Category: Productivity. Privacy policy: public link to PRIVACY.md.
Ready: icon-512.png, feature-1024x500.png. Still needed: at least 2 phone screenshots, content rating, data safety form
(feedback message and optional contact are sent only when the user presses Send).

## Upload key (run once, keep the file safe)
keytool -genkeypair -v -keystore upload.jks -alias upload -keyalg RSA -keysize 2048 -validity 10000
base64 -w0 upload.jks   # put the output in the KEYSTORE_BASE64 secret
