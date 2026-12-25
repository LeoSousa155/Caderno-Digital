use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::codec::{NOTEBOOK_FILE_EXTENSION, decode_notebook, encode_notebook};
use crate::notebook::{Notebook, NotebookId};

fn default_autosave_enabled() -> bool {
    true
}

/// Idioma suportado pela interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    Pt,
    En,
    Es,
}

/// Tema visual da estante de cadernos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ShelfTheme {
    #[default]
    ClassicWood,
    DarkWalnut,
    LightOak,
    Slate,
}

/// Tema de cores do papel e da área de escrita (independente do tema da janela do sistema).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PaperTheme {
    #[default]
    ClassicPaper,
    WarmSepia,
    DarkSlate,
    Midnight,
    Forest,
}

impl PaperTheme {
    pub fn is_dark(self) -> bool {
        matches!(
            self,
            PaperTheme::DarkSlate | PaperTheme::Midnight | PaperTheme::Forest
        )
    }
}

/// Configuração persistente da aplicação (pasta dos cadernos, versão, aparência e idioma).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub notebooks_dir: Option<PathBuf>,
    #[serde(default)]
    pub installed_version: Option<String>,
    #[serde(default = "default_autosave_enabled")]
    pub autosave_enabled: bool,
    #[serde(default)]
    pub dark_mode: bool,
    #[serde(default)]
    pub paper_theme: PaperTheme,
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub shelf_theme: ShelfTheme,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            notebooks_dir: None,
            installed_version: None,
            autosave_enabled: true,
            dark_mode: false,
            paper_theme: PaperTheme::ClassicPaper,
            language: Language::Pt,
            shelf_theme: ShelfTheme::ClassicWood,
        }
    }
}

impl AppConfig {
    pub fn config_file_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            PathBuf::from(appdata)
                .join("CadernoDigital")
                .join("config.json")
        } else if let Ok(home) = std::env::var("HOME") {
            PathBuf::from(home)
                .join(".config")
                .join("CadernoDigital")
                .join("config.json")
        } else {
            PathBuf::from(".caderno_digital_config.json")
        }
    }

    pub fn load() -> Self {
        let path = Self::config_file_path();
        if let Ok(data) = fs::read_to_string(path) {
            if let Ok(cfg) = serde_json::from_str::<Self>(&data) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), ModelError> {
        let path = Self::config_file_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| ModelError::StorageFailure(e.to_string()))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| ModelError::StorageFailure(e.to_string()))?;
        fs::write(path, json).map_err(|e| ModelError::StorageFailure(e.to_string()))?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    NotFound(NotebookId),
    StorageFailure(String),
}

/// Abstração de persistência para guardar e carregar cadernos e capas customizadas.
pub trait NotebookStore: Send + Sync {
    fn load_all(&self) -> Result<Vec<Notebook>, ModelError>;
    fn save(&self, notebook: &Notebook) -> Result<(), ModelError>;
    fn delete(&self, id: &NotebookId) -> Result<(), ModelError>;
    fn save_order(&self, _ids: &[NotebookId]) -> Result<(), ModelError> {
        Ok(())
    }
}

/// Implementação em memória para testes unitários e prototipagem rápida,
/// preservando a ordem dos cadernos.
#[derive(Debug, Default)]
pub struct InMemoryNotebookStore {
    notebooks: Mutex<Vec<Notebook>>,
}

impl InMemoryNotebookStore {
    pub fn with_notebooks(initial: Vec<Notebook>) -> Self {
        Self {
            notebooks: Mutex::new(initial),
        }
    }
}

impl NotebookStore for InMemoryNotebookStore {
    fn load_all(&self) -> Result<Vec<Notebook>, ModelError> {
        let guard = self
            .notebooks
            .lock()
            .map_err(|e| ModelError::StorageFailure(e.to_string()))?;
        Ok(guard.clone())
    }

    fn save(&self, notebook: &Notebook) -> Result<(), ModelError> {
        let mut guard = self
            .notebooks
            .lock()
            .map_err(|e| ModelError::StorageFailure(e.to_string()))?;
        if let Some(existing) = guard.iter_mut().find(|n| n.id == notebook.id) {
            *existing = notebook.clone();
        } else {
            guard.push(notebook.clone());
        }
        Ok(())
    }

