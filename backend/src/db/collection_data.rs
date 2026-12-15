//! 按账户查询、清理采集及评分数据；调用者负责持有账户排他锁并开启事务。
use crate::db::DbConnection;
use serde::Serialize;

#[derive(Debug, Default, Serialize)]
pub struct CollectionCounts {
    pub ai_calls: u64,
    pub score_audits: u64,
    pub jobs: u64,
    pub snapshots: u64,
    pub matches: u64,
    pub tasks: u64,
    pub events: u64,
}

pub struct CollectionDataRepository;
impl CollectionDataRepository {
    pub async fn counts(
        conn: &mut DbConnection,
        account: &str,
    ) -> Result<CollectionCounts, sqlx::Error> {
        let mut counts = CollectionCounts::default();
        for (sql, field) in [
            (
                "SELECT COUNT(*) FROM ai_score_calls WHERE account_id=?",
                &mut counts.ai_calls,
            ),
            (
                "SELECT COUNT(*) FROM score_audits WHERE account_id=?",
                &mut counts.score_audits,
            ),
            (
                "SELECT COUNT(*) FROM jobs WHERE account_id=?",
                &mut counts.jobs,
            ),
            (
                "SELECT COUNT(*) FROM job_snapshots s JOIN jobs j ON j.id=s.job_id WHERE j.account_id=?",
                &mut counts.snapshots,
            ),
            (
                "SELECT COUNT(*) FROM matches WHERE account_id=?",
                &mut counts.matches,
            ),
            (
                "SELECT COUNT(*) FROM tasks WHERE account_id=?",
                &mut counts.tasks,
            ),
            (
                "SELECT COUNT(*) FROM events WHERE account_id=?",
                &mut counts.events,
            ),
        ] {
            *field = sqlx::query_scalar::<_, i64>(sql)
                .bind(account)
                .fetch_one(&mut *conn)
                .await? as u64;
        }
        Ok(counts)
    }

    pub async fn active_count(conn: &mut DbConnection, account: &str) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE account_id=? AND (active_key IS NOT NULL OR state IN ('running','waiting_verification'))")
            .bind(account).fetch_one(conn).await
    }

    pub async fn clear(
        conn: &mut DbConnection,
        account: &str,
    ) -> Result<CollectionCounts, sqlx::Error> {
        let mut deleted = CollectionCounts::default();
        // 先删派生记录，最后删职位；业务关联由代码控制。
        for (sql, field) in [
            (
                "DELETE FROM score_audits WHERE account_id=?",
                &mut deleted.score_audits,
            ),
            (
                "DELETE FROM ai_score_calls WHERE account_id=?",
                &mut deleted.ai_calls,
            ),
            (
                "DELETE FROM matches WHERE account_id=?",
                &mut deleted.matches,
            ),
            (
                "DELETE FROM job_snapshots WHERE job_id IN (SELECT id FROM jobs WHERE account_id=?)",
                &mut deleted.snapshots,
            ),
            ("DELETE FROM events WHERE account_id=?", &mut deleted.events),
            ("DELETE FROM tasks WHERE account_id=?", &mut deleted.tasks),
            ("DELETE FROM jobs WHERE account_id=?", &mut deleted.jobs),
        ] {
            *field = sqlx::query(sql)
                .bind(account)
                .execute(&mut *conn)
                .await?
                .rows_affected();
        }
        Ok(deleted)
    }
}
