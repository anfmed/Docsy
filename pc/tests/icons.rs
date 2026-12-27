#[test]
fn sidebar_icons_exist_in_the_font() {
    let ctx = eframe::egui::Context::default();
    let _ = ctx.run(Default::default(), |_| {});
    let font = eframe::egui::FontId::proportional(14.0);
    for icon in ["📄", "🔍", "🔁", "💾", "📝", "📋", "🔒"] {
        assert!(ctx.fonts(|f| f.has_glyphs(&font, icon)), "missing {icon}");
    }
}
