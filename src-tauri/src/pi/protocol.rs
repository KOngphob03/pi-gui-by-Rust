use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::LazyLock;

const TEXT_LIMIT: usize = 128 * 1024;

#[derive(Debug)]
pub enum Command {
    State,
    Messages,
    Models,
    Commands,
    Stats,
    ThinkingLevels,
    Prompt { message: String, images: Vec<Image> },
    Abort,
    NewSession,
    SwitchSession { path: std::path::PathBuf },
    SetModel { provider: String, model_id: String },
    SetThinking { level: ThinkingLevel },
    RenameSession { name: String },
    Compact,
    Confirm { id: String, confirmed: bool },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Image {
    pub data: String,
    #[serde(rename = "mimeType")]
    pub mime_type: String,
}

#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ThinkingLevel {
    Off,
    Minimal,
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Self::State => "get_state",
            Self::Messages => "get_messages",
            Self::Models => "get_available_models",
            Self::Commands => "get_commands",
            Self::Stats => "get_session_stats",
            Self::ThinkingLevels => "get_available_thinking_levels",
            Self::Prompt { .. } => "prompt",
            Self::Abort => "abort",
            Self::NewSession => "new_session",
            Self::SwitchSession { .. } => "switch_session",
            Self::SetModel { .. } => "set_model",
            Self::SetThinking { .. } => "set_thinking_level",
            Self::RenameSession { .. } => "set_session_name",
            Self::Compact => "compact",
            Self::Confirm { .. } => "extension_ui_response",
        }
    }

    pub fn expects_reply(&self) -> bool {
        !matches!(self, Self::Confirm { .. })
    }

    pub fn encode(self, sequence: u64) -> Vec<u8> {
        let name = self.name();
        if let Self::Confirm { id, confirmed } = self {
            return encode(json!({ "type": name, "id": id, "confirmed": confirmed }));
        }
        let mut request = match self {
            Self::Prompt { message, images } => {
                let images: Vec<_> = images
                    .into_iter()
                    .map(|image| {
                        json!({
                            "type": "image", "data": image.data, "mimeType": image.mime_type
                        })
                    })
                    .collect();
                json!({ "message": message, "images": images })
            }
            Self::SwitchSession { path } => json!({ "sessionPath": path }),
            Self::SetModel { provider, model_id } => {
                json!({ "provider": provider, "modelId": model_id })
            }
            Self::SetThinking { level } => json!({ "level": level }),
            Self::RenameSession { name } => json!({ "name": name }),
            _ => json!({}),
        };
        request["type"] = json!(name);
        request["id"] = json!(sequence.to_string());
        encode(request)
    }
}

