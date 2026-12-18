use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use core_model::AppConfig;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub latest_version: String,
    pub release_url: String,
    pub download_url: Option<String>,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
    Downloading(UpdateInfo),
    ReadyToRestart {
        info: UpdateInfo,
        staged_exe: PathBuf,
    },
    Dismissed(UpdateInfo),
    Error(String),
}

enum UpdaterMsg {
    CheckDone(Result<Option<UpdateInfo>, String>),
    DownloadDone(UpdateInfo, Result<PathBuf, String>),
}

pub struct UpdateChecker {
    pub status: UpdateStatus,
    rx: Option<Receiver<UpdaterMsg>>,
    repo: String,
}

impl UpdateChecker {
    pub fn new() -> Self {
        cleanup_old_executable();
        let repo = option_env!("CADERNO_GITHUB_REPO")
            .unwrap_or("LeoSousa155/Caderno-Digital")
            .to_string();
        let mut checker = Self {
            status: UpdateStatus::Idle,
            rx: None,
            repo,
        };
        checker.start_check();
        checker
    }

    pub fn start_check(&mut self) {
        if matches!(
            self.status,
            UpdateStatus::Checking | UpdateStatus::Downloading(_)
        ) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let repo = self.repo.clone();
        self.status = UpdateStatus::Checking;
        self.rx = Some(rx);

        thread::spawn(move || {
            let res = fetch_latest_release(&repo);
            let _ = tx.send(UpdaterMsg::CheckDone(res));
        });
    }

    fn start_download(&mut self, info: UpdateInfo) {
        let Some(url) = info.download_url.clone() else {
            self.status = UpdateStatus::Available(info);
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.status = UpdateStatus::Downloading(info.clone());
        self.rx = Some(rx);

        thread::spawn(move || {
            let res = download_and_extract_update(&url);
            let _ = tx.send(UpdaterMsg::DownloadDone(info, res));
        });
    }

    pub fn poll(&mut self) {
        let msg = {
            let Some(rx) = self.rx.as_ref() else {
                return;
            };
            rx.try_recv().ok()
        };

        let Some(msg) = msg else {
            return;
        };
        self.rx = None;

        match msg {
            UpdaterMsg::CheckDone(Ok(Some(info))) => {
                // Descarrega automaticamente em segundo plano quando há uma nova versão
                if info.download_url.is_some() {
                    self.start_download(info);
                } else {
                    self.status = UpdateStatus::Available(info);
                }
            }
            UpdaterMsg::CheckDone(Ok(None)) => {
                self.status = UpdateStatus::UpToDate;
            }
            UpdaterMsg::CheckDone(Err(err)) => {
                self.status = UpdateStatus::Error(err);
            }
            UpdaterMsg::DownloadDone(info, Ok(staged_exe)) => {
                self.status = UpdateStatus::ReadyToRestart { info, staged_exe };
            }
            UpdaterMsg::DownloadDone(info, Err(_)) => {
                // Fallback: permite abrir a página da release manualmente
                self.status = UpdateStatus::Available(info);
            }
        }
    }

    pub fn dismiss(&mut self) {
        match &self.status {
            UpdateStatus::Available(info)
            | UpdateStatus::Downloading(info)
            | UpdateStatus::ReadyToRestart { info, .. } => {
                self.status = UpdateStatus::Dismissed(info.clone());
            }
            _ => {}
        }
    }
}

impl Default for UpdateChecker {
    fn default() -> Self {
        Self::new()
    }
}

/// Remove o executável `.old` deixado pela atualização anterior.
pub fn cleanup_old_executable() {
    if let Ok(exe) = std::env::current_exe() {
        let old = old_exe_path(&exe);
        if old.exists() {
            let _ = fs::remove_file(old);
        }
    }
}

fn old_exe_path(exe: &std::path::Path) -> PathBuf {
    let mut os = exe.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

/// Versão efetiva instalada (máximo entre a versão compilada e a última atualização aplicada).
pub fn current_app_version() -> String {
    let compiled = option_env!("CADERNO_APP_VERSION")
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .unwrap_or(env!("CARGO_PKG_VERSION"));
    let cfg = AppConfig::load();
    if let Some(installed) = cfg.installed_version {
        if is_newer_version(compiled, &installed) {
            return installed;
        }
    }
    compiled.trim_start_matches(['v', 'V']).to_string()
}

/// Substitui o executável atual pelo binário transferido, regista a versão e reinicia a aplicação.
pub fn apply_update_and_restart(staged_exe: &std::path::Path, new_version: &str) -> Result<(), String> {
    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let old_exe = old_exe_path(&current_exe);
    if old_exe.exists() {
        let _ = fs::remove_file(&old_exe);
    }

    fs::rename(&current_exe, &old_exe).map_err(|e| format!("Falha ao mover executável atual: {e}"))?;
    if let Err(e) = fs::copy(staged_exe, &current_exe) {
        // Restaura o executável original se a cópia falhar
        let _ = fs::rename(&old_exe, &current_exe);
        return Err(format!("Falha ao instalar novo executável: {e}"));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&current_exe, fs::Permissions::from_mode(0o755));
    }

    let mut cfg = AppConfig::load();
    cfg.installed_version = Some(new_version.trim().trim_start_matches(['v', 'V']).to_string());
    let _ = cfg.save();

    Command::new(&current_exe)
        .spawn()
        .map_err(|e| format!("Falha ao reiniciar aplicação: {e}"))?;

    std::process::exit(0);
}

/// Compara duas versões semânticas (ex.: "0.1.0" vs "v0.2.0").
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.trim()
            .trim_start_matches(['v', 'V'])
            .split(['.', '-', '+'])
            .take(3)
            .filter_map(|part| part.parse::<u64>().ok())
            .collect()
    };
    let mut cur = parse(current);
    let mut lat = parse(latest);
    while cur.len() < 3 {
        cur.push(0);
    }
    while lat.len() < 3 {
        lat.push(0);
    }
    lat > cur
}

