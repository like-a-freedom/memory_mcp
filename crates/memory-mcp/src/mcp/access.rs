//! Shared operation grants. Compound app commands require action-level checks.
use crate::models::registry::{
    MEMORY_READ_SCOPE, MEMORY_RETRACT_SCOPE, MEMORY_SCOPES, MEMORY_WRITE_SCOPE,
};

pub(crate) fn tool_scope(name: &str) -> Option<&'static str> {
    match name {
        "recall" | "assemble_context" | "explain" => Some(MEMORY_READ_SCOPE),
        "retract" | "invalidate" => Some(MEMORY_RETRACT_SCOPE),
        "remember" | "ingest" | "extract" | "resolve" | "open_app" => Some(MEMORY_WRITE_SCOPE),
        _ => None,
    }
}

pub(crate) struct StdioGrants(Vec<&'static str>);

impl StdioGrants {
    pub(crate) fn from_env() -> Result<Self, crate::MemoryError> {
        let Some(value) = std::env::var_os("MEMORY_MCP_STDIO_GRANTS") else {
            return Ok(Self(MEMORY_SCOPES.to_vec()));
        };
        let invalid = || {
            crate::MemoryError::ConfigInvalid("MEMORY_MCP_STDIO_GRANTS requires comma-separated memory:read, memory:write or memory:retract grants".into())
        };
        let mut granted = Vec::new();
        for grant in value
            .to_str()
            .ok_or_else(invalid)?
            .split(',')
            .map(str::trim)
        {
            let scope = MEMORY_SCOPES
                .iter()
                .copied()
                .find(|&scope| scope == grant)
                .ok_or_else(invalid)?;
            if !granted.contains(&scope) {
                granted.push(scope);
            }
        }
        Ok(Self(granted))
    }

    pub(super) fn permits(&self, name: &str) -> bool {
        match name {
            // The app session combines reads, edits and withdrawal actions.
            "open_app" | "app_command" => self.0.len() == MEMORY_SCOPES.len(),
            _ => tool_scope(name).is_some_and(|scope| self.0.contains(&scope)),
        }
    }
}
