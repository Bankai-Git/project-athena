//! Skills on disk.
use super::*;

/// name -> topic tokens of the network skills Hermes has learned so far.
pub fn learned_skills() -> BTreeMap<String, HashSet<String>> {
    let mut out = BTreeMap::new();
    for cat in LEARNED_CATEGORIES {
    let base = skills_dir().join(cat);
    if let Ok(rd) = fs::read_dir(&base) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let path = e.path().join("SKILL.md");
            if let Ok(text) = fs::read_to_string(&path) {
                let (_, desc) = frontmatter(&text);
                out.insert(name.clone(), tokens(&format!("{name} {desc}")));
            }
        }
    }
    }
    out
}

/// Path of a skill relative to the skills dir ("network/<name>"), like os.walk + relpath.
pub fn skill_location(name: &str) -> Option<String> {
    fn walk(root: &Path, base: &Path, name: &str) -> Option<String> {
        let mut dirs: Vec<PathBuf> = fs::read_dir(root).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        let hit = root.join(name);
        if hit.is_dir() && hit.join("SKILL.md").is_file() {
            return hit.strip_prefix(base).ok().map(|p| p.to_string_lossy().to_string());
        }
        dirs.iter().find_map(|d| walk(d, base, name))
    }
    let base = skills_dir();
    walk(&base, &base, name)
}
