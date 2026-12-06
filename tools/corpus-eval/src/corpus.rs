//! `corpus.toml`: the projects the translators are measured on, pinned by commit.

use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    Talend,
    Pentaho,
}

impl Engine {
    pub fn as_str(self) -> &'static str {
        match self {
            Engine::Talend => "talend",
            Engine::Pentaho => "pentaho",
        }
    }
}

/// Why a project is in the corpus. Totals count `corpus` projects only; fixtures (EKOS's Talend
/// fixtures B–E) are scored and compared like the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Corpus,
    Fixture,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub name: String,
    pub repo: String,
    pub commit: String,
    pub engine: Engine,
    pub role: Role,
    /// The licence file found at `commit`, or `none`: a project without one is never quoted in
    /// public material.
    pub licence: String,
    /// Read the project's export layout as if its job items were under `process/` — the
    /// workaround for defect D4 (RFC 0278), removed when the reader finds them itself.
    #[serde(default)]
    pub relay: bool,
    /// Only this directory of the checkout is the project (e.g. `assemblies/samples` of
    /// `pentaho-kettle`: the rest is the engine's own test resources).
    #[serde(default)]
    pub path: Option<String>,
}

impl Entry {
    /// Where `scripts/corpus-fetch.sh` put the project.
    pub fn dir(&self, corpus_dir: &Path) -> PathBuf {
        let root = corpus_dir.join(self.engine.as_str()).join(&self.name);
        match &self.path {
            Some(p) => root.join(p),
            None => root,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Corpus {
    pub project: Vec<Entry>,
}

impl Corpus {
    pub fn parse(text: &str) -> anyhow::Result<Corpus> {
        let c: Corpus = toml::from_str(text)?;
        c.check()?;
        Ok(c)
    }

    pub fn load(path: &Path) -> anyhow::Result<Corpus> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        Corpus::parse(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))
    }

    /// Full commit hashes (a shallow fetch cannot resolve a short one), a stated licence, unique
    /// names.
    pub fn check(&self) -> anyhow::Result<()> {
        let mut seen = std::collections::BTreeSet::new();
        for e in &self.project {
            if e.commit.len() != 40 || !e.commit.bytes().all(|b| b.is_ascii_hexdigit()) {
                anyhow::bail!(
                    "{}: commit must be 40 hex digits, got `{}`",
                    e.name,
                    e.commit
                );
            }
            if e.licence.trim().is_empty() {
                anyhow::bail!(
                    "{}: licence is empty (write `none` when there is no licence file)",
                    e.name
                );
            }
            if e.name.is_empty() || e.name.contains(['/', '\\']) {
                anyhow::bail!("`{}`: a name is one path segment", e.name);
            }
            if !seen.insert(&e.name) {
                anyhow::bail!("{}: the name is used twice", e.name);
            }
            if e.path.as_deref().is_some_and(|p| {
                p.is_empty()
                    || Path::new(p).is_absolute()
                    || Path::new(p)
                        .components()
                        .any(|c| matches!(c, std::path::Component::ParentDir))
            }) {
                anyhow::bail!("{}: `path` is a relative path inside the checkout", e.name);
            }
            if e.relay && e.engine != Engine::Talend {
                anyhow::bail!("{}: `relay` applies to Talend projects only", e.name);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(extra: &str) -> String {
        format!(
            "[[project]]\nname = \"p\"\nrepo = \"o/r\"\ncommit = \"{}\"\nengine = \"pentaho\"\n\
             role = \"corpus\"\nlicence = \"MIT\"\n{extra}",
            "a".repeat(40)
        )
    }

    #[test]
    fn a_valid_entry_parses() {
        let c = Corpus::parse(&entry("path = \"assemblies/samples\"\n")).unwrap();
        let dir = c.project[0].dir(Path::new("/c"));
        assert_eq!(dir, Path::new("/c/pentaho/p/assemblies/samples"));
    }

    #[test]
    fn bad_entries_are_refused() {
        let short = entry("").replace(&"a".repeat(40), "8c1478f7");
        assert!(
            Corpus::parse(&short)
                .unwrap_err()
                .to_string()
                .contains("40 hex")
        );
        assert!(Corpus::parse(&entry("path = \"../elsewhere\"\n")).is_err());
        assert!(
            Corpus::parse(&entry("relay = true\n")).is_err(),
            "relay is Talend only"
        );
        assert!(Corpus::parse(&entry("").replace("MIT", " ")).is_err());
        assert!(Corpus::parse(&entry("unknown = 1\n")).is_err());
        let twice = format!("{}\n{}", entry(""), entry(""));
        assert!(Corpus::parse(&twice).is_err());
    }
}