fn platform_asset_name() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "CadernoDigital-windows-arm64.exe"
    }
    #[cfg(all(target_os = "windows", not(target_arch = "aarch64")))]
    {
        "CadernoDigital-windows-x86_64.exe"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "CadernoDigital-macos-arm64.tar.gz"
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        "CadernoDigital-macos-x86_64.tar.gz"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "CadernoDigital-linux-arm64.tar.gz"
    }
    #[cfg(all(target_os = "linux", not(target_arch = "aarch64")))]
    {
        "CadernoDigital-linux-x86_64.tar.gz"
    }
}

#[cfg(not(target_os = "windows"))]
fn platform_bin_name() -> &'static str {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "CadernoDigital-macos-arm64"
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        "CadernoDigital-macos-x86_64"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "CadernoDigital-linux-arm64"
    }
    #[cfg(all(target_os = "linux", not(target_arch = "aarch64")))]
    {
        "CadernoDigital-linux-x86_64"
    }
}

fn fetch_latest_release(repo: &str) -> Result<Option<UpdateInfo>, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let mut cmd = Command::new("curl");
    cmd.args([
        "-fsSL",
        "--max-time",
        "8",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "User-Agent: CadernoDigital-Updater",
        &url,
    ]);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd.output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(format!("HTTP/curl falhou ({})", output.status));
    }

    let body = String::from_utf8_lossy(&output.stdout);
    let tag = extract_json_string(&body, "tag_name")
        .ok_or_else(|| "tag_name não encontrado".to_string())?;
    let html_url = extract_json_string(&body, "html_url")
        .unwrap_or_else(|| format!("https://github.com/{repo}/releases/latest"));
    let notes = extract_json_string(&body, "body").unwrap_or_default();
    let download_url = extract_asset_download_url(&body, platform_asset_name());

    let current = current_app_version();
    if is_newer_version(&current, &tag) {
        Ok(Some(UpdateInfo {
            latest_version: tag,
            release_url: html_url,
            download_url,
            notes,
        }))
    } else {
        Ok(None)
    }
}

fn download_and_extract_update(url: &str) -> Result<PathBuf, String> {
    let stage_dir = std::env::temp_dir().join("caderno_digital_update");
    let _ = fs::remove_dir_all(&stage_dir);
    fs::create_dir_all(&stage_dir).map_err(|e| e.to_string())?;

    let archive_path = stage_dir.join(platform_asset_name());
    let mut dl = Command::new("curl");
    dl.args(["-fsSL", "-L", "--max-time", "60", "-o"])
        .arg(&archive_path)
        .arg(url);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        dl.creation_flags(CREATE_NO_WINDOW);
    }

    let dl_out = dl.output().map_err(|e| e.to_string())?;
    if !dl_out.status.success() {
        return Err("Falha ao transferir pacote de atualização".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        if archive_path.exists() {
            Ok(archive_path)
        } else {
            Err("Executável não encontrado após transferência".to_string())
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let status = Command::new("tar")
            .args(["-xzf"])
            .arg(&archive_path)
            .arg("-C")
            .arg(&stage_dir)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("Falha ao extrair atualização".to_string());
        }
        let bin_path = stage_dir.join(platform_bin_name());
        if bin_path.exists() {
            Ok(bin_path)
        } else {
            Err("Binário não encontrado no pacote".to_string())
        }
    }
}

pub fn extract_asset_download_url(json: &str, asset_name: &str) -> Option<String> {
    let mut search_from = 0;
    let needle = "\"browser_download_url\"";
    while let Some(rel) = json[search_from..].find(needle) {
        let abs = search_from + rel;
        if let Some(url) = extract_json_string(&json[abs..], "browser_download_url") {
            if url.ends_with(asset_name) {
                return Some(url);
            }
        }
        search_from = abs + needle.len();
    }
    None
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in after_colon[1..].chars() {
        if escaped {
            match ch {
                'n' => out.push('\n'),
                'r' => {}
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                other => out.push(other),
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

pub fn open_url_in_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison_handles_v_prefix_and_semver() {
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("1.0.0", "v0.9.9"));
    }

    #[test]
    fn extract_json_string_parses_release_fields() {
        let sample = r#"{"tag_name": "v0.2.0", "html_url": "https://github.com/a/b/releases/tag/v0.2.0"}"#;
        assert_eq!(extract_json_string(sample, "tag_name").as_deref(), Some("v0.2.0"));
        assert_eq!(
            extract_json_string(sample, "html_url").as_deref(),
            Some("https://github.com/a/b/releases/tag/v0.2.0")
        );
    }

    #[test]
    fn extract_asset_download_url_finds_matching_platform_asset() {
        let sample = r#"{"assets":[{"browser_download_url":"https://github.com/a/b/releases/download/v0.2.0/CadernoDigital-linux-x64.tar.gz"},{"browser_download_url":"https://github.com/a/b/releases/download/v0.2.0/CadernoDigital-windows-x64.zip"}]}"#;
        assert_eq!(
            extract_asset_download_url(sample, "CadernoDigital-windows-x64.zip").as_deref(),
            Some("https://github.com/a/b/releases/download/v0.2.0/CadernoDigital-windows-x64.zip")
        );
    }
}
