use serde::{Deserialize, Serialize};
use std::{fs, io, path::{Path, PathBuf}};

pub const DEFAULT_FONT_SIZE: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeadingStyle {
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    #[serde(default)]
    pub caps: bool,
    pub before: f32,
    pub after: f32,
}

pub fn default_headings() -> [HeadingStyle; 3] {
    [(28.0, false, true), (18.0, true, true), (16.0, false, false)].map(|(size, underline, caps)| HeadingStyle {
        size, bold: true, italic: false, underline, caps, before: 0.0, after: 0.0,
    })
}

pub fn clean_headings(headings: &mut [HeadingStyle; 3]) {
    for (heading, default) in headings.iter_mut().zip(default_headings()) {
        heading.size = if heading.size.is_finite() { heading.size.clamp(9.0, 96.0) } else { default.size };
        heading.before = if heading.before.is_finite() { heading.before.clamp(0.0, 100.0) } else { 0.0 };
        heading.after = if heading.after.is_finite() { heading.after.clamp(0.0, 100.0) } else { 0.0 };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DocumentLayout {
    pub width: f32,
    pub fill: bool,
    pub centered: bool,
    pub horizontal: f32,
    pub vertical: f32,
    pub line_spacing: f32,
    #[serde(rename = "paragraph_spacing")]
    pub paragraph: f32,
    pub bottom_space: f32,
    pub scroll_speed: f32,
}

impl Default for DocumentLayout {
    fn default() -> Self {
        Self { width: 800.0, fill: false, centered: true, horizontal: 48.0, vertical: 32.0,
            line_spacing: 1.0, paragraph: 0.0, bottom_space: 0.0, scroll_speed: 1.0 }
    }
}

impl DocumentLayout {
    pub fn clean(mut self) -> Self {
        self.width = self.width.clamp(240.0, 2400.0);
        self.horizontal = self.horizontal.clamp(0.0, 240.0);
        self.vertical = self.vertical.clamp(0.0, 240.0);
        self.line_spacing = self.line_spacing.clamp(1.0, 3.0);
        self.paragraph = self.paragraph.clamp(0.0, 100.0);
        self.bottom_space = if self.bottom_space.is_finite() { self.bottom_space.clamp(0.0, 2400.0) } else { 0.0 };
        self.scroll_speed = if self.scroll_speed.is_finite() { self.scroll_speed.clamp(0.25, 4.0) } else { 1.0 };
        self
    }

    pub fn bounds(self, available: f32) -> (f32, f32, f32) {
        let width = if self.fill { available } else { available.min(self.width) };
        let offset = if self.centered { (available - width) * 0.5 } else { 0.0 };
        let padding = self.horizontal.min(((width - 72.0) * 0.5).max(0.0));
        (offset, width, padding)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub family: String,
    pub size: Option<f32>,
    pub hide_tools: bool,
    pub hide_scrollbar: bool,
    pub hide_structure: bool,
    pub native_decoration: bool,
    pub layout: DocumentLayout,
    pub headings: [HeadingStyle; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Self { family: String::new(), size: None, hide_tools: false, hide_scrollbar: false, hide_structure: false,
            native_decoration: true, layout: DocumentLayout::default(),
            headings: default_headings() }
    }
}

pub fn read_settings(root: &Path) -> Settings {
    if let Some(settings) = read::<Settings>(&root.join("editor-preferences.json")) {
        return settings;
    }
    // Older builds stored the chosen generic category and size on separate lines.
    let legacy = fs::read_to_string(root.join("editor-preferences")).unwrap_or_default();
    let mut values = legacy.lines();
    let family = match values.next() {
        Some("1") => "Georgia",
        Some("2") => "Consolas",
        _ => "",
    }.into();
    Settings { family, size: values.next().and_then(|v| v.parse().ok()),
        hide_tools: values.next() == Some("hidden"), ..Default::default() }
}

pub fn save_settings(root: &Path, settings: &Settings) -> io::Result<()> {
    write(&root.join("editor-preferences.json"), settings)
}

pub fn recent(root: &Path) -> Vec<PathBuf> {
    read(&root.join("recent.json")).unwrap_or_default()
}

pub enum RecentChange<'a> { Remember(&'a Path), Remove(&'a Path), Clear }

pub fn change_recent(root: &Path, change: RecentChange<'_>) -> io::Result<()> {
    fs::create_dir_all(root)?;
    let lock = fs::OpenOptions::new().create(true).truncate(false).read(true).write(true)
        .open(root.join("recent.lock"))?;
    lock.lock()?;
    let mut history = recent(root);
    match change {
        RecentChange::Remember(path) => {
            let path = fs::canonicalize(path).map(|p| simplify_windows_path(p)).unwrap_or_else(|_| path.to_owned());
            history.retain(|entry| !same_path(entry, &path));
            history.insert(0, path);
            history.truncate(10);
        }
        RecentChange::Remove(path) => history.retain(|entry| !same_path(entry, path)),
        RecentChange::Clear => history.clear(),
    }
    write(&root.join("recent.json"), &history)
}

fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) { a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase() } else { a == b }
}

fn simplify_windows_path(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    if let Some(text) = path.to_str() {
        if let Some(unc) = text.strip_prefix(r"\\?\UNC\") { return PathBuf::from(format!(r"\\{unc}")); }
        if let Some(drive) = text.strip_prefix(r"\\?\").filter(|p| p.as_bytes().get(1) == Some(&b':')) {
            return drive.into();
        }
    }
    path
}

pub(crate) fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

pub(crate) fn write(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
    let contents = serde_json::to_vec(value)?;
    fs::write(&tmp, contents)?;
    let result = fs::rename(&tmp, path);
    if result.is_err() { let _ = fs::remove_file(tmp); }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_recent_history_survive_reload() {
        let root = std::env::temp_dir().join(format!("lilypad-settings-test-{}", std::process::id()));
        let mut settings = Settings { family: "Golos Text".into(), size: Some(19.0), hide_tools: true,
            layout: DocumentLayout { centered: false, paragraph: 25.0, ..Default::default() }, ..Default::default() };
        settings.headings[1].caps = true;
        settings.native_decoration = false;
        save_settings(&root, &settings).unwrap();
        let reloaded = read_settings(&root);
        assert_eq!(reloaded.family, settings.family);
        assert_eq!(reloaded.size, settings.size);
        assert_eq!(reloaded.layout, settings.layout);
        assert_eq!(reloaded.headings, settings.headings);
        assert!(!reloaded.native_decoration);
        let mut legacy = serde_json::to_value(&settings).unwrap();
        legacy.as_object_mut().unwrap().remove("native_decoration");
        for heading in legacy["headings"].as_array_mut().unwrap() {
            heading.as_object_mut().unwrap().remove("caps");
        }
        let legacy: Settings = serde_json::from_value(legacy).unwrap();
        assert!(legacy.native_decoration);
        assert!(!legacy.headings.iter().any(|heading| heading.caps));
        for number in 0..11 {
            change_recent(&root, RecentChange::Remember(&root.join(format!("{number}.md")))).unwrap();
        }
        let promoted = root.join("3.md");
        change_recent(&root, RecentChange::Remember(&promoted)).unwrap();
        let reloaded = recent(&root);
        assert_eq!(reloaded.len(), 10);
        assert_eq!(reloaded.first(), Some(&promoted));
        assert_eq!(reloaded.iter().filter(|entry| **entry == promoted).count(), 1);
        change_recent(&root, RecentChange::Remove(&promoted)).unwrap();
        assert_eq!(recent(&root).len(), 9);
        change_recent(&root, RecentChange::Clear).unwrap();
        assert!(recent(&root).is_empty());
        fs::remove_dir_all(&root).unwrap();
    }
}
