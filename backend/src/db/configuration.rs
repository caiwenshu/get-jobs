use crate::db::{DbConnection, DbPool};
use crate::model::{AiConfig, Rules, id};
use sqlx::FromRow;

#[derive(FromRow)]
struct AiRow {
    id: String,
    has_api_key: bool,
    base_url: String,
    model: String,
    api_key_env: String,
    batch_size: u32,
    timeout_seconds: u64,
    prompt_version: String,
}
#[derive(FromRow)]
struct RulesRow {
    skills_weight: u32,
    responsibilities_weight: u32,
    experience_weight: u32,
    industry_weight: u32,
    education_weight: u32,
    threshold: f64,
    minimum_core_coverage: u8,
    validity_months: u32,
    redelivery_months: u32,
}
#[derive(Clone)]
pub struct ConfigRepository {
    pool: DbPool,
}
impl ConfigRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
    pub async fn ai(&self, scope: &str) -> Result<Option<AiConfig>, sqlx::Error> {
        let row: Option<AiRow> = sqlx::query_as("SELECT id,(api_key IS NOT NULL AND LENGTH(api_key)>0) AS has_api_key,base_url,model,api_key_env,batch_size,timeout_seconds,prompt_version FROM ai_configs WHERE scope_key=?").bind(scope).fetch_optional(&self.pool).await?;
        Ok(row.map(|r| AiConfig {
            id: Some(r.id),
            has_api_key: r.has_api_key,
            api_key: None,
            base_url: r.base_url,
            model: r.model,
            api_key_env: r.api_key_env,
            batch_size: r.batch_size as usize,
            timeout_seconds: r.timeout_seconds,
            prompt_version: r.prompt_version,
        }))
    }
    pub async fn rules(&self, scope: &str) -> Result<Option<Rules>, sqlx::Error> {
        let row: Option<RulesRow> = sqlx::query_as("SELECT skills_weight,responsibilities_weight,experience_weight,industry_weight,education_weight,threshold,minimum_core_coverage,validity_months,redelivery_months FROM scoring_rules WHERE scope_key=?").bind(scope).fetch_optional(&self.pool).await?;
        Ok(row.map(|r| Rules {
            weights: [
                r.skills_weight,
                r.responsibilities_weight,
                r.experience_weight,
                r.industry_weight,
                r.education_weight,
            ],
            threshold: r.threshold,
            minimum_core_coverage: r.minimum_core_coverage,
            validity_months: r.validity_months,
            redelivery_months: r.redelivery_months,
        }))
    }
    pub async fn save_ai(
        conn: &mut DbConnection,
        account_id: Option<&str>,
        a: &AiConfig,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO ai_configs(id,account_id,base_url,model,api_key_env,batch_size,timeout_seconds,prompt_version,api_key) VALUES (?,?,?,?,?,?,?,?,?) ON CONFLICT DO UPDATE SET base_url=excluded.base_url,model=excluded.model,api_key_env=excluded.api_key_env,batch_size=excluded.batch_size,timeout_seconds=excluded.timeout_seconds,prompt_version=excluded.prompt_version,api_key=COALESCE(excluded.api_key,ai_configs.api_key)").bind(id()).bind(account_id).bind(&a.base_url).bind(&a.model).bind(&a.api_key_env).bind(a.batch_size as u32).bind(crate::db::signed(a.timeout_seconds)?).bind(&a.prompt_version).bind(a.api_key.as_ref().map(|k| k.0.trim()).filter(|k| !k.is_empty())).execute(conn).await?;
        Ok(())
    }
    pub async fn save_rules(
        conn: &mut DbConnection,
        account_id: Option<&str>,
        r: &Rules,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO scoring_rules(id,account_id,skills_weight,responsibilities_weight,experience_weight,industry_weight,education_weight,threshold,minimum_core_coverage,validity_months,redelivery_months) VALUES (?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT DO UPDATE SET skills_weight=excluded.skills_weight,responsibilities_weight=excluded.responsibilities_weight,experience_weight=excluded.experience_weight,industry_weight=excluded.industry_weight,education_weight=excluded.education_weight,threshold=excluded.threshold,minimum_core_coverage=excluded.minimum_core_coverage,validity_months=excluded.validity_months,redelivery_months=excluded.redelivery_months").bind(id()).bind(account_id).bind(r.weights[0]).bind(r.weights[1]).bind(r.weights[2]).bind(r.weights[3]).bind(r.weights[4]).bind(r.threshold).bind(r.minimum_core_coverage).bind(r.validity_months).bind(r.redelivery_months).execute(conn).await?;
        Ok(())
    }
    pub async fn remove_ai(conn: &mut DbConnection, account_id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM ai_configs WHERE account_id=?")
            .bind(account_id)
            .execute(conn)
            .await?;
        Ok(())
    }
    pub async fn remove_rules(
        conn: &mut DbConnection,
        account_id: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM scoring_rules WHERE account_id=?")
            .bind(account_id)
            .execute(conn)
            .await?;
        Ok(())
    }
}