    fn delete(&self, id: &NotebookId) -> Result<(), ModelError> {
        let mut guard = self
            .notebooks
            .lock()
            .map_err(|e| ModelError::StorageFailure(e.to_string()))?;
        let before = guard.len();
        guard.retain(|n| &n.id != id);
        if guard.len() == before {
            Err(ModelError::NotFound(id.clone()))
        } else {
            Ok(())
        }
    }

    fn save_order(&self, ids: &[NotebookId]) -> Result<(), ModelError> {
        let mut guard = self
            .notebooks
            .lock()
            .map_err(|e| ModelError::StorageFailure(e.to_string()))?;
        let mut ordered = Vec::with_capacity(guard.len());
        for id in ids {
            if let Some(pos) = guard.iter().position(|n| &n.id == id) {
                ordered.push(guard.remove(pos));
            }
        }
        ordered.append(&mut *guard);
        *guard = ordered;
        Ok(())
    }
}

/// Persistência em disco em ficheiros JSON individuais + `order.json`.
#[derive(Debug, Clone)]
pub struct JsonFileNotebookStore {
    dir: PathBuf,
}

fn resolve_data_dir(
    config_dir: Option<PathBuf>,
    env_dir: Option<String>,
    default_dir: PathBuf,
) -> PathBuf {
    if let Some(dir) = config_dir.filter(|p| !p.as_os_str().is_empty()) {
        return dir;
    }
    if let Some(dir) = env_dir
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        return PathBuf::from(dir);
    }
    default_dir
}

impl JsonFileNotebookStore {
    pub fn new(dir: impl AsRef<Path>) -> Result<Self, ModelError> {
        let dir = dir.as_ref().to_path_buf();
        fs::create_dir_all(&dir).map_err(|e| ModelError::StorageFailure(e.to_string()))?;
        Ok(Self { dir })
    }

    /// Diretório padrão no Windows (`%APPDATA%\CadernoDigital\notebooks`).
    pub fn default_data_dir() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            PathBuf::from(appdata)
                .join("CadernoDigital")
                .join("notebooks")
        } else if let Ok(home) = std::env::var("HOME") {
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("CadernoDigital")
                .join("notebooks")
        } else {
            PathBuf::from(".caderno_digital_data")
        }
    }

    /// Variável de ambiente definida pelo instalador MSI com a pasta escolhida pelo utilizador.
    pub const NOTEBOOKS_DIR_ENV: &'static str = "CADERNO_DIGITAL_NOTEBOOKS_DIR";

    /// Diretório configurado pelo utilizador em `config.json`, pela variável de ambiente
    /// definida pelo instalador, ou o padrão da plataforma.
    pub fn configured_data_dir() -> PathBuf {
        let cfg = AppConfig::load();
        let env_dir = std::env::var(Self::NOTEBOOKS_DIR_ENV).ok();
        resolve_data_dir(cfg.notebooks_dir, env_dir, Self::default_data_dir())
    }

    fn safe_id(id: &NotebookId) -> String {
        id.0.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    }

    /// Caminho no formato binário compacto (`.cdnb`).
    fn notebook_path(&self, id: &NotebookId) -> PathBuf {
        self.dir
            .join(format!("{}.{NOTEBOOK_FILE_EXTENSION}", Self::safe_id(id)))
    }

    /// Caminho legado em JSON (`.json`), mantido apenas para leitura/migração.
    fn legacy_notebook_path(&self, id: &NotebookId) -> PathBuf {
        self.dir.join(format!("{}.json", Self::safe_id(id)))
    }

    fn order_path(&self) -> PathBuf {
        self.dir.join("order.json")
    }
}

impl NotebookStore for JsonFileNotebookStore {
    fn load_all(&self) -> Result<Vec<Notebook>, ModelError> {
        let mut loaded: Vec<Notebook> = Vec::new();
        let entries =
            fs::read_dir(&self.dir).map_err(|e| ModelError::StorageFailure(e.to_string()))?;

        for entry in entries {
            let entry = entry.map_err(|e| ModelError::StorageFailure(e.to_string()))?;
            let path = entry.path();
            let ext = path.extension().and_then(|e| e.to_str());
            let is_notebook_file = ext == Some(NOTEBOOK_FILE_EXTENSION)
                || (ext == Some("json")
                    && path.file_name().and_then(|n| n.to_str()) != Some("order.json"));
            if !is_notebook_file {
                continue;
            }
            let data = match fs::read(&path) {
                Ok(d) => d,
                Err(_) => continue,
            };
            if let Ok(nb) = decode_notebook(&data) {
                // Se existirem ambos `.cdnb` e `.json` para o mesmo caderno,
                // o binário (mais recente) ganha.
                if let Some(existing) = loaded.iter_mut().find(|n| n.id == nb.id) {
                    if ext == Some(NOTEBOOK_FILE_EXTENSION) {
                        *existing = nb;
                    }
                } else {
                    loaded.push(nb);
                }
            }
        }

        if let Ok(order_data) = fs::read_to_string(self.order_path()) {
            if let Ok(order_ids) = serde_json::from_str::<Vec<NotebookId>>(&order_data) {
                let mut ordered = Vec::with_capacity(loaded.len());
                for id in order_ids {
                    if let Some(pos) = loaded.iter().position(|n| n.id == id) {
                        ordered.push(loaded.remove(pos));
                    }
                }
                ordered.append(&mut loaded);
                return Ok(ordered);
            }
        }

        loaded.sort_by(|a, b| a.id.0.cmp(&b.id.0));
        Ok(loaded)
    }

