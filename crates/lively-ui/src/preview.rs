//! Core-owned windowed preview lifecycle. This client never joins the worker queue.
use crate::UiError;
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

/// Lines of the tree; the rest is summed up in one line.
const TREE_LINES: usize = 40;

/// Two levels of `folder`, folders first. Empty when it holds a single entry.
/// Runs on the command reader thread.
pub fn project_tree(folder: &Path) -> Vec<String> {
    let list = |folder: &Path| {
        let mut entries: Vec<(bool, String, std::path::PathBuf)> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| {
                let file = !entry.file_type().is_ok_and(|kind| kind.is_dir());
                let name = entry.file_name().to_string_lossy().into_owned();
                (file, name, entry.path())
            })
            .collect();
        entries.sort_by_cached_key(|(file, name, _)| (*file, name.to_lowercase()));
        entries
    };
    let top = list(folder);
    if top.len() < 2 {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for (file, name, path) in top {
        if file {
            lines.push(name);
            continue;
        }
        lines.push(format!("{name}\\"));
        for (file, child, _) in list(&path) {
            lines.push(format!("      {child}{}", if file { "" } else { "\\" }));
        }
    }
    if lines.len() > TREE_LINES {
        let hidden = lines.len() - TREE_LINES;
        lines.truncate(TREE_LINES);
        lines.push(format!("… +{hidden}"));
    }
    lines
}

/// Upstream's limits of the three fields.
pub const LIMITS: [usize; 3] = [100, 100, 5000];

/// `text` cut to `limit` characters.
pub fn limited(text: &str, limit: usize) -> &str {
    text.char_indices()
        .nth(limit)
        .map_or(text, |(end, _)| &text[..end])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub session: String,
    pub folder: String,
    pub title: String,
    pub author: String,
    pub description: String,
    pub website: String,
    pub hwnd: i64,
    pub gif_capture: bool,
    pub source_folder: Option<String>,
    /// What `source_folder` holds, when it is more than the one file.
    pub source_tree: Vec<String>,
}
impl Preview {
    pub fn parse(value: Value) -> Option<Self> {
        let session = value["session"].as_str()?.to_owned();
        let folder = value["folder"].as_str()?.to_owned();
        let hwnd = value["hwnd"].as_i64()?;
        if session.is_empty() || folder.is_empty() || hwnd == 0 {
            return None;
        }
        let text = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
        let source_folder = value["source_folder"].as_str().map(str::to_owned);
        Some(Self {
            source_tree: source_folder
                .as_deref()
                .map_or_else(Vec::new, |folder| project_tree(Path::new(folder))),
            source_folder,
            session,
            folder,
            hwnd,
            title: text("title"),
            author: text("author"),
            description: text("description"),
            website: text("website"),
            gif_capture: value["gif_capture"].as_bool().unwrap_or(false),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closed {
    pub session: String,
    pub success: bool,
    pub error: String,
}
impl Closed {
    pub fn parse(value: Value) -> Option<Self> {
        Some(Self {
            session: value["session"].as_str()?.into(),
            success: value["success"].as_bool()?,
            error: value["error"].as_str().unwrap_or_default().into(),
        })
    }
}

pub struct Decision {
    pub session: String,
    pub accept: bool,
    pub project_confirmed: bool,
    pub title: String,
    pub author: String,
    pub description: String,
    pub website: String,
}
impl Decision {
    pub fn arguments(&self) -> Result<Vec<String>, UiError> {
        if self.session.is_empty()
            || (self.accept
                && (self.title.chars().count() > LIMITS[0]
                    || self.author.chars().count() > LIMITS[1]
                    || self.description.chars().count() > LIMITS[2]))
        {
            return Err(UiError(
                "Title and author are limited to 100 characters; description to 5000".into(),
            ));
        }
        Ok(vec!["library-preview".into(), json!({ "session": self.session, "project_confirmed": self.project_confirmed, "action": if self.accept { "accept" } else { "cancel" }, "title": self.title, "author": self.author, "description": self.description, "website": self.website }).to_string()])
    }
}

/// How long a decision waits for the core's answer before it counts as failed.
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);

/// Fresh transport/runtime: both the long Create/Edit RPC and ordinary queue
/// requests can be in flight. No success is inferred before this RPC answers.
pub fn decide(
    pipe: String,
    decision: Decision,
    callback: impl FnOnce(Result<(), UiError>) + Send + 'static,
) -> Result<(), UiError> {
    let args = decision.arguments()?;
    std::thread::Builder::new()
        .name("lively-ui-preview-decision".into())
        .spawn(move || {
            let result = match lively_ipc::runtime() {
                Ok(runtime) => runtime.block_on(async {
                    let call = async {
                        let channel = lively_ipc::connect(&pipe, Duration::from_secs(3))
                            .await
                            .map_err(|e| UiError(e.to_string()))?;
                        lively_ipc::CommandsClient::new(channel)
                            .automation_command(lively_ipc::commands::AutomationCommandRequest {
                                args,
                            })
                            .await
                            .map_err(|e| UiError(e.message().into()))?;
                        Ok(())
                    };
                    tokio::time::timeout(ANSWER_TIMEOUT, call)
                        .await
                        .unwrap_or_else(|_| {
                            Err(UiError(
                                "Preview decision timed out; the core may still be completing it"
                                    .into(),
                            ))
                        })
                }),
                Err(error) => Err(UiError(error.to_string())),
            };
            callback(result);
        })
        .map(|_| ())
        .map_err(|e| UiError(e.to_string()))
}
