//! 本人确认的技术与实践是独立证据，不回写PDF正文，也不通过AI再次提取。
use super::{
    engine::Assessment,
    resume_profile::{Fact, Profile},
};
use crate::model::{Resume, fingerprint, hash};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const INSTRUCTIONS: &str = include_str!("../../prompts/matching-resume-skills-v1.txt");
fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}
/// Exact technology aliases only. Java does not imply Spring Boot, JavaScript or RPA.
pub fn technology(s: &str) -> Option<&'static str> {
    Some(match compact(s).as_str() {
        "java" => "Java",
        "python" => "Python",
        "ios" => "iOS",
        "android" => "Android",
        "html" | "html5" => "HTML",
        "css" | "css3" => "CSS",
        "javascript" | "js" => "JavaScript",
        "typescript" | "ts" => "TypeScript",
        "jenkins" => "Jenkins",
        "k8s" | "kubernetes" => "Kubernetes",
        "docker" => "Docker",
        "shell" => "Shell",
        "bash" => "Bash",
        "rust" => "Rust",
        "springboot" | "spring-boot" => "Spring Boot",
        "spring" => "Spring",
        "vue" | "vue.js" | "vuejs" => "Vue",
        "react" | "react.js" | "reactjs" => "React",
        "node.js" | "nodejs" => "Node.js",
        "git" => "Git",
        "redis" => "Redis",
        "mysql" => "MySQL",
        "postgresql" | "postgres" => "PostgreSQL",
        "sql" => "SQL",
        "linux" => "Linux",
        "swift" => "Swift",
        "objective-c" | "objectivec" => "Objective-C",
        "go" | "golang" => "Go",
        "c" => "C",
        "c++" | "cpp" => "C++",
        "c#" | "csharp" => "C#",
        "php" => "PHP",
        "flutter" => "Flutter",
        "dart" => "Dart",
        "nginx" => "Nginx",
        "kafka" => "Kafka",
        "rabbitmq" => "RabbitMQ",
        "terraform" => "Terraform",
        "ansible" => "Ansible",
        _ => return None,
    })
}
pub fn normalize(skills: &str, practices: &str) -> Result<(String, String)> {
    ensure!(
        skills.chars().count() <= 4096 && practices.chars().count() <= 3000,
        "熟悉技术最多4096字，实践补充最多3000字"
    );
    let mut names = BTreeMap::new();
    for name in skills
        .split([',', '，', '、', ';', '；', '\n', '\r'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        ensure!(
            name.chars().count() <= 64 && !name.chars().any(char::is_control),
            "每个技术名称最多64字，请用逗号或换行分隔"
        );
        let name = technology(name).unwrap_or(name);
        names.entry(compact(name)).or_insert(name.to_string());
    }
    ensure!(names.len() <= 64, "熟悉技术最多64项");
    let lines: Vec<_> = practices
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    ensure!(
        lines.len() <= 12 && lines.iter().all(|line| line.chars().count() <= 260),
        "实践补充最多12项，每行最多260字，请按实际场景分行填写"
    );
    let skills = names.into_values().collect::<Vec<_>>().join("\n");
    ensure!(
        skills.chars().count() <= 4096,
        "规范化后的技术名称超过4096字"
    );
    Ok((skills, lines.join("\n")))
}
pub fn version_hash(content: &str, skills: &str, practices: &str) -> String {
    if skills.is_empty() && practices.is_empty() {
        hash(content)
    } else {
        fingerprint(&(content, skills, practices, "resume-supplement-v1"))
    }
}
pub fn facts(resume: &Resume) -> Vec<Fact> {
    resume
        .technical_skills
        .lines()
        .filter(|s| !s.trim().is_empty())
        .map(|name| Fact {
            kind: "declared_technology".into(),
            keywords: vec![name.into()],
            evidence: format!("本人确认熟悉技术：{name}。"),
        })
        .chain(
            resume
                .skill_practices
                .lines()
                .filter(|s| !s.trim().is_empty())
                .map(|line| Fact {
                    kind: "declared_practice".into(),
                    keywords: vec![],
                    evidence: format!("本人补充实践：{line}"),
                }),
        )
        .collect()
}
pub fn matching_profile(profile: &Profile, resume: &Resume) -> Result<Profile> {
    normalize(&resume.technical_skills, &resume.skill_practices)?;
    let mut profile = profile.clone();
    profile.facts.extend(facts(resume));
    Ok(profile)
}
pub fn source(resume: &Resume) -> String {
    let mut text = resume.content.clone();
    for fact in facts(resume) {
        text.push('\n');
        text.push_str(&fact.evidence);
    }
    text
}
pub fn sources(assessment: &Assessment, resume: &Resume) -> Vec<String> {
    let declared = facts(resume);
    assessment
        .core_skills
        .iter()
        .map(|skill| match skill.resume_evidence.as_ref() {
            None => "none".into(),
            Some(quote) => declared
                .iter()
                .find(|f| f.evidence == *quote)
                .map_or("resume", |f| f.kind.as_str())
                .into(),
        })
        .collect()
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SkillAdjustment {
    pub skill: String,
    pub previous_status: String,
    pub technology: String,
    pub rule: String,
}
pub fn apply(assessment: &mut Assessment, resume: &Resume) -> Result<Vec<SkillAdjustment>> {
    let declared = facts(resume);
    let source = source(resume);
    let mut adjustments = Vec::new();
    for skill in &mut assessment.core_skills {
        if let Some(quote) = &skill.resume_evidence {
            ensure!(
                super::engine::has_quote(&source, quote),
                "核心技能的原始引用不在简历资料中，不能以技术标签掩盖伪造引用"
            );
        }
        if let Some(name) = technology(&skill.name)
            && let Some(fact) = declared.iter().find(|f| {
                f.kind == "declared_technology" && technology(&f.keywords[0]) == Some(name)
            })
        {
            let previous_status = match skill.status {
                super::core_skills::Status::Matched => "matched",
                super::core_skills::Status::Partial => "partial",
                super::core_skills::Status::Missing => "missing",
            };
            adjustments.push(SkillAdjustment {
                skill: skill.name.clone(),
                previous_status: previous_status.into(),
                technology: name.into(),
                rule: "declared-technology-exact-v1".into(),
            });
            skill.status = super::core_skills::Status::Matched;
            skill.resume_evidence = Some(fact.evidence.clone());
            skill.reason = format!(
                "本人在熟悉技术中明确确认{name}，技术名称及常见别名匹配；项目规模和特定场景另行核对。"
            );
        }
    }
    Ok(adjustments)
}

#[cfg(test)]
#[path = "../../tests/unit/resume_supplement.rs"]
mod tests;
