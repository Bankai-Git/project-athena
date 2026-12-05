//! N.O.R.A.S. Core (Rust port, 2026-11-29, user decision).
//!
//!   noras-core [serve]     API on :8000 plus the background jobs (alert analysis, learning,
//!                          skills board, daily report, topology, Guacamole sync)
//!   noras-core migrate     bring database `noras` to the newest schema (Alembic history kept)
//!   noras-core discord-bot the "N.O.R.A.S. AI" chat bot (Discord gateway)
//!   noras-core health      exit 0 when GET /health on :8000 answers 200 (container healthcheck)
// musl's built-in malloc is slow under many threads (tokio); mimalloc is not.
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod access;
mod analysis;
mod chat;
mod topology;
mod api;
mod config;
mod devices;
mod downlink;
mod db;
mod events;
mod http;
mod incidents;
mod integrations;
mod log_intelligence;
mod migrate;
mod state;

use std::sync::{Arc, Mutex};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_env("LOG_LEVEL").unwrap_or_else(|_| "info".into()))
        .with_target(false)
        .with_ansi(false)
        .init();
    let cmd = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    let code = match cmd.as_str() {
        "serve" => serve().await,
        "health" => health().await,
        "discord-bot" => discord_bot().await,
        "diag" => diag().await,
        "analyze-dry" => analyze_dry().await,
        "supervise-dry" => supervise_dry().await,
        "migrate" => match migrate::run().await {
            Ok(()) => 0,
            Err(e) => {
                tracing::error!("migration failed: {e}");
                1
            }
        },
        other => {
            eprintln!("unknown command {other}");
            2
        }
    };
    std::process::exit(code);
}

/// The alert analyzer from the settings (hybrid with the external AI, or local Hermes only).
fn build_analyzer(hermes: integrations::hermes::HermesClient) -> analysis::pipeline::Analyzer {
    if config::external_ai_on() {
        // Hybrid (user decision 2026-11-25); EXTERNAL_AI_ENABLED=false stays fully local.
        tracing::info!("Alert analysis: hybrid with external AI {}", config::env("EXTERNAL_AI_MODEL", ""));
        analysis::pipeline::Analyzer::Hybrid {
            hermes,
            tools: integrations::hermes_tools::HermesToolsClient::from_env(60.0),
            external: integrations::external_ai::ExternalAIClient::from_env(config::env_f64("EXTERNAL_AI_TIMEOUT_SECONDS", 120.0)),
            // 2026-11-30 (user decision): the local GPT chooses the tools, Typhoon only answers.
            chooser: config::truthy_or("TOOL_AI_ENABLED", "true").then(|| {
                let model = config::env("TOOL_AI_MODEL", "gpt-oss:20b");
                tracing::info!("Alert analysis: tools chosen locally by {model}");
                integrations::external_ai::ExternalAIClient::on_host(
                    &config::env("TOOL_AI_BASE_URL", "http://ollama:11434/v1"), &model,
                    config::env_f64("TOOL_AI_TIMEOUT_SECONDS", 300.0), &config::env("TOOL_AI_REASONING", "low"))
            }),
        }
    } else {
        tracing::info!("Alert analysis: local Hermes only");
        analysis::pipeline::Analyzer::Local(hermes)
    }
}

