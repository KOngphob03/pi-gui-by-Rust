use crate::{
    pi::{
        Client, EngineInfo, discover,
        protocol::{Command, Image, Message, Model, Record, ThinkingLevel, clean, clean_message},
    },
    workspace::{self, Preferences, SessionRow, Theme, Workspace},
};
use base64::Engine as _;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
};
use tauri::{AppHandle, State, ipc::Channel};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tokio::sync::{Mutex as AsyncMutex, broadcast};

const MAX_IMAGE: usize = 2 * 1024 * 1024;

pub struct AppState {
    settings: Mutex<Preferences>,
    path: PathBuf,
    extension: PathBuf,
    change: AsyncMutex<()>,
    active: Mutex<Option<Active>>,
    sequence: AtomicU64,
}

struct Active {
    connection: Connection,
    exit: crate::pi::ExitGuard,
}

#[derive(Clone)]
struct Connection {
    generation: u64,
    workspace: Workspace,
    engine: EngineInfo,
    client: Client,
    dialogs: Arc<Mutex<HashMap<String, ()>>>,
    images: Arc<Mutex<HashMap<u64, Image>>>,
}

impl AppState {
    pub fn new(path: PathBuf, extension: PathBuf) -> Self {
        Self {
            settings: Mutex::new(Preferences::load(&path)),
            path,
            extension,
            change: AsyncMutex::new(()),
            active: Mutex::new(None),
            sequence: AtomicU64::new(1),
        }
    }

    pub async fn shutdown(&self) {
        let current = self.active.lock().ok().and_then(|mut active| active.take());
        if let Some(active) = current {
            active.exit.stop().await;
        }
    }

    fn prefs(&self) -> Result<Preferences, String> {
        Ok(lock(&self.settings)?.clone())
    }

    fn revise(
        &self,
        change: impl FnOnce(&mut Preferences) -> Result<(), String>,
    ) -> Result<Preferences, String> {
        let mut prefs = lock(&self.settings)?;
        let mut adjusted = prefs.clone();
        change(&mut adjusted)?;
        adjusted.save(&self.path)?;
        *prefs = adjusted.clone();
        Ok(adjusted)
    }

    fn connection(&self, generation: u64) -> Result<Connection, String> {
        lock(&self.active)?
            .as_ref()
            .filter(|active| active.connection.generation == generation)
            .map(|active| active.connection.clone())
            .ok_or_else(|| "This workspace is no longer active.".into())
    }

