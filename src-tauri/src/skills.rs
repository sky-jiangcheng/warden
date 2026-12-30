//! Warden's local skill surface (direction B3).
//!
//! Skills are plain Markdown workflow notes under `<app_config_dir>/skills/<name>/SKILL.md`
//! — the same frontmatter shape as an Agent Skill, but WITHOUT zip import,
//! script execution, or a second permission model. A skill only tells the
//! model how to work; every action still goes through Warden's existing tool
//! allowlist and pre-call confirmation cards.
//!
//! Cinder owns zip import and bundled-script execution; Warden deliberately
//! does not duplicate that runtime.

use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_SKILLS: usize = 32;
const MAX_BODY_CHARS: usize = 24_000;
const MAX_CONTEXT_CHARS: usize = 20_000;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillView {
    pub name: String,
    pub description: String,
}

pub struct SkillStore {
    root: PathBuf,
}

impl SkillStore {
    pub fn open(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn list(&self) -> Vec<SkillView> {
        list_skills(&self.root)
    }

    pub fn read(&self, name: &str) -> Result<String, String> {
        read_skill(&self.root, name)
    }

    /// Progressive disclosure: only selected skills are injected into the
    /// prompt, and the total is bounded so a skill never crowds out the turn.
    pub fn context(&self, selected: &[String]) -> String {
        let mut out = String::new();
        for name in selected.iter().take(MAX_SKILLS) {
            if !valid_name(name) {
                continue;
            }
            let Ok(body) = self.read(name) else { continue };
            if body.is_empty() {
                continue;
            }
            out.push_str(&format!("\n\n## Skill: {name}\n{body}"));
            if out.chars().count() > MAX_CONTEXT_CHARS {
                out = out.chars().take(MAX_CONTEXT_CHARS).collect();
                out.push_str("\n[Skills truncated]");
                break;
            }
        }
        out
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.as_bytes().iter().enumerate().all(|(i, &b)| {
            if i == 0 {
                b.is_ascii_lowercase() || b.is_ascii_digit()
            } else {
                b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'
            }
        })
}

fn split_frontmatter(raw: &str) -> (Vec<(String, String)>, String) {
    let raw = raw.trim_start_matches('\u{feff}');
    if !raw.starts_with("---") {
        return (Vec::new(), raw.to_string());
    }
    let Some(end) = raw[3..].find("\n---") else {
        return (Vec::new(), raw.to_string());
    };
    let header = &raw[3..3 + end];
    let body = raw[3 + end + 4..].trim_start_matches(['\r', '\n']);
    let mut fields = Vec::new();
    for line in header.lines() {
        if let Some((key, value)) = line.split_once(':') {
            fields.push((
                key.trim().to_string(),
                value.trim().trim_matches(['"', '\'']).to_string(),
            ));
        }
    }
    (fields, body.to_string())
}

fn parse_skill(root: &Path, dir_name: &str) -> Option<SkillView> {
    if !valid_name(dir_name) {
        return None;
    }
    let raw = fs::read_to_string(root.join(dir_name).join("SKILL.md")).ok()?;
    let (fields, _) = split_frontmatter(&raw);
    let name = fields
        .iter()
        .find(|(k, _)| k == "name")
        .map(|(_, v)| v.as_str())
        .unwrap_or(dir_name);
    if name != dir_name {
        return None;
    }
    let description = fields
        .iter()
        .find(|(k, _)| k == "description")
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
        .trim();
    if description.is_empty() {
        return None;
    }
    Some(SkillView {
        name: name.to_string(),
        description: description.to_string(),
    })
}

fn list_skills(root: &Path) -> Vec<SkillView> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut skills: Vec<SkillView> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str().and_then(|n| parse_skill(root, n)))
        .collect();
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills.truncate(MAX_SKILLS);
    skills
}

fn read_skill(root: &Path, name: &str) -> Result<String, String> {
    if !valid_name(name) {
        return Err("invalid skill name".into());
    }
    let raw = fs::read_to_string(root.join(name).join("SKILL.md"))
        .map_err(|_| format!("skill {name} not found"))?;
    let (_, body) = split_frontmatter(&raw);
    let mut body = body.trim().to_string();
    if body.chars().count() > MAX_BODY_CHARS {
        body = body.chars().take(MAX_BODY_CHARS).collect();
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "warden-skills-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        fs::create_dir_all(dir.join("my-skill")).unwrap();
        fs::write(
            dir.join("my-skill").join("SKILL.md"),
            "---\nname: my-skill\ndescription: A short workflow.\n---\n\n# Steps\n\n1. Inspect.\n2. Report.\n",
        )
        .unwrap();
        fs::create_dir_all(dir.join("bad_name")).unwrap();
        fs::write(
            dir.join("bad_name").join("SKILL.md"),
            "---\nname: bad_name\ndescription: Invalid name.\n---\nBody\n",
        )
        .unwrap();
        dir
    }

    #[test]
    fn lists_only_valid_named_skills() {
        let root = fixture();
        let skills = list_skills(&root);
        assert_eq!(skills.len(), 1);
        assert_eq!(skills[0].name, "my-skill");
        assert_eq!(skills[0].description, "A short workflow.");
    }

    #[test]
    fn reads_body_without_frontmatter_and_refuses_traversal() {
        let root = fixture();
        let body = read_skill(&root, "my-skill").unwrap();
        assert!(body.starts_with("# Steps"));
        assert!(!body.contains("description:"));
        assert!(read_skill(&root, "../my-skill").is_err());
        assert!(read_skill(&root, "bad_name").is_err());
    }

    #[test]
    fn context_includes_only_selected_skills() {
        let root = fixture();
        let store = SkillStore::open(root);
        assert!(store.context(&["my-skill".into()]).contains("# Steps"));
        assert_eq!(store.context(&[]), "");
        assert_eq!(store.context(&["../my-skill".into()]), "");
    }
}
