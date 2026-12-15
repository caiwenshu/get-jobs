//! 保留连续原文的编号句段，简历与JD共用。
use anyhow::{Result, ensure};
use serde::Serialize;

#[derive(Serialize)]
pub(super) struct SourceSegment {
    pub(super) id: usize,
    pub(super) text: String,
}
pub(super) fn source_segments(source: &str) -> Result<Vec<SourceSegment>> {
    let mut segments = Vec::new();
    for line in source
        .lines()
        .flat_map(|line| line.split_inclusive(['。', '；', '！', '？']))
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let mut offsets: Vec<usize> = line.char_indices().map(|(index, _)| index).collect();
        offsets.push(line.len());
        let mut start = 0;
        while start + 1 < offsets.len() {
            let end = (start + 300).min(offsets.len() - 1);
            let text = line[offsets[start]..offsets[end]].trim();
            if !text.is_empty() {
                segments.push(SourceSegment {
                    id: segments.len(),
                    text: text.into(),
                });
            }
            ensure!(
                segments.len() <= 2048,
                "原文片段过多，请检查提取格式或精简重复内容"
            );
            if end == offsets.len() - 1 {
                break;
            }
            start = end - 40;
        }
    }
    ensure!(!segments.is_empty(), "原文中没有可读取的文字");
    Ok(segments)
}
