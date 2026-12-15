//! Developer CLI only. No source URL/password is accepted as a visible argument.
use anyhow::{Context, Result, bail};
use std::path::PathBuf;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.first().and_then(|s| s.to_str()) {
        Some("export" | "export-full") if args.len() == 3 => {
            let source = PathBuf::from(&args[1]);
            let pairs = dotenvy::from_path_iter(&source).context("无法读取开发者环境文件")?;
            let mut url = None;
            for pair in pairs {
                let (key, value) = pair?;
                if key == "DATABASE_URL" {
                    url = Some(value);
                }
            }
            let url = url.context("环境文件缺少DATABASE_URL")?;
            let output = absolute(PathBuf::from(&args[2]))?;
            let manifest = if args[0] == "export-full" {
                get_jobs::developer_transfer::export_full(&url, &output).await?
            } else {
                get_jobs::developer_transfer::export(&url, &output).await?
            };
            println!("已生成开发者私人快照（不写入MySQL、不进入安装包）");
            if manifest.version == 2 {
                println!("完整私人迁移包含已保存的AI密钥，仅供本人保存和恢复");
            }
            for table in manifest.tables {
                println!("{}: {} 行，内容校验通过", table.table, table.rows);
            }
        }
        Some("verify") if args.len() == 2 => {
            let manifest =
                get_jobs::developer_transfer::verify(&absolute(PathBuf::from(&args[1]))?).await?;
            println!(
                "私人快照校验通过：{}张业务表，保留评分、投递状态和去重占位",
                manifest.tables.len()
            );
        }
        Some("activate") if args.len() == 3 => {
            let result = get_jobs::developer_transfer::activate(
                &absolute(PathBuf::from(&args[1]))?,
                &absolute(PathBuf::from(&args[2]))?,
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        _ => bail!(
            "用法：developer_transfer export|export-full <旧MySQL.env> <私人输出.sqlite3> | verify <私人快照.sqlite3> | activate <私人快照.sqlite3> <SQLite数据目录>；需 --features developer-transfer；export-full同时保留数据库AI密钥"
        ),
    }
    Ok(())
}
fn absolute(path: PathBuf) -> Result<PathBuf> {
    Ok(if path.is_absolute() {
        path
    } else {
        std::env::current_dir()?.join(path)
    })
}
