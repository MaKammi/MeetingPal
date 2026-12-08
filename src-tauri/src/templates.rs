use crate::storage::Store;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, io::Write, path::Path};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionSpec {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub title_en: String,
    pub kind: SectionKind,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SectionKind {
    Paragraphs,
    Bullets,
    Tasks,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateInput {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub default_value: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportTemplate {
    pub id: String,
    pub version: u32,
    #[serde(default)]
    pub builtin: bool,
    pub name: String,
    #[serde(default)]
    pub name_en: String,
    pub description: String,
    #[serde(default)]
    pub description_en: String,
    pub instructions: String,
    pub style: String,
    pub sections: Vec<SectionSpec>,
    #[serde(default)]
    pub inputs: Vec<TemplateInput>,
}
fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 60
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}
impl ReportTemplate {
    pub fn validate(&self) -> Result<()> {
        anyhow::ensure!(
            !self.name.trim().is_empty() && self.name.len() <= 200,
            "Enter a template name (maximum 200 characters)."
        );
        anyhow::ensure!(
            self.description.len() <= 2000
                && self.style.len() <= 1000
                && self.name_en.len() <= 200
                && self.description_en.len() <= 2000,
            "Template text is too long."
        );
        anyhow::ensure!(
            !self.instructions.trim().is_empty() && self.instructions.len() <= 6000,
            "Template instructions must contain between 1 and 6000 bytes."
        );
        anyhow::ensure!(
            (1..=8).contains(&self.sections.len()),
            "A template needs between one and eight sections."
        );
        let mut ids = HashSet::new();
        for s in &self.sections {
            anyhow::ensure!(
                identifier(&s.id)
                    && ids.insert(&s.id)
                    && !s.title.trim().is_empty()
                    && s.title.len() <= 160
                    && s.title_en.len() <= 160,
                "Template sections need unique IDs and non-empty titles."
            );
        }
        anyhow::ensure!(
            self.inputs.len() <= 8,
            "A template supports up to eight inputs."
        );
        ids.clear();
        for i in &self.inputs {
            anyhow::ensure!(
                identifier(&i.key)
                    && ids.insert(&i.key)
                    && !i.label.trim().is_empty()
                    && i.label.len() <= 160
                    && i.default_value.len() <= 1000,
                "Invalid template input."
            );
        }
        Ok(())
    }
}
pub fn builtins() -> Vec<ReportTemplate> {
    serde_json::from_str(include_str!("../../resources/report-templates.json"))
        .expect("bundled report templates")
}
pub fn list(store: &Store) -> Result<Vec<ReportTemplate>> {
    let mut result = builtins();
    let folder = store.root.join("templates");
    fs::create_dir_all(&folder)?;
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|x| x == "md") {
            // A damaged user file must not hide all other templates.
            if let Ok(t) = read(&path) {
                if !t.builtin && uuid::Uuid::parse_str(&t.id).is_ok() {
                    result.push(t);
                }
            }
        }
    }
    result.sort_by(|a, b| b.builtin.cmp(&a.builtin).then(a.name.cmp(&b.name)));
    Ok(result)
}
pub fn get(store: &Store, id: &str) -> Result<ReportTemplate> {
    if let Some(t) = builtins().into_iter().find(|t| t.id == id) {
        return Ok(t);
    }
    uuid::Uuid::parse_str(id).context("Invalid template identifier")?;
    let t = read(&store.root.join("templates").join(format!("{id}.md")))?;
    anyhow::ensure!(t.id == id && !t.builtin, "Invalid template file.");
    Ok(t)
}
pub fn encode(t: &ReportTemplate) -> Result<String> {
    let mut metadata = serde_json::to_value(t)?;
    metadata.as_object_mut().unwrap().remove("instructions");
    Ok(format!(
        "---\n{}\n---\n\n{}\n",
        serde_json::to_string_pretty(&metadata)?,
        t.instructions
    ))
}
pub fn decode(text: &str) -> Result<ReportTemplate> {
    anyhow::ensure!(
        text.len() <= 32_000,
        "Template file is too large (maximum 32 KB)."
    );
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let (meta, instructions) = text
        .strip_prefix("---\n")
        .and_then(|s| s.split_once("\n---\n"))
        .context("Expected a Markdown template with JSON metadata between --- lines.")?;
    let mut value: serde_json::Value = serde_json::from_str(meta)?;
    value["instructions"] = instructions.trim().into();
    let template: ReportTemplate = serde_json::from_value(value)?;
    template.validate()?;
    Ok(template)
}
fn read(path: &Path) -> Result<ReportTemplate> {
    anyhow::ensure!(
        fs::metadata(path)?.len() <= 32_000,
        "Template file is too large."
    );
    decode(&fs::read_to_string(path)?)
}
pub fn write(path: &Path, template: &ReportTemplate) -> Result<()> {
    template.validate()?;
    let parent = path.parent().context("Choose a template file.")?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(encode(template)?.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
pub fn save(store: &Store, mut t: ReportTemplate) -> Result<ReportTemplate> {
    t.validate()?;
    anyhow::ensure!(
        !t.builtin,
        "Duplicate a built-in template before editing it."
    );
    let folder = store.root.join("templates");
    fs::create_dir_all(&folder)?;
    // Serialize template edits separately from meeting updates.
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(folder.join("edit.lock"))?;
    fs2::FileExt::lock_exclusive(&lock)?;
    if t.id.is_empty() {
        t.id = uuid::Uuid::new_v4().to_string();
        t.version = 1;
    } else {
        uuid::Uuid::parse_str(&t.id).context("Invalid template identifier")?;
        let old = get(store, &t.id)?;
        anyhow::ensure!(
            old.version == t.version,
            "This template changed. Reload it before saving."
        );
        t.version += 1;
    }
    write(&folder.join(format!("{}.md", t.id)), &t)?;
    Ok(t)
}
pub fn import(store: &Store, path: &Path) -> Result<ReportTemplate> {
    let mut t = read(path)?;
    t.id.clear();
    t.builtin = false;
    t.version = 0;
    save(store, t)
}
pub fn delete(store: &Store, id: &str) -> Result<()> {
    uuid::Uuid::parse_str(id).context("Built-in templates cannot be deleted.")?;
    fs::remove_file(store.root.join("templates").join(format!("{id}.md")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_templates_roundtrip_version_and_reject_bad_structure() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().into()).unwrap();
        for t in builtins() {
            t.validate().unwrap();
            assert_eq!(
                decode(&encode(&t).unwrap()).unwrap().instructions,
                t.instructions
            );
        }
        let mut t = builtins().remove(0);
        t.id.clear();
        t.builtin = false;
        let first = save(&store, t).unwrap();
        let mut edit = first.clone();
        edit.instructions = "Custom instructions".into();
        let second = save(&store, edit).unwrap();
        assert_eq!(second.version, 2);
        assert!(save(&store, first.clone()).is_err());
        assert_eq!(first.version, 1);
        let imported = import(
            &store,
            &store
                .root
                .join("templates")
                .join(format!("{}.md", second.id)),
        )
        .unwrap();
        assert_ne!(imported.id, second.id);
        assert_eq!(imported.version, 1);
        let mut invalid = second.clone();
        invalid.sections.push(invalid.sections[0].clone());
        assert!(invalid.validate().is_err());
        delete(&store, &second.id).unwrap();
        assert!(get(&store, &second.id).is_err());
        assert!(get(&store, "../escape").is_err());
    }
}