    fn save(&self, notebook: &Notebook) -> Result<(), ModelError> {
        let bytes = encode_notebook(notebook)?;
        fs::write(self.notebook_path(&notebook.id), bytes)
            .map_err(|e| ModelError::StorageFailure(e.to_string()))?;
        // Remove o ficheiro JSON legado para não duplicar o caderno.
        let legacy = self.legacy_notebook_path(&notebook.id);
        if legacy.exists() {
            let _ = fs::remove_file(legacy);
        }
        Ok(())
    }

    fn delete(&self, id: &NotebookId) -> Result<(), ModelError> {
        let path = self.notebook_path(id);
        let legacy = self.legacy_notebook_path(id);
        let mut existed = false;
        for p in [path, legacy] {
            if p.exists() {
                fs::remove_file(p).map_err(|e| ModelError::StorageFailure(e.to_string()))?;
                existed = true;
            }
        }
        if !existed {
            return Err(ModelError::NotFound(id.clone()));
        }
        Ok(())
    }

    fn save_order(&self, ids: &[NotebookId]) -> Result<(), ModelError> {
        let json = serde_json::to_string_pretty(ids)
            .map_err(|e| ModelError::StorageFailure(e.to_string()))?;
        fs::write(self.order_path(), json)
            .map_err(|e| ModelError::StorageFailure(e.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::CoverStyle;

    #[test]
    fn in_memory_store_saves_loads_and_deletes() {
        let store = InMemoryNotebookStore::default();
        let id = NotebookId::new("nb-test");
        let nb = Notebook::new(id.clone(), "Teste", CoverStyle::default());

        store.save(&nb).unwrap();
        let all = store.load_all().unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, id);

        store.delete(&id).unwrap();
        assert!(store.load_all().unwrap().is_empty());
        assert_eq!(store.delete(&id), Err(ModelError::NotFound(id)));
    }

    #[test]
    fn configured_data_dir_prefers_config_then_env_then_default() {
        let default = PathBuf::from("C:/default");
        assert_eq!(
            resolve_data_dir(
                Some(PathBuf::from("C:/config")),
                Some("C:/env".into()),
                default.clone()
            ),
            PathBuf::from("C:/config")
        );
        assert_eq!(
            resolve_data_dir(None, Some("C:/env".into()), default.clone()),
            PathBuf::from("C:/env")
        );
        assert_eq!(
            resolve_data_dir(None, Some("   ".into()), default.clone()),
            default
        );
        assert_eq!(
            resolve_data_dir(Some(PathBuf::new()), None, default.clone()),
            default
        );
    }

    #[test]
    fn json_file_store_roundtrips_notebooks_and_order() {
        let temp_dir =
            std::env::temp_dir().join(format!("caderno_digital_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp_dir);

        let store = JsonFileNotebookStore::new(&temp_dir).unwrap();
        let mut nb1 = Notebook::new(NotebookId::new("nb-1"), "Primeiro", CoverStyle::default());
        nb1.description = "Notas de aula".into();
        let nb2 = Notebook::new(NotebookId::new("nb-2"), "Segundo", CoverStyle::default());

        store.save(&nb1).unwrap();
        store.save(&nb2).unwrap();
        store
            .save_order(&[NotebookId::new("nb-2"), NotebookId::new("nb-1")])
            .unwrap();

        let reloaded = store.load_all().unwrap();
        assert_eq!(reloaded.len(), 2);
        assert_eq!(reloaded[0].id, NotebookId::new("nb-2"));
        assert_eq!(reloaded[1].description, "Notas de aula");

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
