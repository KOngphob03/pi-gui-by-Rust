use crate::pi::protocol::clean;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    path::{Component, Path, PathBuf},
};

const RECENT_LIMIT: usize = 24;
const SESSION_LIMIT: usize = 100;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub path: PathBuf,
    pub name: String,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub recent: Vec<Workspace>,
    pub last_workspace: Option<PathBuf>,
    pub theme: Theme,
    pub writable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chosen_engine: Option<PathBuf>,
}

impl Preferences {
    pub fn load(path: &Path) -> Self {
        let mut bytes = Vec::new();
        let loaded = File::open(path)
            .ok()
            .and_then(|file| file.take(256 * 1024).read_to_end(&mut bytes).ok())
            .and_then(|_| serde_json::from_slice::<Self>(&bytes).ok());
        let mut prefs = loaded.unwrap_or_default();
        prefs.recent.truncate(RECENT_LIMIT);
        prefs
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let folder = path.parent().ok_or("The settings folder is unavailable.")?;
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(folder)?;
            let mut temp = tempfile::NamedTempFile::new_in(folder)?;
            serde_json::to_writer(temp.as_file_mut(), self)?;
            temp.as_file_mut().flush()?;
            temp.as_file().sync_all()?;
            temp.persist(path)?;
            Ok(())
        };
        write().map_err(|_| "Could not save local preferences.".to_string())
    }

    pub fn touch(&mut self, workspace: &Workspace) {
        self.recent.retain(|row| row.path != workspace.path);
        self.recent.insert(0, workspace.clone());
        self.recent.truncate(RECENT_LIMIT);
        self.last_workspace = Some(workspace.path.clone());
    }
}

pub fn directory(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("Select an absolute workspace folder.".into());
    }
    let path = dunce::canonicalize(path)
        .map_err(|_| "The workspace folder is missing or inaccessible.")?;
    if !path.is_dir() || path.to_str().is_none() {
        return Err("Select an accessible folder with a supported name.".into());
    }
    Ok(path)
}

pub fn label(input: &str) -> Result<String, String> {
    let name = input.trim();
    if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
        return Err("Enter a name between 1 and 100 characters.".into());
    }
    Ok(name.into())
}

pub fn create_folder(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let name = label(name)?;
    let component = Path::new(&name);
    let reserved = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(reserved.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            reserved
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.len() == 1 && matches!(rest.as_bytes()[0], b'1'..=b'9'))
        });
    if !matches!(
        component.components().collect::<Vec<_>>().as_slice(),
        [Component::Normal(_)]
    ) || name.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
        || name.ends_with('.')
        || reserved
    {
        return Err(
            "Enter a valid folder name without path separators or reserved characters.".into(),
        );
    }
    let target = directory(parent)?.join(name);
    fs::create_dir(&target).map_err(|err| match err.kind() {
        std::io::ErrorKind::AlreadyExists => "A file or folder with that name already exists.",
        _ => "Could not create the project folder.",
    })?;
    directory(&target)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRow {
    pub key: String,
    pub name: String,
    pub date: u64,
    #[serde(skip)]
    pub path: PathBuf,
}

#[derive(Deserialize)]
struct SessionHeader {
    #[serde(rename = "type")]
    kind: String,
    cwd: PathBuf,
}

fn belongs_to(path: &Path, workspace: &Path) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut first = Vec::new();
    if BufReader::new(file)
        .take(32 * 1024)
        .read_until(b'\n', &mut first)
        .is_err()
    {
        return false;
    }
    let Ok(header) = serde_json::from_slice::<SessionHeader>(&first) else {
        return false;
    };
    header.kind == "session" && directory(&header.cwd).is_ok_and(|cwd| cwd == workspace)
}

