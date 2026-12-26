use super::*;

/// Embedded font files from assets/fonts so they are always available.
pub(super) const BUNDLED_FONTS: &[&[u8]] = &[
    include_bytes!("../../../../../../assets/fonts/MochiyPopOne-Regular.ttf"),
    include_bytes!("../../../../../../assets/fonts/Monoton-Regular.ttf"),
    include_bytes!("../../../../../../assets/fonts/PixelifySans[wght].ttf"),
    include_bytes!("../../../../../../assets/fonts/ReggaeOne-Regular.ttf"),
    include_bytes!("../../../../../../assets/fonts/RockSalt-Regular.ttf"),
    include_bytes!("../../../../../../assets/fonts/RuslanDisplay-Regular.ttf"),
    include_bytes!("../../../../../../assets/fonts/SedgwickAveDisplay-Regular.ttf"),
];

/// Loads the bundled fonts (plus any extra .ttf/.otf in the fonts folder),
/// once, and returns the new family names.
pub(super) fn load_fonts(cx: &App) -> &'static [String] {
    static FONTS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    FONTS.get_or_init(|| {
        let mut files: Vec<std::borrow::Cow<'static, [u8]>> = BUNDLED_FONTS
            .iter()
            .map(|bytes| std::borrow::Cow::Borrowed(*bytes))
            .collect();
        let beside_exe = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("fonts")));
        let dirs = beside_exe
            .into_iter()
            .chain([PathBuf::from("assets/fonts")]);
        for dir in dirs {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                let is_font = path.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("ttf") || e.eq_ignore_ascii_case("otf")
                });
                if let (true, Ok(bytes)) = (is_font, std::fs::read(&path)) {
                    files.push(std::borrow::Cow::Owned(bytes));
                }
            }
        }
        let before = cx.text_system().all_font_names();
        if let Err(e) = cx.text_system().add_fonts(files) {
            eprintln!("fonts: {e}");
        }
        let mut names = cx.text_system().all_font_names();
        names.retain(|name| !before.contains(name));
        names
    })
}
