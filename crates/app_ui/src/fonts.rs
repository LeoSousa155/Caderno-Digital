use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemFontEntry {
    pub display_name: String,
    pub path: PathBuf,
}

/// Descobre fontes TrueType populares instaladas no Windows (`C:\Windows\Fonts`).
pub fn discover_system_fonts() -> Vec<SystemFontEntry> {
    let candidates = [
        ("Segoe UI", "segoeui.ttf"),
        ("Arial", "arial.ttf"),
        ("Georgia", "georgia.ttf"),
        ("Calibri", "calibri.ttf"),
        ("Cambria", "cambria.ttc"),
        ("Consolas", "consola.ttf"),
        ("Times New Roman", "times.ttf"),
        ("Verdana", "verdana.ttf"),
        ("Trebuchet MS", "trebuc.ttf"),
        ("Comic Sans MS", "comic.ttf"),
    ];

    let fonts_dir = PathBuf::from(r"C:\Windows\Fonts");
    let mut found = Vec::new();
    for (name, file) in candidates {
        let path = fonts_dir.join(file);
        if path.exists() {
            found.push(SystemFontEntry {
                display_name: name.to_string(),
                path,
            });
        }
    }
    found
}

/// Registra as fontes do sistema encontradas no contexto do `egui`.
pub fn register_system_fonts(ctx: &egui::Context) -> Vec<String> {
    let entries = discover_system_fonts();
    let mut defs = egui::FontDefinitions::default();
    let mut names = vec!["Padrão (Proporcional)".to_string()];

    let mut loaded_map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for entry in entries {
        if let Ok(bytes) = std::fs::read(&entry.path) {
            loaded_map.insert(entry.display_name.clone(), bytes);
        }
    }

    for (name, bytes) in loaded_map {
        defs.font_data.insert(
            name.clone(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        defs.families
            .insert(egui::FontFamily::Name(Arc::from(name.as_str())), vec![name.clone()]);
        names.push(name);
    }

    ctx.set_fonts(defs);
    names
}

pub fn font_id_for(family: Option<&str>, size: f32) -> egui::FontId {
    match family {
        Some(name) if name != "Padrão (Proporcional)" => {
            egui::FontId::new(size, egui::FontFamily::Name(Arc::from(name)))
        }
        _ => egui::FontId::proportional(size),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_id_for_defaults_to_proportional_when_none() {
        let id = font_id_for(None, 16.0);
        assert_eq!(id.family, egui::FontFamily::Proportional);
        assert_eq!(id.size, 16.0);
    }

    #[test]
    fn font_id_for_uses_named_family_when_provided() {
        let id = font_id_for(Some("Georgia"), 18.0);
        assert_eq!(id.family, egui::FontFamily::Name(Arc::from("Georgia")));
        assert_eq!(id.size, 18.0);
    }
}
