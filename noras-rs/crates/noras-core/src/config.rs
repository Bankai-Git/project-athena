//! Settings from the environment (noras-core/.env), with the Python defaults.
pub fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

/// os.getenv(name, "").strip()
pub fn env_trim(name: &str) -> String {
    env(name, "").trim().to_string()
}

/// "1", "true" or "yes" (case-insensitive), default false.
pub fn truthy(name: &str) -> bool {
    matches!(env(name, "false").trim().to_lowercase().as_str(), "1" | "true" | "yes")
}

/// Like truthy() but with an explicit default ("true" for DAILY_REPORT_ENABLED).
pub fn truthy_or(name: &str, default: &str) -> bool {
    matches!(env(name, default).trim().to_lowercase().as_str(), "1" | "true" | "yes")
}

pub fn env_f64(name: &str, default: f64) -> f64 {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

pub fn env_i64(name: &str, default: i64) -> i64 {
    std::env::var(name).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

pub fn tz_name() -> String {
    let t = env_trim("ZABBIX_TIMEZONE");
    if t.is_empty() { "Asia/Bangkok".into() } else { t }
}

pub fn tz() -> chrono_tz::Tz {
    tz_name().parse().unwrap_or(chrono_tz::Asia::Bangkok)
}

pub fn external_ai_on() -> bool {
    truthy("EXTERNAL_AI_ENABLED") && !env_trim("EXTERNAL_AI_API_KEY").is_empty()
}

pub fn zabbix_api_url() -> String {
    env("ZABBIX_API_URL", "http://zabbix-web:8080/api_jsonrpc.php")
}

pub fn hermes_tools_url() -> String {
    env("HERMES_TOOLS_URL", "http://hermes-tools:8650")
}

pub fn zabbix_server() -> (String, u16) {
    (env("ZABBIX_SERVER_HOST", "zabbix-server"), env_i64("ZABBIX_SERVER_PORT", 10051) as u16)
}