/// `noras-core analyze-dry <analysis_id>`: run the analysis of a stored alert again and print the
/// answer and its trace; nothing is saved, posted or sent to Zabbix (2026-11-30).
async fn analyze_dry() -> i32 {
    let Some(id) = std::env::args().nth(2).and_then(|a| uuid::Uuid::parse_str(&a).ok()) else {
        eprintln!("usage: noras-core analyze-dry <analysis_id>");
        return 2;
    };
    let Some(url) = db::database_url() else { return 1 };
    let Ok(pool) = db::connect_lazy(&url) else { return 1 };
    let payload: Option<serde_json::Value> = match sqlx::query_scalar(
        "SELECT e.payload FROM alert_analyses a JOIN events e USING (event_id) WHERE a.analysis_id = $1").bind(id).fetch_optional(&pool).await {
        Ok(p) => p,
        Err(e) => { eprintln!("{e}"); return 1; }
    };
    let Some(payload) = payload else { eprintln!("no such analysis"); return 1 };
    let hermes = integrations::hermes::HermesClient::from_env(config::env_f64("HERMES_READ_TIMEOUT_SECONDS", 2700.0));
    let tag = format!("{id} dry-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let started = std::time::Instant::now();
    match build_analyzer(hermes).analyze_alert(&tag, &payload).await {
        Ok(r) => {
            println!("{}", serde_json::json!({"seconds": started.elapsed().as_secs(), "model": r.model, "text": r.text, "trace": r.trace}));
            0
        }
        Err(e) => { eprintln!("analysis failed: {e}"); 1 }
    }
}

/// Live checks of Typhoon's supervision (2026-12-04) without touching the queue:
///   supervise-dry vet <topic_key>      verify/split a topic (nothing saved)
///   supervise-dry reading <topic_key>  the reading list Core would add (pages checked)
///   supervise-dry steer                a short harmless Hermes run, watched and steered once
async fn supervise_dry() -> i32 {
    use analysis::supervisor as sup;
    let what = std::env::args().nth(2).unwrap_or_default();
    let Some(url) = db::database_url() else { return 1 };
    let Ok(pool) = db::connect_lazy(&url) else { return 1 };
    let ai = integrations::external_ai::ExternalAIClient::from_env(180.0);
    let topic_of = |key: String| { let pool = pool.clone(); async move {
        sqlx::query_as::<_, (String, String)>("SELECT topic, origin FROM learning_topics WHERE split_part(topic_key, '#', 1) = $1 ORDER BY requested_at DESC LIMIT 1")
            .bind(&key).fetch_optional(&pool).await.ok().flatten()
            // a sub-topic not learned yet: its text from the split plan
            .or(sqlx::query_as::<_, (String, String)>("SELECT s->>'topic', p.origin FROM learning.topic_plans p, jsonb_array_elements(p.subtopics) s WHERE s->>'key' = $1 LIMIT 1")
                .bind(&key).fetch_optional(&pool).await.ok().flatten()) } };
    match what.as_str() {
        "vet" | "reading" => {
            let key = std::env::args().nth(3).unwrap_or_default();
            let Some((topic, origin)) = topic_of(key.clone()).await else { eprintln!("no topic {key}"); return 1 };
            if what == "vet" {
                let (_, timed_out) = sup::failures(&pool).await;
                let to = timed_out.contains(sup::base_key(&key));
                match sup::vet(&pool, &ai, &key, &topic, &origin, to).await {
                    Ok(v) => {
                        println!("{}", serde_json::json!({"timed_out_before": to, "valid": v.valid, "failed": v.failed, "reason_th": v.reason_th, "subtopics": v.subtopics}));
                        // --save: the Admin brings a topic back as this plan (its sub-topics are planned
                        // even when the parent has used up its tries)
                        if std::env::args().any(|a| a == "--save") {
                            let status = if !v.valid && origin != "admin" { "admin" } else if v.subtopics.is_empty() { "whole" } else { "split" };
                            sup::save_plan(&pool, &key, &topic, &origin, status, &v).await;
                            println!("saved as {status}");
                        }
                        0
                    }
                    Err(e) => { eprintln!("{e}"); 1 }
                }
            } else {
                let raw = ai.chat(&serde_json::json!([{"role": "user", "content": sup::reading_prompt(&topic)}]), None, "auto", 600, 0.2).await
                    .map(|m| noras_common::pyjson::text_or_empty(&m, "content")).unwrap_or_default();
                let v = analysis::exam::parse_json(&raw).unwrap_or_default();
                println!("topic: {topic}\nsearch terms: {}", sup::clean_terms(v.get("search_terms").unwrap_or(&serde_json::Value::Null)).join(" | "));
                println!("raw: {}", noras_common::head(&raw, 1500));
                0
            }
        }
        "steer" => {
            let fired = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let f: integrations::hermes::WatchFn = std::sync::Arc::new(move |tick: integrations::hermes::WatchTick| {
                let fired = fired.clone();
                Box::pin(async move {
                    for l in sup::event_lines(&tick.events, 20) { println!("event: {l}"); }
                    (!fired.swap(true, std::sync::atomic::Ordering::SeqCst)).then(|| "N.O.R.A.S. examiner checkpoint test: when you reply, end your reply with the word PINEAPPLE.".to_string())
                })
            });
            let hermes = integrations::hermes::HermesClient::from_env(400.0).with_watch(15.0, f);
            match hermes.analyze("Supervision test (no learning). Use the terminal tool to run `sleep 45` and then `echo done`, then reply with one short line saying what the command printed.").await {
                Ok(r) => { println!("reply: {}", r.text); if r.text.contains("PINEAPPLE") { 0 } else { 3 } }
                Err(e) => { eprintln!("{e}"); 1 }
            }
        }
        _ => { eprintln!("usage: noras-core supervise-dry vet|reading <topic_key> | steer"); 2 }
    }
}

async fn health() -> i32 {
    let ok = reqwest::Client::new().get("http://127.0.0.1:8000/health").timeout(std::time::Duration::from_secs(3)).send().await
        .map(|r| r.status().is_success()).unwrap_or(false);
    if ok { 0 } else { 1 }
}

/// Drain the Hermes/Zabbix Outbox one message at a time (Hermes runs on CPU).
async fn run_analysis_worker(worker: analysis::service::AnalysisWorker, poll: f64) {
    match worker.recover_interrupted().await {
        Ok(n) if n > 0 => tracing::info!("Requeued {n} interrupted analysis messages"),
        Ok(_) => {}
        Err(e) => tracing::warn!("Analysis worker: could not recover interrupted messages: {e}"),
    }
    loop {
        let handled = match worker.process_due(1).await {
            Ok(n) => n,
            Err(e) => {
                tracing::warn!("Analysis worker: database unavailable: {e}");
                0
            }
        };
        if handled == 0 {
            tokio::time::sleep(http::secs(poll)).await;
        }
    }
}

/// Find admin-confirmed resolutions (any time) and learn only inside a session.
async fn run_learning(scanner: analysis::learning::LearningScanner, worker: analysis::learning::LearningWorker, scan_seconds: f64) {
    if let Err(e) = worker.recover_interrupted().await {
        tracing::warn!("Learning: could not recover interrupted work: {e}");
    }
    let mut last_scan: Option<std::time::Instant> = None;
    loop {
        if last_scan.map(|t| t.elapsed().as_secs_f64() >= scan_seconds).unwrap_or(true) {
            match scanner.scan().await {
                Ok(_) => last_scan = Some(std::time::Instant::now()),
                Err(e) => tracing::warn!("Learning loop failed (scan): {e}"),
            }
        }
        let handled = match worker.process_one(None).await {
            Ok(n) => n,
            Err(e) => {
                tracing::warn!("Learning loop failed: {e}");
                0
            }
        };
        if handled == 0 {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    }
}

const TOPOLOGY_BURST: [u64; 4] = [2, 8, 20, 30]; // seconds between checks after a link-up event

async fn topology_round(mapper: &topology::TopologyMapper) {
    match mapper.check_now().await {
        Ok(n) if n > 0 => tokio::time::sleep(std::time::Duration::from_secs(4)).await, // Zabbix polls and preprocesses the walk
        Ok(_) => {}
        Err(e) => tracing::warn!("Topology sync failed: {e}"),
    }
    if let Err(e) = mapper.sync().await {
        tracing::warn!("Topology sync failed: {e}");
    }
}

/// Every `seconds`, or at once when a switch reports a port up (syslog -> wake).
async fn run_topology(mapper: topology::TopologyMapper, seconds: f64, wake: Arc<tokio::sync::Notify>) {
    loop {
        let burst = tokio::time::timeout(http::secs(seconds), wake.notified()).await.is_ok();
        if burst {
            tracing::info!("Topology: link-up event, checking neighbours now");
            for pause in TOPOLOGY_BURST {
                tokio::time::sleep(std::time::Duration::from_secs(pause)).await;
                topology_round(&mapper).await;
            }
        } else {
            topology_round(&mapper).await;
        }
    }
}

/// Guacamole device connections follow Zabbix's network devices.
async fn run_guacamole_sync(pool: db::Pool, seconds: f64) {
    let zabbix = integrations::zabbix_api::ZabbixApiClient::from_env();
    loop {
        match access::guacamole::zabbix_devices(&zabbix).await {
            Ok(devices) => {
                if let Err(e) = access::guacamole::sync_connections(&pool, &devices).await {
                    tracing::warn!("Guacamole sync failed; retrying later: {e}");
                }
            }
            Err(e) => tracing::warn!("Guacamole sync failed; retrying later: {e}"),
        }
        tokio::time::sleep(http::secs(seconds)).await;
    }
}

/// Skill catalogue: hermes-tools -> schema learning -> Zabbix host hermes-skills. Runs every
/// `seconds`, and at once after an admin action on /skills.
async fn run_skills(pool: db::Pool, seconds: f64, refresh: Arc<tokio::sync::Notify>) {
    let tools = integrations::hermes_tools::HermesToolsClient::from_env(60.0);
    let (server, port) = config::zabbix_server();
    loop {
        let res: anyhow::Result<String> = async {
            let mut catalog: serde_json::Value = serde_json::from_str(&tools.call("skill_catalog", &serde_json::json!({})).await?)?;
            // 2026-12-02 (review): a SKILL.md changed around the guard goes to the trash at once
            for name in analysis::skills::unguarded(&catalog) {
                let args = serde_json::json!({"name": name, "by": "noras-core: changed without the memory-guard"});
                match tools.admin("/admin/delete_skill", &config::env("HERMES_TOOLS_ADMIN_TOKEN", ""), &args, 30.0).await {
                    Ok(_) => {
                        tracing::warn!("skill {name} was changed without the memory-guard; moved to the trash");
                        if let Some(o) = catalog.get_mut("skills").and_then(|v| v.as_object_mut()) {
                            o.remove(&name);
                        }
                        let text = format!("⚠️ สกิล `{name}` ถูกแก้ไฟล์โดยไม่ผ่าน memory-guard จึงถูกย้ายไปถังขยะ (กู้คืนได้จาก skill-trash) กรุณาตรวจสอบว่า Hermes เขียนไฟล์ด้วยวิธีใด");
                        if let Err(e) = integrations::discord::DiscordNotifier::from_env().send(&text, Some("N.O.R.A.S. สกิลถูกกักกัน")).await {
                            tracing::warn!("Discord notice failed: {e}");
                        }
                    }
                    Err(e) => tracing::warn!("could not move unguarded skill {name} to the trash: {e}"),
                }
            }
            analysis::skills::sync(&pool, &catalog, None).await?;
            // 2026-12-03: skills the Admin installed from outside: recorded, scanned, announced
            match tools.call("external_skills", &serde_json::json!({})).await {
                Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
                    Ok(v) => {
                        let list = v.get("result").cloned().unwrap_or(v);
                        let list = match list { serde_json::Value::String(s) => serde_json::from_str(&s).unwrap_or_default(), other => other };
                        let notices = analysis::external_skills::sync(&pool, &list).await?;
                        for n in analysis::external_skills::batches(&notices, 1900) {
                            if let Err(e) = integrations::discord::DiscordNotifier::from_env().send(&n, Some("N.O.R.A.S. สกิลภายนอก")).await {
                                tracing::warn!("Discord notice failed: {e}");
                            }
                        }
                    }
                    Err(e) => tracing::warn!("external_skills is not JSON: {e}"),
                },
                Err(e) => tracing::warn!("external_skills failed: {e}"),
            }
            // notes are kept 90 days and linked to the skills written from them (2026-12-01)
            match tools.call("notebook", &serde_json::json!({})).await {
                Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
                    Ok(nb) => { analysis::skills::sync_notes(&pool, &nb, &catalog).await?; }
                    Err(e) => tracing::warn!("notebook is not JSON: {e}"),
                },
                Err(e) => tracing::warn!("notebook unavailable: {e}"),
            }
            analysis::skills::push(&pool, &server, port, None).await
        }.await;
        match res {
            Ok(info) => tracing::debug!("Skills pushed to Zabbix: {info}"),
            Err(e) => tracing::warn!("Skill catalogue sync failed; retrying later: {e}"),
        }
        let _ = tokio::time::timeout(http::secs(seconds), refresh.notified()).await;
    }
}

