use rmcp::ErrorData;
use rmcp::model::{
    GetSkillResult, Resource, ResourceContents, Skill, SkillFrontmatter, SkillResource,
    SkillResources,
};

struct Entry {
    name: &'static str,
    description: &'static str,
    body: &'static str,
    reference: Option<&'static str>,
}
const ENTRIES: &[Entry] = &[
    Entry {
        name: "memory-capture",
        description: "Store verified source material and extract durable facts using Memory MCP.",
        body: include_str!("../../../../skills/memory-capture/SKILL.md"),
        reference: None,
    },
    Entry {
        name: "memory-recall",
        description: "Retrieve relevant memory and inspect source evidence with Memory MCP.",
        body: include_str!("../../../../skills/memory-recall/SKILL.md"),
        reference: Some(include_str!(
            "../../../../skills/memory-recall/references/temporal.md"
        )),
    },
    Entry {
        name: "memory-identity",
        description: "Resolve a name and evidence-backed aliases to a canonical Memory MCP entity.",
        body: include_str!("../../../../skills/memory-identity/SKILL.md"),
        reference: None,
    },
    Entry {
        name: "memory-maintenance",
        description: "Invalidate outdated or superseded Memory MCP facts while preserving history.",
        body: include_str!("../../../../skills/memory-maintenance/SKILL.md"),
        reference: None,
    },
    Entry {
        name: "memory-apps",
        description: "Open and operate Memory MCP app sessions when an interactive workflow is needed.",
        body: include_str!("../../../../skills/memory-apps/SKILL.md"),
        reference: None,
    },
];
fn files(entry: &Entry) -> Vec<(String, &'static str)> {
    let mut files = vec![(format!("skill://{}/SKILL.md", entry.name), entry.body)];
    if let Some(reference) = entry.reference {
        files.push((
            format!("skill://{}/references/temporal.md", entry.name),
            reference,
        ));
    }
    files
}
fn skill(entry: &Entry) -> Skill {
    let files = files(entry);
    Skill::new(
        files[0].0.clone(),
        SkillFrontmatter::new(entry.name, entry.description),
        SkillResources::Files(
            files
                .iter()
                .map(|(uri, text)| SkillResource::from_bytes(uri, text.as_bytes()))
                .collect(),
        ),
    )
}
const CANDIDATE: &[(&str, Entry)] = &[
    (
        "remember",
        Entry {
            name: "memory-capture",
            description: "Save literal source material and check individual receipts.",
            body: include_str!("../../../../skills/candidate/memory-capture/SKILL.md"),
            reference: None,
        },
    ),
    (
        "recall",
        Entry {
            name: "memory-recall",
            description: "Retrieve attributable evidence and check coverage.",
            body: include_str!("../../../../skills/candidate/memory-recall/SKILL.md"),
            reference: Some(include_str!(
                "../../../../skills/candidate/memory-recall/references/temporal.md"
            )),
        },
    ),
    (
        "retract",
        Entry {
            name: "memory-maintenance",
            description: "Withdraw a specific source or claim while preserving history.",
            body: include_str!("../../../../skills/candidate/memory-maintenance/SKILL.md"),
            reference: None,
        },
    ),
];

pub(super) struct Catalog(Vec<&'static Entry>);

impl Catalog {
    pub(super) fn control() -> Self {
        Self(ENTRIES.iter().collect())
    }
    pub(super) fn candidate(permitted: impl Fn(&str) -> bool) -> Self {
        Self(
            CANDIDATE
                .iter()
                .filter_map(|(tool, entry)| permitted(tool).then_some(entry))
                .collect(),
        )
    }
    pub(super) fn list(self) -> Vec<Skill> {
        self.0.into_iter().map(skill).collect()
    }
    pub(super) fn get(self, uri: &str) -> Result<GetSkillResult, ErrorData> {
        self.0
            .into_iter()
            .find(|entry| uri == format!("skill://{}/SKILL.md", entry.name))
            .map(|entry| GetSkillResult::new(skill(entry)))
            .ok_or_else(|| ErrorData::invalid_params("unknown skill", None))
    }
    pub(super) fn resources(self) -> Vec<Resource> {
        self.0
            .into_iter()
            .flat_map(|entry| {
                files(entry).into_iter().map(move |(uri, _)| {
                    if uri.ends_with("/SKILL.md") {
                        Resource::new(uri, entry.name)
                            .with_description(entry.description)
                            .with_mime_type("text/markdown")
                    } else {
                        Resource::new(uri.clone(), uri).with_mime_type("text/markdown")
                    }
                })
            })
            .collect()
    }
    pub(super) fn read(self, uri: &str) -> Option<ResourceContents> {
        self.0
            .into_iter()
            .flat_map(files)
            .find(|(file_uri, _)| file_uri == uri)
            .map(|(_, text)| ResourceContents::text(text, uri).with_mime_type("text/markdown"))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skill_resource_exposes_frontmatter_metadata() {
        let resource = Catalog::control()
            .resources()
            .into_iter()
            .find(|resource| resource.uri == "skill://memory-recall/SKILL.md")
            .expect("listed skill");
        assert_eq!(resource.name, "memory-recall");
        assert_eq!(
            resource.description.as_deref(),
            Some("Retrieve relevant memory and inspect source evidence with Memory MCP.")
        );
    }
    #[test]
    fn skill_manifests_match_served_files_and_frontmatter() {
        for entry in ENTRIES
            .iter()
            .chain(CANDIDATE.iter().map(|(_, entry)| entry))
        {
            let skill = skill(entry);
            skill.validate().expect("valid manifest");
            assert!(entry.body.starts_with(&format!(
                "---\nname: {}\ndescription: {}\n---\n",
                entry.name, entry.description
            )));
            let SkillResources::Files(manifest) = skill.resources else {
                panic!("static files")
            };
            for file in manifest {
                let bytes = files(entry)
                    .into_iter()
                    .find(|(uri, _)| *uri == file.uri)
                    .expect("manifest URI")
                    .1;
                file.verify(bytes.as_bytes()).expect("matching digest");
            }
        }
        assert!(
            Catalog::control()
                .read("skill://memory-recall/../SKILL.md")
                .is_none()
        );
        assert!(Catalog::control().get("skill://unknown/SKILL.md").is_err());
    }
}
