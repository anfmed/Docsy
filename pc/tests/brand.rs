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

#[test]
fn welcome_and_cache_persist() {
    let home = std::env::temp_dir().join(format!("docsy-test-{}", std::process::id()));
    std::env::set_var("DOCSY_HOME", &home);
    assert!(docsy::brand::first_launch());
    docsy::brand::set_welcomed();
    assert!(!docsy::brand::first_launch());
    assert_eq!(docsy::brand::links(), Links::default());
    let good = r#"{"schema_version":1,"config_version":2,"links":{"get_in_touch_url":"https://a.com/","support_url":"https://a.com/s"}}"#;
    std::fs::write(home.join("links.json"), good).unwrap();
    assert_eq!(docsy::brand::links().support, "https://a.com/s");
    std::fs::write(home.join("links.json"), "broken").unwrap();
    assert_eq!(docsy::brand::links(), Links::default());
    let _ = std::fs::remove_dir_all(home);
}
