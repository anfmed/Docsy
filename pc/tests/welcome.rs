use docsy::{about::Panels, brand};

#[test]
fn welcome_shows_once_and_support_is_on_screen() {
    std::env::set_var("DOCSY_HOME", std::env::temp_dir().join(format!("docsy-welcome-{}", std::process::id())));
    let run = |panels: &mut Panels| {
        let ctx = egui::Context::default();
        docsy::theme(&ctx);
        let out = ctx.run(Default::default(), |ctx| {
            egui::TopBottomPanel::top("t").show(ctx, |ui| panels.support(ui));
            panels.show(ctx);
        });
        format!("{:?}", out.shapes)
    };
    let mut first = Panels::default();
    assert!(run(&mut first).contains("Support"));
    assert!(first.welcome_open());
    brand::set_welcomed();
    let mut second = Panels::default();
    run(&mut second);
    assert!(!second.welcome_open());
    second.show_about();
    // A window takes a frame to size itself, so both frames share one context.
    let ctx = egui::Context::default();
        docsy::theme(&ctx);
    let mut about = String::new();
    for _ in 0..3 {
        about = format!("{:?}", ctx.run(Default::default(), |ctx| second.show(ctx)).shapes);
    }
    for text in ["Aethryon Labs", "Md. Shakil Hossain", "Get In Touch", env!("CARGO_PKG_VERSION")] {
        assert!(about.contains(text), "{text}");
    }
}
