use crate::error::{Error, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// Asks the user whether a side-effecting action may proceed.
pub trait Confirmer: Send + Sync {
    /// `action` is the exact command / path description shown to the user.
    fn confirm(&self, action: &str) -> bool;
}

/// Refuses everything. The default for tools built with `new()`.
#[allow(dead_code)] // safe default behind Tool::new()
pub struct DenyConfirmer;

impl Confirmer for DenyConfirmer {
    fn confirm(&self, _action: &str) -> bool {
        false
    }
}

/// Pre-approves everything (explicit opt-in via `--yes` / `RUSTAICLI_YES`).
pub struct ApproveAll;

impl Confirmer for ApproveAll {
    fn confirm(&self, _action: &str) -> bool {
        true
    }
}

/// Prompts y/N on the terminal; denies when stdin or stderr is not a tty.
pub struct TtyConfirmer;

impl Confirmer for TtyConfirmer {
    fn confirm(&self, action: &str) -> bool {
        use std::io::{BufRead, Write};
        if !atty::is(atty::Stream::Stdin) || !atty::is(atty::Stream::Stderr) {
            return false;
        }
        let mut err = std::io::stderr();
        if write!(
            err,
            "Allow the model to run:\n  {}\nProceed? [y/N] ",
            action
        )
        .is_err()
            || err.flush().is_err()
        {
            return false;
        }
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line).is_err() {
            return false;
        }
        matches!(line.trim(), "y" | "Y" | "yes" | "YES" | "Yes")
    }
}

/// Run the confirmer off the async worker threads; any failure means "no".
pub(crate) async fn ask(confirmer: &Arc<dyn Confirmer>, action: String) -> Result<()> {
    let c = Arc::clone(confirmer);
    let approved = tokio::task::spawn_blocking(move || c.confirm(&action))
        .await
        .unwrap_or(false);
    if approved {
        Ok(())
    } else {
        Err(Error::Tool(
            "action refused: not confirmed by the user (use --yes to pre-approve)".to_string(),
        ))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolArgs {
    pub args: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResponse {
    pub output: String,
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    async fn execute(&self, args: ToolArgs) -> Result<ToolResponse>;
}

pub struct ToolRegistry {
    tools: HashMap<String, Arc<dyn Tool>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self {
            tools: HashMap::new(),
        }
    }

    pub fn register(&mut self, tool: Arc<dyn Tool>) {
        self.tools.insert(tool.name().to_string(), tool);
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.get(name).cloned()
    }

    pub fn validate_args(&self, tool_name: &str, args: &ToolArgs) -> Result<()> {
        match tool_name {
            "file" => {
                let operation = args.args.get("operation").ok_or_else(|| {
                    Error::Tool("file tool requires 'operation' argument".to_string())
                })?;

                args.args
                    .get("path")
                    .ok_or_else(|| Error::Tool("file tool requires 'path' argument".to_string()))?;

                match operation.as_str() {
                    "write" | "append" => {
                        args.args.get("content").ok_or_else(|| {
                            Error::Tool(format!(
                                "file tool {} operation requires 'content' argument",
                                operation
                            ))
                        })?;
                    }
                    "read" | "list" => {}
                    _ => {
                        return Err(Error::Tool(format!(
                            "Unknown file operation: {}",
                            operation
                        )))
                    }
                }
            }
            "directory" => {
                args.args.get("path").ok_or_else(|| {
                    Error::Tool("directory tool requires 'path' argument".to_string())
                })?;
            }
            "shell" => {
                args.args.get("command").ok_or_else(|| {
                    Error::Tool("shell tool requires 'command' argument".to_string())
                })?;
            }
            _ => return Err(Error::Tool(format!("Unknown tool: {}", tool_name))),
        }
        Ok(())
    }

    pub fn list(&self) -> Vec<(String, String)> {
        self.tools
            .iter()
            .map(|(name, tool)| (name.clone(), tool.description().to_string()))
            .collect()
    }
}

// System tools
mod directory;
mod file;
mod shell;

pub use directory::DirectoryTool;
pub use file::FileTool;
pub use shell::ShellTool;
