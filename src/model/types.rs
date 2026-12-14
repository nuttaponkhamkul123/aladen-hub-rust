use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default)]
pub struct SystemStats {
    pub cpu_usage: f32,
    pub cpu_model: String,
    pub cpu_cores: usize,
    pub total_memory_gb: f64,
    pub used_memory_gb: f64,
    pub memory_usage_pct: f32,
    pub host_name: String,
    pub os_name: String,
    pub uptime_secs: u64,
    pub gpu_usage: Option<f32>,
    pub gpu_model: Option<String>,
    pub gpu_memory_used_gb: Option<f64>,
    pub gpu_memory_total_gb: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct AntigravityTokenStats {
    pub tokens_used: u64,
    pub prompt_tokens: u64,
    pub cache_read_tokens: u64,
    pub completion_tokens: u64,
    pub token_limit: u64,
    pub model_name: String,
    #[allow(dead_code)]
    pub active_sessions: usize,
    #[allow(dead_code)]
    pub is_live: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub id: String,
    pub text: String,
    pub pinned: bool,
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchAction {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub kind: String,
    pub target: String,
    pub built_in: bool,
}

#[derive(Debug, Clone)]
pub struct ListeningPort {
    pub port: u16,
    pub pid: u32,
    pub address: String,
    pub process_name: String,
    pub cmd_line: String,
    pub exe_path: String,
    pub cwd: String,
    pub memory_bytes: u64,
    pub run_time_secs: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentSource {
    Claude,
    Antigravity,
    #[allow(dead_code)]
    OpenCode,
}

impl AgentSource {
    pub fn label(&self) -> &'static str {
        match self {
            AgentSource::Claude => "Claude",
            AgentSource::Antigravity => "Antigravity",
            AgentSource::OpenCode => "OpenCode",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStatus {
    Running,
    NeedsInput,
    Idle,
}

impl AgentStatus {
    pub fn label(&self) -> &'static str {
        match self {
            AgentStatus::Running => "Running",
            AgentStatus::NeedsInput => "Needs Input",
            AgentStatus::Idle => "Idle",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AgentMessage {
    #[allow(dead_code)]
    pub id: String,
    pub is_user: bool,
    pub text: String,
    #[allow(dead_code)]
    pub timestamp_ms: i64,
}

#[derive(Debug, Clone)]
pub struct AgentSession {
    pub id: String,
    pub raw_id: String,
    pub source: AgentSource,
    pub title: String,
    pub project_name: String,
    pub cwd: String,
    pub status: AgentStatus,
    pub detail: String,
    pub model: String,
    pub updated_ms: i64,
    pub file_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BluetoothDeviceInfo {
    #[allow(dead_code)]
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub battery_percent: Option<u8>,
    pub category: String,
}

#[derive(Debug, Clone, Default)]
pub struct BluetoothSnapshot {
    pub radio_enabled: Option<bool>,
    pub devices: Vec<BluetoothDeviceInfo>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct LocalAiRuntime {
    pub runtime: String,
    pub endpoint: String,
    pub models: Vec<String>,
}
