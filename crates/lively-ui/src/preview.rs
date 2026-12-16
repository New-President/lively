//! Core-owned windowed preview lifecycle. This client never joins the worker queue.
use crate::UiError;
use serde_json::{Value, json};
use std::time::Duration;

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
        Some(Self {
            source_folder: value["source_folder"].as_str().map(str::to_owned),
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
                && (self.title.chars().count() > 100
                    || self.author.chars().count() > 100
                    || self.description.chars().count() > 5000))
        {
            return Err(UiError(
                "Title and author are limited to 100 characters; description to 5000".into(),
            ));
        }
        Ok(vec!["library-preview".into(), json!({ "session": self.session, "project_confirmed": self.project_confirmed, "action": if self.accept { "accept" } else { "cancel" }, "title": self.title, "author": self.author, "description": self.description, "website": self.website }).to_string()])
    }
}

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
                    tokio::time::timeout(Duration::from_secs(10), call)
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
