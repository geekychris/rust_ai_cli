use async_trait::async_trait;
use tokio::process::Command;
use crate::error::{Result, Error};
use std::sync::Arc;
use super::{ask, Confirmer, DenyConfirmer, Tool, ToolArgs, ToolResponse};

pub struct ShellTool {
    confirmer: Arc<dyn Confirmer>,
}

impl ShellTool {
    /// Safe default: every command is refused.
    #[allow(dead_code)]
    pub fn new() -> Self {
        Self::with_confirmer(Arc::new(DenyConfirmer))
    }

    pub fn with_confirmer(confirmer: Arc<dyn Confirmer>) -> Self {
        Self { confirmer }
    }
}

#[async_trait]
impl Tool for ShellTool {
    fn name(&self) -> &str {
        "shell"
    }
    
    fn description(&self) -> &str {
        "Execute shell commands"
    }
    
    async fn execute(&self, args: ToolArgs) -> Result<ToolResponse> {
        let command = args.args.get("command")
            .ok_or_else(|| Error::Tool("command argument required".to_string()))?;

        ask(&self.confirmer, format!("shell: {}", command)).await?;

        let shell = if cfg!(target_os = "windows") { "cmd" } else { "sh" };
        let shell_arg = if cfg!(target_os = "windows") { "/C" } else { "-c" };
        
        let output = Command::new(shell)
            .arg(shell_arg)
            .arg(command)
            .output()
            .await?;
            
        let mut response = String::new();
        
        if !output.stdout.is_empty() {
            response.push_str(&String::from_utf8_lossy(&output.stdout));
        }
        
        if !output.stderr.is_empty() {
            if !response.is_empty() {
                response.push_str("\n\n");
            }
            response.push_str("Error output:\n");
            response.push_str(&String::from_utf8_lossy(&output.stderr));
        }
        
        if response.is_empty() {
            response = "Command executed successfully with no output".to_string();
        }
        
        Ok(ToolResponse { output: response })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A default ShellTool (no opt-in, no interactive user) must not run the
    /// model-chosen command without confirmation.
    #[tokio::test]
    async fn shell_tool_refuses_without_confirmation() {
        let marker = std::env::temp_dir().join(format!("rustai1_shell_{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        let mut m = HashMap::new();
        m.insert("command".to_string(), format!("touch {}", marker.display()));

        let res = ShellTool::new().execute(ToolArgs { args: m }).await;
        let ran = marker.exists();
        let _ = std::fs::remove_file(&marker);

        assert!(!ran, "shell command ran without user confirmation");
        assert!(res.is_err(), "unconfirmed command should be refused");
    }
}

#[cfg(test)]
mod confirm_tests {
    use super::*;
    use crate::tools::ApproveAll;
    use std::collections::HashMap;

    #[tokio::test]
    async fn shell_tool_runs_when_confirmed() {
        let mut m = HashMap::new();
        m.insert("command".to_string(), "echo hi".to_string());
        let tool = ShellTool::with_confirmer(Arc::new(ApproveAll));
        let out = tool.execute(ToolArgs { args: m }).await.unwrap();
        assert!(out.output.contains("hi"));
    }
}