fn session_root(workspace: &Path, config: &Path) -> PathBuf {
    let configured = std::env::var_os("PI_CODING_AGENT_SESSION_DIR")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            // Read only the known setting. Authentication data is never read by the GUI.
            let read_settings = |path: PathBuf| -> Option<PathBuf> {
                let mut bytes = Vec::new();
                File::open(path)
                    .ok()?
                    .take(512 * 1024)
                    .read_to_end(&mut bytes)
                    .ok()?;
                let settings: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
                settings
                    .get("sessionDir")?
                    .as_str()
                    .filter(|path| !path.is_empty())
                    .map(PathBuf::from)
            };
            read_settings(config.join("settings.json"))
        });
    if let Some(root) = configured {
        if let Ok(relative) = root.strip_prefix("~") {
            return dirs::home_dir()
                .unwrap_or_else(|| workspace.to_owned())
                .join(relative);
        }
        return workspace.join(root);
    }
    let path = workspace.to_string_lossy();
    let bucket = path
        .strip_prefix(['/', '\\'])
        .unwrap_or(&path)
        .replace(['/', '\\', ':'], "-");
    config.join("sessions").join(format!("--{bucket}--"))
}

pub fn sessions(
    workspace: &Path,
    config: Option<&Path>,
    current: Option<&Path>,
) -> Vec<SessionRow> {
    let Some(root) = current
        .and_then(Path::parent)
        .map(Path::to_owned)
        .or_else(|| config.map(|config| session_root(workspace, config)))
    else {
        return Vec::new();
    };
    let Ok(root) = dunce::canonicalize(root) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .flatten()
        .take(20_000)
        .filter_map(|entry| {
            let key = entry.file_name().into_string().ok()?;
            if !key.ends_with(".jsonl") || !entry.file_type().ok()?.is_file() {
                return None;
            }
            let changed = entry
                .metadata()
                .ok()?
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?;
            Some((changed, key, entry.path()))
        })
        .collect();
    files.sort_unstable_by_key(|file| std::cmp::Reverse(file.0));
    files
        .into_iter()
        .filter_map(|(changed, key, path)| {
            if !belongs_to(&path, workspace) {
                return None;
            }
            let mut name = session_title(&path).unwrap_or_else(|| key.chars().take(10).collect());
            clean(&mut name);
            Some(SessionRow {
                key,
                name,
                date: changed.as_secs(),
                path,
            })
        })
        .take(SESSION_LIMIT)
        .collect()
}

pub fn checked_session(row: SessionRow, workspace: &Path) -> Result<PathBuf, String> {
    let current =
        dunce::canonicalize(&row.path).map_err(|_| "This session is no longer available.")?;
    if current != row.path || !belongs_to(&current, workspace) {
        return Err("This session does not belong to the active workspace.".into());
    }
    Ok(current)
}

fn session_title(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    let mut named = None;
    let mut first_prompt = None;
    // Metadata is a preview. Pi loads the authoritative message tree via RPC.
    for line in BufReader::new(file)
        .take(512 * 1024)
        .lines()
        .map_while(Result::ok)
        .skip(1)
    {
        let Ok(row) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        match row["type"].as_str() {
            Some("session_info") => named = row["name"].as_str().map(short_title),
            Some("message") if first_prompt.is_none() && row["message"]["role"] == "user" => {
                let content = &row["message"]["content"];
                first_prompt = content
                    .as_str()
                    .or_else(|| {
                        content
                            .as_array()?
                            .iter()
                            .find(|block| block["type"] == "text")?["text"]
                            .as_str()
                    })
                    .map(short_title);
            }
            _ => {}
        }
    }
    named.or(first_prompt).filter(|value| !value.is_empty())
}

fn short_title(text: &str) -> String {
    let mut text = text.to_owned();
    clean(&mut text);
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(100)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_unicode_and_does_not_reuse_an_existing_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert!(create_folder(dir.path(), "../other").is_err());
        assert!(create_folder(dir.path(), "NUL.txt").is_err());
        let path = create_folder(dir.path(), "ทดสอบ project").unwrap();
        assert!(path.ends_with("ทดสอบ project"));
        assert!(create_folder(dir.path(), "ทดสอบ project").is_err());
    }

    #[test]
    fn matches_the_session_working_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let cwd = directory(tmp.path()).unwrap();
        let path = cwd.join("session.jsonl");
        fs::write(
            &path,
            format!("{}\n", serde_json::json!({ "type": "session", "cwd": cwd })),
        )
        .unwrap();
        assert!(belongs_to(&path, &cwd));
        assert!(!belongs_to(&path, &cwd.join("foreign")));
    }
}
