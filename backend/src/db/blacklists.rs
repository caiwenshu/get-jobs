use crate::db::{DbConnection, DbPool};
use crate::model::Blacklist;

#[derive(Clone)]
pub struct BlacklistRepository {
    pool: DbPool,
}
impl BlacklistRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
    pub async fn list(&self, account: &str) -> Result<Vec<Blacklist>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM blacklists WHERE account_id=? ORDER BY kind,value")
            .bind(account)
            .fetch_all(&self.pool)
            .await
    }
    pub async fn save(conn: &mut DbConnection, b: &Blacklist) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO blacklists(id,account_id,kind,value,reason) VALUES (?,?,?,?,?) ON CONFLICT DO UPDATE SET reason=excluded.reason").bind(&b.id).bind(&b.account_id).bind(&b.kind).bind(b.value.trim()).bind(&b.reason).execute(conn).await?;
        Ok(())
    }
    pub async fn remove(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM blacklists WHERE id=?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
