use crate::db::{DbConnection, DbPool};
use crate::model::{Account, BossConfig};
use chrono::NaiveDateTime;
use sqlx::FromRow;

#[derive(FromRow)]
pub struct AccountRow {
    pub id: String,
    pub name: String,
    pub created_at: NaiveDateTime,
}
#[derive(FromRow)]
pub struct BossRow {
    pub city_code: String,
    pub salary_min_yuan: Option<u32>,
    pub salary_max_yuan: Option<u32>,
    pub max_jobs: u32,
    pub max_scrolls: u32,
    pub delay_min_seconds: u64,
    pub delay_max_seconds: u64,
    pub max_run_minutes: u64,
    pub daily_delivery_limit: u32,
}
#[derive(Clone)]
pub struct AccountRepository {
    pool: DbPool,
}
impl AccountRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
    pub async fn find(&self, id: &str) -> Result<Option<AccountRow>, sqlx::Error> {
        sqlx::query_as("SELECT id,name,created_at FROM accounts WHERE id=?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
    }
    pub async fn list(&self) -> Result<Vec<AccountRow>, sqlx::Error> {
        sqlx::query_as("SELECT id,name,created_at FROM accounts ORDER BY created_at")
            .fetch_all(&self.pool)
            .await
    }
    pub async fn boss(&self, id: &str) -> Result<BossRow, sqlx::Error> {
        sqlx::query_as("SELECT city_code,salary_min_yuan,salary_max_yuan,max_jobs,max_scrolls,delay_min_seconds,delay_max_seconds,max_run_minutes,daily_delivery_limit FROM boss_configs WHERE account_id=?").bind(id).fetch_one(&self.pool).await
    }
    pub async fn keywords(&self, id: &str) -> Result<Vec<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT keyword FROM boss_keywords WHERE account_id=? ORDER BY position")
            .bind(id)
            .fetch_all(&self.pool)
            .await
    }
    pub async fn exists_in(conn: &mut DbConnection, id: &str) -> Result<bool, sqlx::Error> {
        let id: Option<String> = sqlx::query_scalar("SELECT id FROM accounts WHERE id=?")
            .bind(id)
            .fetch_optional(conn)
            .await?;
        Ok(id.is_some())
    }
    pub async fn lock(conn: &mut DbConnection, id: &str) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT id FROM accounts WHERE id=?")
            .bind(id)
            .fetch_optional(conn)
            .await
    }
    pub async fn insert(conn: &mut DbConnection, a: &Account) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO accounts(id,name,created_at) VALUES (?,?,?)")
            .bind(&a.id)
            .bind(&a.name)
            .bind(a.created_at)
            .execute(conn)
            .await?;
        Ok(())
    }
    pub async fn rename(conn: &mut DbConnection, a: &Account) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE accounts SET name=? WHERE id=?")
            .bind(&a.name)
            .bind(&a.id)
            .execute(conn)
            .await?;
        Ok(())
    }
    pub async fn save_boss(
        conn: &mut DbConnection,
        id: &str,
        c: &BossConfig,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO boss_configs(account_id,city_code,salary_min_yuan,salary_max_yuan,max_jobs,max_scrolls,delay_min_seconds,delay_max_seconds,max_run_minutes,daily_delivery_limit) VALUES (?,?,?,?,?,?,?,?,?,?) ON CONFLICT DO UPDATE SET city_code=excluded.city_code,salary_min_yuan=excluded.salary_min_yuan,salary_max_yuan=excluded.salary_max_yuan,max_jobs=excluded.max_jobs,max_scrolls=excluded.max_scrolls,delay_min_seconds=excluded.delay_min_seconds,delay_max_seconds=excluded.delay_max_seconds,max_run_minutes=excluded.max_run_minutes,daily_delivery_limit=excluded.daily_delivery_limit").bind(id).bind(&c.city_code).bind(c.salary_min_yuan).bind(c.salary_max_yuan).bind(c.max_jobs as u32).bind(c.max_scrolls as u32).bind(crate::db::signed(c.delay_min_seconds)?).bind(crate::db::signed(c.delay_max_seconds)?).bind(crate::db::signed(c.max_run_minutes)?).bind(c.daily_delivery_limit).execute(&mut *conn).await?;
        sqlx::query("DELETE FROM boss_keywords WHERE account_id=?")
            .bind(id)
            .execute(&mut *conn)
            .await?;
        for (position, keyword) in c.keywords.iter().enumerate() {
            sqlx::query("INSERT INTO boss_keywords(account_id,position,keyword) VALUES (?,?,?)")
                .bind(id)
                .bind(position as u16)
                .bind(keyword)
                .execute(&mut *conn)
                .await?;
        }
        Ok(())
    }
}
