use super::{ask, Confirmer, DenyConfirmer, Tool, ToolArgs, ToolResponse};
use crate::error::{Error, Result};
use async_trait::async_trait;
use std::sync::Arc;
use tokio::fs;
use tokio::io::AsyncWriteExt;

pub struct FileTool {
    confirmer: Arc<dyn Confirmer>,
}

impl FileTool {
    /// Safe default: writes and appends are refused.
    #[allow(dead_code)]
    pub fn new() -> Self {
        Self::with_confirmer(Arc::new(DenyConfirmer))
    }

    pub fn with_confirmer(confirmer: Arc<dyn Confirmer>) -> Self {
        Self { confirmer }
    }
}

#[async_trait]
impl Tool for FileTool {
    fn name(&self) -> &str {
        "file"
    }

    fn description(&self) -> &str {
        "Read, write, append, or list directory entries"
    }

    async fn execute(&self, args: ToolArgs) -> Result<ToolResponse> {
        let operation = args
            .args
            .get("operation")
            .ok_or_else(|| Error::Tool("operation argument required".to_string()))?;

        match operation.as_str() {
            "read" => {
                let path = args
                    .args
                    .get("path")
                    .ok_or_else(|| Error::Tool("path argument required".to_string()))?;
                let content = fs::read_to_string(path).await?;
                Ok(ToolResponse { output: content })
            }

            "write" => {
                let path = args
                    .args
                    .get("path")
                    .ok_or_else(|| Error::Tool("path argument required".to_string()))?;
                let content = args.args.get("content").ok_or_else(|| {
                    Error::Tool("content argument required for write".to_string())
                })?;

                ask(&self.confirmer, format!("write file: {}", path)).await?;
                let mut file = fs::File::create(path).await?;
                file.write_all(content.as_bytes()).await?;
                file.flush().await?;

                Ok(ToolResponse {
                    output: format!("File written: {}", path),
                })
            }

            "append" => {
                let path = args
                    .args
                    .get("path")
                    .ok_or_else(|| Error::Tool("path argument required".to_string()))?;
                let content = args.args.get("content").ok_or_else(|| {
                    Error::Tool("content argument required for append".to_string())
                })?;

                ask(&self.confirmer, format!("append to file: {}", path)).await?;
                let mut file = fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(path)
                    .await?;

                file.write_all(content.as_bytes()).await?;
                file.flush().await?;

                Ok(ToolResponse {
                    output: format!("Content appended to: {}", path),
                })
            }

            "list" => {
                let path = args.args.get("path").map(|s| s.as_str()).unwrap_or(".");
                let mut entries = fs::read_dir(path).await?;
                let mut names: Vec<String> = Vec::new();
                while let Some(entry) = entries.next_entry().await? {
                    let file_name = entry.file_name();
                    names.push(file_name.to_string_lossy().into_owned());
                }
                names.sort();
                Ok(ToolResponse {
                    output: names.join("\n"),
                })
            }

            _ => Err(Error::Tool(format!("Unknown operation: {}", operation))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::ApproveAll;
    use std::collections::HashMap;

    fn args(op: &str, path: &std::path::Path) -> ToolArgs {
        let mut m = HashMap::new();
        m.insert("operation".to_string(), op.to_string());
        m.insert("path".to_string(), path.display().to_string());
        m.insert("content".to_string(), "x".to_string());
        ToolArgs { args: m }
    }

    #[tokio::test]
    async fn file_write_and_append_refused_by_default() {
        for op in ["write", "append"] {
            let p =
                std::env::temp_dir().join(format!("rustai1_file_{}_{}", op, std::process::id()));
            let _ = std::fs::remove_file(&p);
            let res = FileTool::new().execute(args(op, &p)).await;
            let created = p.exists();
            let _ = std::fs::remove_file(&p);
            assert!(res.is_err(), "{op} should be refused");
            assert!(!created, "{op} created a file without confirmation");
        }
    }

    #[tokio::test]
    async fn file_write_allowed_when_confirmed() {
        let p = std::env::temp_dir().join(format!("rustai1_file_ok_{}", std::process::id()));
        let tool = FileTool::with_confirmer(Arc::new(ApproveAll));
        tool.execute(args("write", &p)).await.unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "x");
        let _ = std::fs::remove_file(&p);
    }
}
