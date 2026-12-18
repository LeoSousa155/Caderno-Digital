use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateInfo {
    pub latest_version: String,
    pub release_url: String,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
    Dismissed(UpdateInfo),
    Error(String),
}

pub struct UpdateChecker {
    pub status: UpdateStatus,
    rx: Option<Receiver<Result<Option<UpdateInfo>, String>>>,
    repo: String,
}

impl UpdateChecker {
    pub fn new() -> Self {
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
        if matches!(self.status, UpdateStatus::Checking) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let repo = self.repo.clone();
        self.status = UpdateStatus::Checking;
        self.rx = Some(rx);

        thread::spawn(move || {
            let res = fetch_latest_release(&repo);
            let _ = tx.send(res);
        });
    }

    pub fn poll(&mut self) {
        let Some(rx) = self.rx.as_ref() else {
            return;
        };
        if let Ok(result) = rx.try_recv() {
            self.rx = None;
            self.status = match result {
                Ok(Some(info)) => UpdateStatus::Available(info),
                Ok(None) => UpdateStatus::UpToDate,
                Err(err) => UpdateStatus::Error(err),
            };
        }
    }

    pub fn dismiss(&mut self) {
        if let UpdateStatus::Available(info) = &self.status {
            self.status = UpdateStatus::Dismissed(info.clone());
        }
    }
}

impl Default for UpdateChecker {
    fn default() -> Self {
        Self::new()
    }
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

fn fetch_latest_release(repo: &str) -> Result<Option<UpdateInfo>, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let mut cmd = Command::new("curl");
    cmd.args([
        "-fsSL",
        "--max-time",
        "5",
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

    let current = env!("CARGO_PKG_VERSION");
    if is_newer_version(current, &tag) {
        Ok(Some(UpdateInfo {
            latest_version: tag,
            release_url: html_url,
            notes,
        }))
    } else {
        Ok(None)
    }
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
}
