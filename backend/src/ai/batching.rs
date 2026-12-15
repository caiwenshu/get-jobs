//! 明细模式先按小批量请求；仅对明确截断的批次做有限拆分。
use std::{collections::VecDeque, ops::Range};
pub const MAX_DETAILED_BATCH: usize = 3;
pub fn plan(total: usize, requested: usize) -> VecDeque<Range<usize>> {
    let size = requested.clamp(1, MAX_DETAILED_BATCH);
    (0..total)
        .step_by(size)
        .map(|start| start..(start + size).min(total))
        .collect()
}
pub fn split(queue: &mut VecDeque<Range<usize>>, range: Range<usize>) -> bool {
    if range.len() <= 1 {
        return false;
    }
    let mid = range.start + range.len() / 2;
    queue.push_front(mid..range.end);
    queue.push_front(range.start..mid);
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn truncation_splits_only_its_jobs_and_terminates_at_singletons() {
        let mut queue = plan(10, 10);
        assert_eq!(
            queue.iter().map(Range::len).collect::<Vec<_>>(),
            [3, 3, 3, 1]
        );
        let mut done = vec![];
        let mut calls = 0;
        while let Some(range) = queue.pop_front() {
            calls += 1;
            if !split(&mut queue, range.clone()) {
                done.extend(range);
            }
        }
        assert_eq!(done, (0..10).collect::<Vec<_>>());
        assert_eq!(calls, 16);
    }
}
