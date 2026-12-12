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
pub(super) fn list() -> Vec<Skill> {
    ENTRIES.iter().map(skill).collect()
}
pub(super) fn get(uri: &str) -> Result<GetSkillResult, ErrorData> {
    ENTRIES
        .iter()
        .find(|entry| uri == format!("skill://{}/SKILL.md", entry.name))
        .map(|entry| GetSkillResult::new(skill(entry)))
        .ok_or_else(|| ErrorData::invalid_params("unknown skill", None))
}
pub(super) fn resources() -> Vec<Resource> {
    ENTRIES
        .iter()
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
pub(super) fn read(uri: &str) -> Option<ResourceContents> {
    ENTRIES
        .iter()
        .flat_map(files)
        .find(|(file_uri, _)| file_uri == uri)
        .map(|(_, text)| ResourceContents::text(text, uri).with_mime_type("text/markdown"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skill_resource_exposes_frontmatter_metadata() {
        let resource = resources()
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
        for entry in ENTRIES {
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
        assert!(read("skill://memory-recall/../SKILL.md").is_none());
        assert!(get("skill://unknown/SKILL.md").is_err());
    }
}
