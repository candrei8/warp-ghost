//! In-memory registry of active agents.
//!
//! Mirrors `src/stores/agentStore.ts` from GhostShell: a flat list of agents
//! keyed by id, each carrying a name, provider, status, and the cwd it was
//! launched from. The renderer (or whatever consumer) tracks PTY output
//! separately via the pool — registry only holds metadata.

use std::sync::Arc;

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

use crate::providers::Provider;

/// Opaque agent identifier. UUIDv4 to avoid collisions across hot restarts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AgentId(pub String);

impl AgentId {
    pub fn new() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for AgentId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentStatus {
    Idle,
    Working,
    Offline,
    Exited,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentInfo {
    pub id: AgentId,
    pub name: String,
    pub provider: Provider,
    pub cwd: String,
    pub status: AgentStatus,
    pub created_at_ms: u128,
    /// Free-form label (e.g. a template name like "Frontend Dev").
    pub template_id: Option<String>,
}

/// Thread-safe registry. Cheap to clone (`Arc` inside).
#[derive(Debug, Clone, Default)]
pub struct AgentRegistry {
    inner: Arc<RwLock<Vec<AgentInfo>>>,
}

impl AgentRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&self, info: AgentInfo) {
        self.inner.write().push(info);
    }

    pub fn remove(&self, id: &AgentId) -> bool {
        let mut guard = self.inner.write();
        if let Some(idx) = guard.iter().position(|a| &a.id == id) {
            guard.swap_remove(idx);
            true
        } else {
            false
        }
    }

    pub fn get(&self, id: &AgentId) -> Option<AgentInfo> {
        self.inner.read().iter().find(|a| &a.id == id).cloned()
    }

    pub fn list(&self) -> Vec<AgentInfo> {
        self.inner.read().clone()
    }

    pub fn set_status(&self, id: &AgentId, status: AgentStatus) -> bool {
        let mut guard = self.inner.write();
        if let Some(agent) = guard.iter_mut().find(|a| &a.id == id) {
            agent.status = status;
            true
        } else {
            false
        }
    }

    pub fn len(&self) -> usize {
        self.inner.read().len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.read().is_empty()
    }
}

fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

impl AgentInfo {
    pub fn new(name: String, provider: Provider, cwd: String) -> Self {
        Self {
            id: AgentId::new(),
            name,
            provider,
            cwd,
            status: AgentStatus::Idle,
            created_at_ms: now_ms(),
            template_id: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_add_get_remove_roundtrip() {
        let reg = AgentRegistry::new();
        let info = AgentInfo::new("backend".into(), Provider::Claude, ".".into());
        let id = info.id.clone();
        reg.add(info);

        assert_eq!(reg.len(), 1);
        assert!(reg.get(&id).is_some());
        assert!(reg.set_status(&id, AgentStatus::Working));
        assert_eq!(reg.get(&id).unwrap().status, AgentStatus::Working);
        assert!(reg.remove(&id));
        assert!(reg.is_empty());
    }
}