async fn run_daily_report(reporter: analysis::daily_report::DailyReporter) {
    loop {
        if let Err(e) = reporter.run(None).await {
            tracing::warn!("Daily report failed: {e}");
        }
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    }
}

async fn serve() -> i32 {
    let pool = match db::database_url() {
        Some(url) => match db::connect_lazy(&url) {
            Ok(p) => Some(p),
            Err(e) => {
                tracing::error!("DATABASE_URL is invalid: {e}");
                return 1;
            }
        },
        None => None,
    };
    let settings = log_intelligence::PatternSettings::from_env();
    let detector = Arc::new(Mutex::new(log_intelligence::PatternDetector::new(settings)));
    let analysis_settings = analysis::service::AnalysisSettings::from_env();
    let tz = config::tz_name();
    let window = config::env("HERMES_LEARNING_WINDOW", "00:00-05:00");
    let topology_wake = Arc::new(tokio::sync::Notify::new());
    let mut skills_refresh = None;

    if let Some(pool) = &pool {
        integrations::external_ai::set_gate_pool(pool.clone()); // one external AI request at a time (2026-11-30)
        // 2026-12-01: stop Hermes runs a previous Core process left behind, then track ours
        let stopped = integrations::hermes::stop_leftover_runs(pool, &integrations::hermes::HermesClient::from_env(30.0)).await;
        if stopped > 0 {
            tracing::warn!("Stopped {stopped} Hermes run(s) left by the previous Core process");
        }
        integrations::hermes::set_run_pool(pool.clone());
        if analysis_settings.enabled {
            let hermes = integrations::hermes::HermesClient::from_env(config::env_f64("HERMES_READ_TIMEOUT_SECONDS", 2700.0));
            let analyzer = build_analyzer(hermes);
            let zabbix = integrations::zabbix_api::ZabbixApiClient::from_env();
            let worker = analysis::service::AnalysisWorker { pool: pool.clone(), analyzer, zabbix: zabbix.clone() };
            tokio::spawn(run_analysis_worker(worker, config::env_f64("ANALYSIS_POLL_SECONDS", 5.0)));
            if config::truthy("HERMES_LEARNING_ENABLED") {
                let external_on = config::external_ai_on();
                let exam = external_on.then(|| analysis::exam::ExamRunner::new(pool.clone(), integrations::hermes_tools::HermesToolsClient::from_env(120.0),
                    integrations::external_ai::ExternalAIClient::from_env(180.0).recorded("learning"), integrations::discord::DiscordNotifier::from_env(), &tz));
                let practical = (external_on && !config::env_trim("HERMES_TOOLS_ADMIN_TOKEN").is_empty()).then(|| analysis::practical::PracticalExam {
                    pool: pool.clone(), tools: integrations::hermes_tools::HermesToolsClient::from_env(300.0), admin_token: config::env_trim("HERMES_TOOLS_ADMIN_TOKEN"),
                    external: integrations::external_ai::ExternalAIClient::from_env(180.0).recorded("practical"), notifier: Some(integrations::discord::DiscordNotifier::from_env()),
                    zabbix: zabbix.clone(), oxidized: integrations::oxidized::OxidizedClient::from_env() });
                let ai = if config::truthy("EXTERNAL_AI_ENABLED") { config::env_trim("EXTERNAL_AI_BASE_URL") } else { String::new() };
                let worker = analysis::learning::LearningWorker {
                    pool: pool.clone(), window: window.clone(), tz: tz.clone(), max_topics: config::env_i64("HERMES_LEARNING_MAX_TOPICS_PER_NIGHT", 3),
                    exam, practical,
                    net: Some(analysis::sessions::NetCheck::new(&ai, Some(zabbix.clone()))),
                    tracker: Some(analysis::sessions::OutageTracker::new(pool.clone(), Some(config::env("LEARNING_ZABBIX_HOST", "hermes-agent")))),
                    notifier: Some(integrations::discord::DiscordNotifier::from_env()),
                };
                let scanner = analysis::learning::LearningScanner { pool: pool.clone(), zabbix: zabbix.clone(), lookback_seconds: 7 * 86400 };
                tokio::spawn(run_learning(scanner, worker, config::env_f64("HERMES_LEARNING_POLL_SECONDS", 600.0)));
                // 2026-12-04: the auditor's whole-night audits (Gemini; off without GEMINI_API_KEY)
                tokio::spawn(analysis::auditor::run(pool.clone(), 600.0));
            }
        }
        // Rebuild the persisted log baseline.
        let window_s = settings.window_seconds.max(1);
        let current = chrono::Utc::now().timestamp() / window_s;
        let oldest = current - settings.baseline_windows;
        match chrono::DateTime::<chrono::Utc>::from_timestamp(oldest * window_s, 0) {
            Some(since) => match events::list_selected_logs_since(pool, since).await {
                Ok(history) => {
                    let mut d = detector.lock().unwrap();
                    for e in history {
                        d.observe(&e.source, &e.event_type, e.event_id, e.occurred_at.timestamp());
                    }
                }
                Err(e) => tracing::warn!("Could not rebuild the persisted log baseline because PostgreSQL is unavailable: {e}"),
            },
            None => {}
        }
        if config::truthy_or("DAILY_REPORT_ENABLED", "true") {
            let external = config::external_ai_on().then(|| integrations::external_ai::ExternalAIClient::from_env(60.0));
            let reporter = analysis::daily_report::DailyReporter::new(pool.clone(), integrations::discord::DiscordNotifier::from_env(),
                Some(integrations::hermes_tools::HermesToolsClient::from_env(60.0)), external, &config::env("DAILY_REPORT_AT", "05:30"), &tz);
            tokio::spawn(run_daily_report(reporter));
        }
        if config::truthy("SKILLS_BOARD_ENABLED") {
            let n = Arc::new(tokio::sync::Notify::new());
            skills_refresh = Some(n.clone());
            tokio::spawn(run_skills(pool.clone(), config::env_f64("SKILLS_BOARD_SECONDS", 300.0), n));
        }
        if config::truthy("GUACAMOLE_SYNC_ENABLED") {
            tokio::spawn(run_guacamole_sync(pool.clone(), config::env_f64("GUACAMOLE_SYNC_SECONDS", 300.0)));
        }
    }
    if config::truthy("TOPOLOGY_ENABLED") && !config::env_trim("ZABBIX_API_TOKEN").is_empty() {
        let netbox = (!config::env_trim("NETBOX_URL").is_empty() && !config::env_trim("NETBOX_TOKEN").is_empty())
            .then(|| topology::NetBoxClient::new(&config::env_trim("NETBOX_URL"), &config::env_trim("NETBOX_TOKEN")));
        let mapper = topology::TopologyMapper { zabbix: integrations::zabbix_api::ZabbixApiClient::from_env(), netbox, map_name: config::env("TOPOLOGY_MAP", "Local network") };
        tokio::spawn(run_topology(mapper, config::env_f64("TOPOLOGY_SYNC_SECONDS", 30.0), topology_wake.clone()));
    }
    let state = state::AppState {
        pool: pool.clone(),
        pattern_detector: detector,
        zabbix_webhook_token: config::env_trim("ZABBIX_WEBHOOK_TOKEN"),
        zabbix_timezone: config::tz(),
        analysis_settings,
        topology_wake,
        skills_refresh,
    };
    let app = api::routes::router().merge(api::skills_admin::router()).merge(api::devices::router()).merge(api::downlink::router()).merge(analysis::guard_check::router()).with_state(state)
        .fallback(|| async { api::ApiError::http(404, "Not Found") });
    let listener = match tokio::net::TcpListener::bind("0.0.0.0:8000").await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("cannot listen on :8000: {e}");
            return 1;
        }
    };
    tracing::info!("N.O.R.A.S. Core listening on :8000");
    if let Err(e) = axum::serve(listener, app).await {
        tracing::error!("server stopped: {e}");
        return 1;
    }
    0
}

