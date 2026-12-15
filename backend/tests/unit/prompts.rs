use super::*;

#[test]
fn cache_depends_on_prompt_content_instead_of_version_name_and_id() {
    let config = AiConfig::default();
    let mut prompt = PromptSnapshot::builtin();
    let original = prompt.cache_hash(&config);
    prompt.title = "仅重命名".into();
    prompt.id = Some("version-id".into());
    assert_eq!(prompt.cache_hash(&config), original);
    prompt.content.push_str("\n更重视已承担的项目职责。\n");
    prompt.content_hash = hash(&prompt.content);
    assert_ne!(prompt.cache_hash(&config), original);
    let mut second = prompt.clone();
    second.title = "同内容的另一个版本".into();
    second.id = Some("other-id".into());
    assert_eq!(prompt.cache_hash(&config), second.cache_hash(&config));
}
#[test]
fn prompt_bounds_are_checked_before_new_versions_are_written() {
    assert!(validate(" ").is_err());
    assert!(validate(&"字".repeat(20001)).is_err());
    validate(super::SYSTEM_PROMPT).unwrap();
}
#[test]
fn changed_content_never_reuses_initial_cache_even_if_snapshot_hash_is_stale() {
    let config = AiConfig::default();
    let mut prompt = PromptSnapshot::builtin();
    let old = prompt.cache_hash(&config);
    prompt
        .content
        .push_str("\n这是修改后的部署规则，不得复用初始规则的分数。");
    assert_ne!(prompt.cache_hash(&config), old);
    let corrected_hash = hash(&prompt.content);
    let unchanged_key = prompt.cache_hash(&config);
    prompt.content_hash = corrected_hash;
    assert_eq!(prompt.cache_hash(&config), unchanged_key);
}