fn encode(value: Value) -> Vec<u8> {
    let mut line = value.to_string().into_bytes();
    line.push(b'\n');
    line
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Record {
    Response {
        id: Option<String>,
        command: String,
        success: bool,
        data: Option<Value>,
    },
    AgentStart,
    AgentSettled,
    MessageStart {
        message: Message,
    },
    MessageUpdate {
        #[serde(rename = "assistantMessageEvent")]
        update: MessageUpdate,
    },
    MessageEnd {
        message: Message,
    },
    ToolExecutionStart {
        #[serde(rename = "toolCallId")]
        id: String,
        #[serde(rename = "toolName")]
        name: String,
        args: Value,
    },
    ToolExecutionUpdate {
        #[serde(rename = "toolCallId")]
        id: String,
        #[serde(rename = "toolName")]
        name: String,
        #[serde(rename = "partialResult")]
        result: ToolResult,
    },
    ToolExecutionEnd {
        #[serde(rename = "toolCallId")]
        id: String,
        #[serde(rename = "toolName")]
        name: String,
        result: ToolResult,
        #[serde(rename = "isError")]
        is_error: bool,
    },
    ExtensionUiRequest {
        id: String,
        method: String,
        title: Option<String>,
        message: Option<String>,
    },
    Disconnected {
        message: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "role", rename_all = "camelCase")]
pub enum Message {
    User {
        content: UserContent,
    },
    Assistant {
        content: Vec<Block>,
        #[serde(rename = "stopReason")]
        stop_reason: Option<String>,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum UserContent {
    Text(String),
    Blocks(Vec<Block>),
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Block {
    Text {
        text: String,
    },
    Thinking {
        thinking: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessageUpdate {
    TextDelta {
        #[serde(rename = "contentIndex")]
        index: u32,
        delta: String,
    },
    ThinkingDelta {
        #[serde(rename = "contentIndex")]
        index: u32,
        delta: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ToolResult {
    #[serde(default)]
    content: Vec<Block>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Model {
    pub provider: String,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub input: Vec<String>,
    #[serde(default)]
    pub reasoning: bool,
}

static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?ix)
      (?:\b(?:bearer|basic)\s+[A-Za-z0-9_./+=-]{8,})
      |(?:\b(?:sk|ghp|gho|ghu|github_pat|xoxb|xoxp)[-_][A-Za-z0-9_-]{10,})
      |(?:["']?(?:api[_-]?key|access[_-]?token|refresh[_-]?token|client[_-]?secret|password)["']?\s*[:=]\s*["']?[^\s"',}]{4,})
    "#).expect("valid secret pattern")
});

pub fn clean(text: &mut String) {
    let safe = SECRET.replace_all(text, "[redacted]");
    if safe.len() > TEXT_LIMIT {
        let end = safe.floor_char_boundary(TEXT_LIMIT);
        *text = format!("{}…", &safe[..end]);
    } else if matches!(safe, std::borrow::Cow::Owned(_)) {
        *text = safe.into_owned();
    }
}

fn clean_blocks(blocks: &mut Vec<Block>) {
    blocks.truncate(256);
    for block in blocks {
        match block {
            Block::Text { text } | Block::Thinking { thinking: text } => clean(text),
            Block::Other => {}
        }
    }
}

pub fn clean_message(message: &mut Message) {
    match message {
        Message::User {
            content: UserContent::Text(text),
        } => clean(text),
        Message::User {
            content: UserContent::Blocks(blocks),
        }
        | Message::Assistant {
            content: blocks, ..
        } => clean_blocks(blocks),
        Message::Other => {}
    }
}

pub fn redact_record(mut record: Record) -> Record {
    match &mut record {
        Record::MessageStart { message } | Record::MessageEnd { message } => clean_message(message),
        Record::MessageUpdate {
            update:
                MessageUpdate::TextDelta { delta, .. } | MessageUpdate::ThinkingDelta { delta, .. },
        } => clean(delta),
        Record::ToolExecutionStart { args, .. } => {
            let mut projected = json!({});
            for field in ["command", "path", "pattern"] {
                if let Some(value) = args[field].as_str() {
                    let mut content = value.to_string();
                    clean(&mut content);
                    projected[field] = json!(content);
                }
            }
            *args = projected;
        }
        Record::ToolExecutionUpdate { result, .. } | Record::ToolExecutionEnd { result, .. } => {
            clean_blocks(&mut result.content)
        }
        Record::ExtensionUiRequest { title, message, .. } => {
            if let Some(title) = title {
                clean(title);
            }
            if let Some(message) = message {
                clean(message);
            }
        }
        _ => {}
    }
    record
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_is_one_lf_delimited_record() {
        let data = Command::Prompt {
            message: "ข้อความ\nnext".into(),
            images: vec![],
        }
        .encode(32);
        assert_eq!(data.iter().filter(|b| **b == b'\n').count(), 1);
        let decoded: Value = serde_json::from_slice(&data).unwrap();
        assert_eq!(decoded["id"], "32");
        assert_eq!(decoded["message"], "ข้อความ\nnext");
    }

    #[test]
    fn unknown_event_is_ignored() {
        assert!(matches!(
            serde_json::from_str::<Record>(r#"{"type":"future_event"}"#).unwrap(),
            Record::Unknown
        ));
    }

    #[test]
    fn masks_common_keys_and_bearer_tokens() {
        let mut output = "token: Bearer abcdef12345; API_KEY=\"this-is-sensitive\"".to_string();
        clean(&mut output);
        assert!(!output.contains("abcdef12345"));
        assert!(!output.contains("this-is-sensitive"));
    }
}