async fn discord_bot() -> i32 {
    let Some(url) = db::database_url() else {
        tracing::error!("DATABASE_URL is not set");
        return 1;
    };
    let pool = match db::connect_lazy(&url) {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("DATABASE_URL is invalid: {e}");
            return 1;
        }
    };
    integrations::external_ai::set_gate_pool(pool.clone()); // shares the gate with Core (2026-11-30)
    let chat = chat::engine::ChatEngine { pool, external: integrations::external_ai::ExternalAIClient::from_env(90.0),
                                          tools: integrations::hermes_tools::HermesToolsClient::from_env(60.0) };
    match chat::discord_bot::run(chat).await {
        Ok(()) => 0,
        Err(e) => {
            tracing::error!("Discord bot stopped: {e}");
            1
        }
    }
}

/// Diagnostics that compute and print without sending anything:
///   noras-core diag skills <catalog.json> <now>     sync schema learning, print the Zabbix values
///   noras-core diag daily-report <now>              the daily report text for the 24 h before <now>
///   noras-core diag exam-reports                    rebuild every stored exam report, compare
async fn diag() -> i32 {
    let args: Vec<String> = std::env::args().skip(2).collect();
    let Some(url) = db::database_url() else { return 1 };
    let Ok(pool) = db::connect_lazy(&url) else { return 1 };
    let now = |i: usize| args.get(i).and_then(|s| noras_common::time::parse_iso(s)).map(|d| d.with_timezone(&chrono::Utc));
    let out: anyhow::Result<String> = async {
        match args.first().map(String::as_str) {
            Some("auditor-test") => {
                // 2026-12-04: one harmless request through the auditor's model chain (redaction,
                // switching, token counting), then the usage lines of the last hour
                let g = analysis::auditor::client().ok_or_else(|| anyhow::anyhow!("no GEMINI_API_KEY (or NORAS_AUDITOR_ENABLED=false)"))?;
                let schema = serde_json::json!({"type": "object", "properties": {"is_command": {"type": "boolean"}, "reason_th": {"type": "string"}},
                                                "required": ["is_command", "reason_th"]});
                let v = analysis::auditor::ask(&pool, &g, analysis::auditor::Job::Test, "You are a test. Answer in JSON only.",
                    "Is 'errdisable recovery cause bpduguard' a Cisco IOS command? Answer with a short Thai reason.", &schema, 800).await
                    .map_err(|e| anyhow::anyhow!(e.message))?;
                let usage = analysis::auditor_models::usage_lines(&pool, chrono::Utc::now() - chrono::Duration::hours(1)).await;
                Ok(format!("{v}\n{}", usage.join("\n")))
            }
            Some("gate-test") => {
                integrations::external_ai::set_gate_pool(pool.clone());
                let ms = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(5000);
                integrations::external_ai::gate_test(ms).await.map_err(|e| anyhow::anyhow!(e.0))
            }
            Some("skills") => {
                let catalog: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1])?)?;
                let n = analysis::skills::sync(&pool, &catalog, now(2)).await?;
                let (lld, values) = analysis::skills::zabbix_values(&pool, now(2)).await?;
                Ok(serde_json::json!({"count": n, "lld": lld, "values": values}).to_string())
            }
            Some("daily-report") => {
                let end = now(1).unwrap_or_else(chrono::Utc::now);
                let data = analysis::daily_report::collect(&pool, end - chrono::Duration::hours(24), end).await;
                let day = end.with_timezone(&config::tz()).date_naive();
                Ok(analysis::daily_report::build(day, &data, &serde_json::json!({})))
            }
            Some("exam-reports") => {
                let rows: Vec<(uuid::Uuid, String, serde_json::Value, Option<i32>, Option<i32>, Option<serde_json::Value>, Option<String>)> = sqlx::query_as(
                    "SELECT exam_id, status, coalesce(details, '{}'::jsonb), questions, correct, certificate, report FROM learning_exams ORDER BY started_at").fetch_all(&pool).await?;
                let mut lines = Vec::new();
                for (id, status, details, q, c, cert, report) in rows {
                    let mine = analysis::exam::build_report(&status, &details, q, c, cert.as_ref());
                    lines.push(format!("{id} {status} {}", if Some(&mine) == report.as_ref() { "same".to_string() } else { format!("DIFF\n--- stored\n{}\n--- rust\n{mine}", report.unwrap_or_default()) }));
                }
                Ok(lines.join("\n"))
            }
            _ => anyhow::bail!("usage: diag skills <catalog.json> <now> | daily-report <now> | exam-reports"),
        }
    }.await;
    match out {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
