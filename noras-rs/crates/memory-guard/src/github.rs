//! GitHub trust.
use super::*;

pub(crate) fn http_agent(timeout: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(timeout)).build()
}

pub(crate) fn github_get(path: &str) -> anyhow::Result<Value> {
    let r = http_agent(8)
        .get(&format!("https://api.github.com/{path}"))
        .set("User-Agent", "noras-memory-guard")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| anyhow::anyhow!("{}", if matches!(e, ureq::Error::Status(..)) { "HTTPError" } else { "URLError" }))?;
    Ok(r.into_json()?)
}

pub(crate) fn read_json(path: &Path) -> Map<String, Value> {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub(crate) fn write_json(path: &Path, v: &Map<String, Value>) {
    let _ = fs::create_dir_all(learn_dir());
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, Value::Object(v.clone()).to_string()).is_ok() {
        let _ = fs::rename(&tmp, path);
    }
}

/// (Some("A"|"B"), owner/repo, why) for a trusted GitHub repository, else (None, name, reason).
pub fn github_repo_tier(url: &str) -> (Option<String>, String, String) {
    let path = url::Url::parse(url).map(|u| u.path().to_string()).unwrap_or_default();
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return (None, String::new(), "not a repository URL".into());
    }
    let name = format!("{}/{}", parts[0], parts[1]).to_lowercase();
    let cache_file = learn_dir().join("github_trust.json");
    let mut cache = read_json(&cache_file);
    let now = Utc::now().timestamp() as f64;
    if let Some(hit) = cache.get(&name) {
        if now - hit.get("at").and_then(Value::as_f64).unwrap_or(0.0) < GITHUB_CACHE_SECONDS {
            return (hit.get("tier").and_then(Value::as_str).map(String::from), name,
                    hit.get("why").and_then(Value::as_str).unwrap_or("").to_string());
        }
    }
    let checked = (|| -> anyhow::Result<(Option<String>, String)> {
        let repo = github_get(&format!("repos/{}/{}", parts[0], parts[1]))?;
        let owner = repo.get("owner").cloned().unwrap_or(Value::Null);
        let login = field(&owner, "login");
        let stars = repo.get("stargazers_count").and_then(Value::as_i64).unwrap_or(0);
        let min = github_min_stars();
        let is_org = field(&owner, "type") == "Organization";
        let cisco = CISCO_GITHUB_ORGS.contains(&login.to_lowercase().as_str());
        Ok(if !is_org {
            (None, "owner is a personal account, not a verified organization".into())
        } else if stars < min && !cisco {
            (None, format!("only {stars} stars (needs {min})"))
        } else {
            let verified = github_get(&format!("orgs/{login}"))?.get("is_verified").and_then(Value::as_bool).unwrap_or(false);
            match github_tier_rule(&login, is_org, stars, verified, min) {
                Some(t) => (Some(t.into()), format!("{stars} stars, verified organization {login}")),
                None => (None, format!("organization {login} is not Verified on GitHub")),
            }
        })
    })();
    let (tier, why) = match checked {
        Ok(x) => x,
        // not cached: try again next time
        Err(e) => return (None, name, format!("GitHub could not be checked ({e})")),
    };
    cache.insert(name.clone(), json!({"tier": tier, "why": why, "at": now}));
    write_json(&cache_file, &cache);
    (tier, name, why)
}
