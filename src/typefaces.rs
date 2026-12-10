use eframe::egui::FontData;

pub struct TypefaceCatalog {
    database: fontdb::Database,
    pub names: Vec<String>,
}

impl TypefaceCatalog {
    pub fn load() -> Self {
        let mut database = fontdb::Database::new();
        database.load_system_fonts();
        let mut names: Vec<_> = database.faces().filter_map(|face| face.families.first())
            .map(|(name, _)| name.clone()).collect();
        names.sort_by_cached_key(|name| name.to_lowercase());
        names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        Self { database, names }
    }

    pub fn default_family(&self) -> String {
        let preferred = if cfg!(windows) { "Segoe UI" }
            else if cfg!(target_os = "macos") { "Arial" } else { "DejaVu Sans" };
        if self.names.iter().any(|name| name == preferred) {
            preferred.to_owned()
        } else {
            self.names.first().cloned().unwrap_or_default()
        }
    }

    pub fn face(&self, family: &str, bold: bool, italic: bool) -> Option<FontData> {
        let style = if italic { fontdb::Style::Italic } else { fontdb::Style::Normal };
        let weight = if bold { fontdb::Weight::BOLD } else { fontdb::Weight::NORMAL };
        let id = self.database.query(&fontdb::Query {
            families: &[fontdb::Family::Name(family)], weight, style, ..Default::default()
        })?;
        if italic && self.database.face(id)?.style == fontdb::Style::Normal {
            return None;
        }
        self.database.with_face_data(id, |bytes, index| {
            let mut font = FontData::from_owned(bytes.to_vec());
            font.index = index;
            font
        })
    }
}
