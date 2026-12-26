use docsy::brand::{parse, safe_url, Links};

#[test]
fn only_valid_published_links_are_accepted() {
    assert!(safe_url(&Links::default().support));
    for bad in ["http://a.com", "javascript:alert(1)", "https://u@a.com", "https://localhost/", "https://127.0.0.1/"] {
        assert!(!safe_url(bad), "{bad}");
    }
    let good = r#"{"schema_version":1,"config_version":2,"links":{"get_in_touch_url":"https://a.com/","support_url":"https://a.com/s"}}"#;
    assert_eq!(parse(good).unwrap().1.support, "https://a.com/s");
    assert!(parse(&good.replace("https://a.com/s", "ftp://a.com")).is_none());
    assert!(parse("oops").is_none());
}
