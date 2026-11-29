use serde::Serialize;
use std::{
    env,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, time::timeout};

const PACKAGES: &[&str] = &[
    "@earendil-works/pi-coding-agent",
    "@mariozechner/pi-coding-agent",
];

#[derive(Clone, Debug)]
pub struct Engine {
    pub program: PathBuf,
    entry: Option<PathBuf>,
    source: &'static str,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub version: String,
    pub source: &'static str,
    pub configuration: Option<PathBuf>,
}

pub fn config_dir() -> Option<PathBuf> {
    env::var_os("PI_CODING_AGENT_DIR")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".pi").join("agent")))
}

impl Engine {
    pub(super) fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        if let Some(entry) = &self.entry {
            command.arg(entry);
        }
        command.kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        command
    }

    pub async fn probe(&self) -> Result<EngineInfo, String> {
        let mut command = self.command();
        command
            .args(["--version"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|_| "Pi could not start. Check the executable and Node.js installation.")?;
        let mut stdout =
            tokio::io::BufReader::new(child.stdout.take().ok_or("Pi stdout is unavailable.")?);
        let result = timeout(Duration::from_secs(8), async {
            let line = super::process::read_frame(&mut stdout, 512).await?;
            let status = child.wait().await?;
            Ok::<_, std::io::Error>((line, status))
        })
        .await;
        let Ok(Ok((Some(output), status))) = result else {
            return Err(
                "Pi did not return its version. Check the executable and Node.js installation."
                    .into(),
            );
        };
        let version = std::str::from_utf8(&output).unwrap_or_default().trim();
        let valid = version.len() <= 64
            && version.contains('.')
            && version.starts_with(|c: char| c.is_ascii_digit())
            && version
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'+'));
        if !status.success() || !valid {
            return Err("The selected executable did not report a valid Pi version.".into());
        }
        Ok(EngineInfo {
            version: version.into(),
            source: self.source,
            configuration: config_dir(),
        })
    }
}

fn absolute_file(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let path = dunce::canonicalize(path).ok()?;
    path.is_file().then_some(path)
}

fn path_dirs() -> Vec<PathBuf> {
    env::var_os("PATH")
        .map(|paths| {
            env::split_paths(&paths)
                .filter(|p| p.is_absolute())
                .collect()
        })
        .unwrap_or_default()
}

fn npm_engine(prefix: &Path) -> Option<Engine> {
    let bin = if cfg!(windows) { "node.exe" } else { "node" };
    let node = absolute_file(&prefix.join(bin))
        .or_else(|| {
            path_dirs()
                .iter()
                .find_map(|dir| absolute_file(&dir.join(bin)))
        })
        .or_else(|| {
            // A desktop launch does not inherit the PATH changes made by a shell profile.
            let root = env::var_os("FNM_DIR")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| {
                    let data = if cfg!(windows) {
                        dirs::config_dir()
                    } else {
                        dirs::data_local_dir()
                    };
                    data.map(|dir| dir.join("fnm"))
                })?;
            absolute_file(&root.join("aliases").join("default").join(bin))
        })?;
    for package in PACKAGES {
        let root = prefix.join("node_modules").join(package);
        let Some(manifest) = std::fs::read(root.join("package.json"))
            .ok()
            .filter(|v| v.len() < 128 * 1024)
        else {
            continue;
        };
        let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(&manifest) else {
            continue;
        };
        if manifest["name"].as_str() != Some(*package) {
            continue;
        }
        let Some(bin) = manifest["bin"]["pi"].as_str() else {
            continue;
        };
        let Some(entry) = absolute_file(&root.join(bin)) else {
            continue;
        };
        let Ok(root) = dunce::canonicalize(root) else {
            continue;
        };
        if entry.starts_with(root) {
            return Some(Engine {
                program: node,
                entry: Some(entry),
                source: "npm",
            });
        }
    }
    None
}

fn selected(path: &Path) -> Option<Engine> {
    if !path.is_absolute() {
        return None;
    }
    if cfg!(windows) {
        if path.file_name()?.to_str()?.eq_ignore_ascii_case("pi.cmd") {
            return absolute_file(path).and_then(|_| npm_engine(path.parent()?));
        }
        if !path.extension()?.to_str()?.eq_ignore_ascii_case("exe") {
            return None;
        }
    }
    Some(Engine {
        program: absolute_file(path)?,
        entry: None,
        source: "executable",
    })
}

pub async fn discover(override_path: Option<&Path>) -> Result<(Engine, EngineInfo), String> {
    if let Some(path) = override_path {
        let engine = selected(path).ok_or("Select a Pi executable or an npm-installed pi.cmd.")?;
        let info = engine.probe().await?;
        return Ok((engine, info));
    }
    let mut dirs = path_dirs();
    if let Some(prefix) = env::var_os("npm_config_prefix")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        dirs.push(prefix);
    }
    if let Some(data) = dirs::config_dir() {
        dirs.push(data.join("npm"));
    }
    if let Some(home) = dirs::home_dir() {
        dirs.extend([home.join(".local/bin"), home.join(".bun/bin")]);
    }
    let executable = if cfg!(windows) { "pi.exe" } else { "pi" };
    for folder in dirs {
        let engine = selected(&folder.join(executable)).or_else(|| npm_engine(&folder));
        if let Some(engine) = engine
            && let Ok(info) = engine.probe().await
        {
            return Ok((engine, info));
        }
    }
    Err("Pi was not found. Install Pi with its official instructions, then retry or select the executable.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn reports_a_missing_manually_selected_engine() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing-pi.exe");
        assert!(discover(Some(&path)).await.is_err());
    }
}
