#[cfg(not(windows))] // Windows uses its own fonts.
#[test]
fn sidebar_icons_exist_in_the_font() {
    let ctx = egui::Context::default();
    let _ = ctx.run(Default::default(), |_| {});
    let font = egui::FontId::proportional(14.0);
    for icon in ["📄", "🔍", "🔁", "💾", "📝", "📋", "🔒"] {
        assert!(ctx.fonts(|f| f.has_glyphs(&font, icon)), "missing {icon}");
    }
}