    fn next(&self) -> u64 {
        self.sequence.fetch_add(1, Ordering::Relaxed)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, String> {
    mutex
        .lock()
        .map_err(|_| "Pi GUI could not access its current state. Restart the app.".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    settings: Preferences,
    engine: Option<EngineInfo>,
    error: Option<String>,
}

#[tauri::command]
pub async fn bootstrap(state: State<'_, AppState>) -> Result<Bootstrap, String> {
    let settings = state.prefs()?;
    let (engine, error) = match discover(settings.chosen_engine.as_deref()).await {
        Ok((_, info)) => (Some(info), None),
        Err(error) => (None, Some(error)),
    };
    Ok(Bootstrap {
        settings,
        engine,
        error,
    })
}

fn selected_file(file: Option<FilePath>) -> Result<Option<PathBuf>, String> {
    file.map(|file| {
        file.into_path()
            .map_err(|_| "Select a local file or folder.")
    })
    .transpose()
    .map_err(str::to_string)
}

#[tauri::command]
pub async fn choose_engine(
    app: AppHandle,
    state: State<'_, AppState>,
    automatic: bool,
) -> Result<Option<EngineInfo>, String> {
    let choice = if automatic {
        None
    } else {
        let pick = tauri::async_runtime::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_title("Select the installed Pi engine")
                .add_filter("Pi executable", &["exe", "cmd"])
                .blocking_pick_file()
        })
        .await
        .map_err(|_| "Could not open the executable picker.")?;
        let Some(path) = selected_file(pick)? else {
            return Ok(None);
        };
        Some(path)
    };
    let (_, info) = discover(choice.as_deref()).await?;
    state.revise(|prefs| {
        prefs.chosen_engine = choice;
        Ok(())
    })?;
    Ok(Some(info))
}

#[tauri::command]
pub fn set_preferences(
    state: State<'_, AppState>,
    theme: Theme,
    writable: bool,
) -> Result<Preferences, String> {
    state.revise(|prefs| {
        prefs.theme = theme;
        prefs.writable = writable;
        Ok(())
    })
}

#[tauri::command]
pub fn update_recent(
    state: State<'_, AppState>,
    path: PathBuf,
    name: Option<String>,
) -> Result<Preferences, String> {
    let name = name.as_deref().map(workspace::label).transpose()?;
    state.revise(|prefs| {
        let index = prefs
            .recent
            .iter()
            .position(|workspace| workspace.path == path)
            .ok_or("Unknown workspace.")?;
        if let Some(name) = name {
            prefs.recent[index].name = name;
        } else {
            prefs.recent.remove(index);
            if prefs.last_workspace.as_ref() == Some(&path) {
                prefs.last_workspace = None;
            }
        }
        Ok(())
    })
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Open {
    Pick,
    Create { name: String },
    Recent { path: PathBuf },
}

#[derive(Serialize, Clone)]
pub struct Envelope {
    generation: u64,
    record: Record,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    generation: u64,
    workspace: Workspace,
    settings: Preferences,
    engine: EngineInfo,
    writable: bool,
    chat: Snapshot,
}

#[tauri::command]
pub async fn open_workspace(
    app: AppHandle,
    state: State<'_, AppState>,
    target: Open,
    events: Channel<Envelope>,
) -> Result<Option<Opened>, String> {
    let _change = state.change.lock().await;
    let prefs = state.prefs()?;
    let (engine, info) = discover(prefs.chosen_engine.as_deref()).await?;
    let path = match target {
        Open::Recent { path } => {
            if !prefs.recent.iter().any(|row| row.path == path) {
                return Err("Choose a workspace from recent projects.".into());
            }
            workspace::directory(&path)?
        }
        target => {
            let picker = app.clone();
            let title = match &target {
                Open::Create { name } => {
                    workspace::label(name)?;
                    "Choose a parent folder"
                }
                _ => "Open a project folder",
            };
            let choice = tauri::async_runtime::spawn_blocking(move || {
                picker
                    .dialog()
                    .file()
                    .set_title(title)
                    .blocking_pick_folder()
            })
            .await
            .map_err(|_| "Could not open the folder picker.")?;
            let Some(path) = selected_file(choice)? else {
                return Ok(None);
            };
            match target {
                Open::Create { name } => workspace::create_folder(&path, &name)?,
                _ => workspace::directory(&path)?,
            }
        }
    };
    let workspace = prefs
        .recent
        .iter()
        .find(|row| row.path == path)
        .cloned()
        .unwrap_or_else(|| Workspace {
            name: path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            path,
        });
    if !state.extension.is_file() {
        return Err("The bundled approval extension is missing. Reinstall Pi GUI.".into());
    }
    let (client, exit, records) =
        Client::start(&engine, &workspace.path, &state.extension, prefs.writable)?;
    let discovered = client.request(Command::Commands).await?;
    let hook_ready = discovered["commands"].as_array().is_some_and(|commands| {
        commands.iter().any(|command| {
            command["name"] == "gui-approval-ready" && command["source"] == "extension"
        })
    });
    if !hook_ready {
        return Err(
            "Pi did not load the approval hook. Pi GUI requires a compatible Pi 1.7 installation."
                .into(),
        );
    }
    let generation = state.next();
    let connection = Connection {
        generation,
        workspace: workspace.clone(),
        engine: info.clone(),
        client,
        dialogs: Arc::default(),
        images: Arc::default(),
    };
    let chat = connection.snapshot().await?;
    let settings = state.revise(|prefs| {
        prefs.touch(&workspace);
        Ok(())
    })?;
    *lock(&state.active)? = Some(Active {
        connection: connection.clone(),
        exit,
    });
    tokio::spawn(forward(connection, records, events));
    Ok(Some(Opened {
        generation,
        workspace,
        settings,
        engine: info,
        writable: prefs.writable,
        chat,
    }))
}

async fn forward(
    connection: Connection,
    mut records: broadcast::Receiver<Record>,
    events: Channel<Envelope>,
) {
    loop {
        let record = match records.recv().await {
            Ok(record) => record,
            Err(broadcast::error::RecvError::Closed) => break,
            Err(broadcast::error::RecvError::Lagged(_)) => Record::Disconnected {
                message: "Pi sent more updates than the app could display. Reopen the workspace and resume the session.".into(),
            },
        };
        if let Record::ExtensionUiRequest {
            ref id, ref method, ..
        } = record
        {
            if method == "confirm" {
                if let Record::ExtensionUiRequest {
                    message: Some(message),
                    ..
                } = &record
                    && message.contains("[redacted]")
                {
                    let _ = connection
                        .client
                        .request(Command::Confirm {
                            id: id.clone(),
                            confirmed: false,
                        })
                        .await;
                    continue;
                }
                let Ok(mut dialogs) = lock(&connection.dialogs) else {
                    break;
                };
                dialogs.clear();
                dialogs.insert(id.clone(), ());
            } else if method != "notify" {
                continue;
            }
        }
        if matches!(record, Record::AgentSettled | Record::Disconnected { .. })
            && let Ok(mut dialogs) = lock(&connection.dialogs)
        {
            dialogs.clear();
        }
        let disconnected = matches!(record, Record::Disconnected { .. });
        if events
            .send(Envelope {
                generation: connection.generation,
                record,
            })
            .is_err()
            || disconnected
        {
            break;
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    messages: Vec<Message>,
    models: Vec<Model>,
    model: Option<Model>,
    thinking: Option<ThinkingLevel>,
    levels: Vec<ThinkingLevel>,
    sessions: Vec<SessionRow>,
    session: Option<String>,
    context_percent: Option<f64>,
    total_tokens: Option<u64>,
    cost: Option<f64>,
    streaming: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PiState {
    model: Option<Model>,
    thinking_level: Option<ThinkingLevel>,
    #[serde(default)]
    is_streaming: bool,
    #[serde(default)]
    is_compacting: bool,
    session_file: Option<PathBuf>,
}

fn decode<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|_| "Pi returned an unsupported response.".into())
}

impl Connection {
    async fn sessions(&self, current: Option<PathBuf>) -> Result<Vec<SessionRow>, String> {
        let workspace = self.workspace.path.clone();
        let config = self.engine.configuration.clone();
        tokio::task::spawn_blocking(move || {
            workspace::sessions(&workspace, config.as_deref(), current.as_deref())
        })
        .await
        .map_err(|_| "Could not list workspace sessions.".into())
    }

    async fn snapshot(&self) -> Result<Snapshot, String> {
        let (status, messages, models, levels, stats) = tokio::try_join!(
            self.client.request(Command::State),
            self.client.request(Command::Messages),
            self.client.request(Command::Models),
            self.client.request(Command::ThinkingLevels),
            self.client.request(Command::Stats),
        )?;
        let status: PiState = decode(status)?;
        let session = status
            .session_file
            .as_ref()
            .and_then(|file| file.file_name()?.to_str().map(str::to_owned));
        let sessions = self.sessions(status.session_file).await?;
        let mut messages: Vec<Message> = decode(messages["messages"].clone())?;
        if messages.len() > 500 {
            messages.drain(..messages.len() - 500);
        }
        messages.retain(|message| !matches!(message, Message::Other));
        messages.iter_mut().for_each(clean_message);
        Ok(Snapshot {
            messages,
            models: decode(models["models"].clone())?,
            model: status.model,
            thinking: status.thinking_level,
            levels: decode(levels["levels"].clone())?,
            sessions,
            session,
            context_percent: stats["contextUsage"]["percent"].as_f64(),
            total_tokens: stats["tokens"]["total"].as_u64(),
            cost: stats["cost"].as_f64(),
            streaming: status.is_streaming || status.is_compacting,
        })
    }
}

#[tauri::command]
pub async fn snapshot(state: State<'_, AppState>, generation: u64) -> Result<Snapshot, String> {
    state.connection(generation)?.snapshot().await
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Action {
    Prompt {
        message: String,
        attachments: Vec<u64>,
    },
    Abort,
    NewSession,
    Resume {
        key: String,
    },
    Model {
        provider: String,
        id: String,
    },
    Thinking {
        level: ThinkingLevel,
    },
    RenameSession {
        name: String,
    },
    Compact,
    Confirm {
        id: String,
        confirmed: bool,
    },
    Detach {
        id: u64,
    },
}

#[tauri::command]
pub async fn action(
    state: State<'_, AppState>,
    generation: u64,
    action: Action,
) -> Result<Value, String> {
    let connection = state.connection(generation)?;
    let command = match action {
        Action::Prompt {
            message,
            attachments,
        } => {
            if (message.trim().is_empty() && attachments.is_empty())
                || message.len() > 64 * 1024
                || attachments.len() > 2
                || message.contains('\0')
            {
                return Err("Enter a prompt under 64 KB with up to two images.".into());
            }
            let images = {
                let selected = lock(&connection.images)?;
                attachments
                    .into_iter()
                    .map(|id| {
                        selected
                            .get(&id)
                            .cloned()
                            .ok_or("An attachment is no longer available.")
                    })
                    .collect::<Result<Vec<_>, _>>()?
            };
            Command::Prompt { message, images }
        }
        Action::Abort => {
            let ids: Vec<_> = lock(&connection.dialogs)?
                .drain()
                .map(|(id, ())| id)
                .collect();
            for id in ids {
                connection
                    .client
                    .request(Command::Confirm {
                        id,
                        confirmed: false,
                    })
                    .await?;
            }
            Command::Abort
        }
        Action::NewSession => Command::NewSession,
        Action::Resume { key } => {
            let status: PiState = decode(connection.client.request(Command::State).await?)?;
            let row = connection
                .sessions(status.session_file)
                .await?
                .into_iter()
                .find(|row| row.key == key)
                .ok_or("This session is no longer available.")?;
            Command::SwitchSession {
                path: workspace::checked_session(row, &connection.workspace.path)?,
            }
        }
        Action::Model { provider, id } => {
            if provider.is_empty()
                || id.is_empty()
                || provider.len() > 128
                || id.len() > 256
                || provider.chars().chain(id.chars()).any(char::is_control)
            {
                return Err("Choose an available Pi model.".into());
            }
            Command::SetModel {
                provider,
                model_id: id,
            }
        }
        Action::Thinking { level } => Command::SetThinking { level },
        Action::RenameSession { name } => Command::RenameSession {
            name: workspace::label(&name)?,
        },
        Action::Compact => Command::Compact,
        Action::Confirm { id, confirmed } => {
            if lock(&connection.dialogs)?.remove(&id).is_none() {
                return Err("This approval request has expired.".into());
            }
            Command::Confirm { id, confirmed }
        }
        Action::Detach { id } => {
            lock(&connection.images)?.remove(&id);
            return Ok(Value::Null);
        }
    };
    let command_name = command.name();
    let data = connection.client.request(command).await?;
    if matches!(command_name, "new_session" | "switch_session") && data["cancelled"] == true {
        return Err("Pi cancelled the session change.".into());
    }
    Ok(if command_name == "prompt" {
        json!({ "disposition": data["disposition"].as_str() })
    } else {
        Value::Null
    })
}

#[derive(Serialize)]
pub struct Attachment {
    id: u64,
    name: String,
}

fn load_image(path: &Path) -> Result<Image, String> {
    let file = std::fs::File::open(path).map_err(|_| "Could not read the selected image.")?;
    if !file.metadata().is_ok_and(|meta| meta.is_file()) {
        return Err("Select an image file.".into());
    }
    let mut bytes = Vec::new();
    file.take((MAX_IMAGE + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read the selected image.")?;
    if bytes.len() > MAX_IMAGE {
        return Err("Choose an image of 2 MB or less.".into());
    }
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        return Err("Choose a PNG, JPEG or WebP image.".into());
    };
    Ok(Image {
        data: base64::engine::general_purpose::STANDARD.encode(bytes),
        mime_type: mime.into(),
    })
}

#[tauri::command]
pub async fn attach_image(
    app: AppHandle,
    state: State<'_, AppState>,
    generation: u64,
) -> Result<Option<Attachment>, String> {
    let connection = state.connection(generation)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Attach an image")
            .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
            .blocking_pick_file();
        let Some(path) = selected_file(picked)? else {
            return Ok::<_, String>(None);
        };
        let mut name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        clean(&mut name);
        Ok(Some((name, load_image(&path)?)))
    })
    .await
    .map_err(|_| "Could not open the image picker.")??;
    let Some((name, image)) = result else {
        return Ok(None);
    };
    state.connection(generation)?;
    let mut images = lock(&connection.images)?;
    if images.len() >= 2 {
        return Err("Remove an existing attachment before adding another.".into());
    }
    let id = state.next();
    images.insert(id, image);
    Ok(Some(Attachment { id, name }))
}
