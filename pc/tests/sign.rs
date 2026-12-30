use std::process::Command;

#[test]
fn signed_file_verifies() {
    let dir = std::env::temp_dir().join(format!("docsy-sign-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let openssl = |args: &str| Command::new("openssl").args(args.split(' ')).current_dir(&dir).output();
    // Skipped where the openssl tool is not installed.
    let made = openssl("req -x509 -newkey rsa:2048 -nodes -keyout k.pem -out c.pem -days 2 -subj /CN=DocsyTest");
    if !made.is_ok_and(|o| o.status.success()) {
        return;
    }
    assert!(openssl("pkcs12 -export -inkey k.pem -in c.pem -out id.p12 -passout pass:pw").unwrap().status.success());
    let cert = std::fs::read(dir.join("id.p12")).unwrap();
    let doc = docsy::convert::images_to_pdf(&["assets/logo.png".into()]).unwrap();
    assert!(docsy::sign::sign(&doc, &cert, "wrong").is_err());
    let signed = docsy::sign::sign(&doc, &cert, "pw").unwrap();
    std::fs::write(dir.join("signed.pdf"), &signed).unwrap();
    assert_eq!(docsy::open_pdf(signed, "").unwrap().pages().len(), 1);
    if let Ok(check) = Command::new("pdfsig").arg(dir.join("signed.pdf")).output() {
        let text = String::from_utf8_lossy(&check.stdout);
        println!("{text}");
        assert!(text.contains("Signature is Valid"), "{text}");
    }
}
