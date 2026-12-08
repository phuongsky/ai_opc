pub mod error;
pub mod postgres;
pub mod repos;
pub mod sqlite;

use std::path::Path;
use std::str::FromStr;

use chrono::Utc;
use opc_types::{Agent, AgentStatus, Department, PermissionLevel, RiskLevel, ToolDefinition};
use sqlx::postgres::PgPoolOptions;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

pub use error::{DbError, DbResult};
pub use postgres::PostgresStore;
pub use repos::*;
pub use sqlite::SqliteStore;

/// Connect to either SQLite or PostgreSQL, run migrations, and return `Repositories`.
pub async fn connect(provider: &str, database_url: &str) -> DbResult<Repositories> {
    match provider.trim().to_lowercase().as_str() {
        "sqlite" => {
            let clean = database_url.trim_start_matches("file:");
            if clean != ":memory:" && !clean.starts_with("sqlite::memory:") {
                if let Some(parent) = Path::new(clean).parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                }
            }
            let opts = if database_url.starts_with("sqlite:") {
                SqliteConnectOptions::from_str(database_url)?
            } else {
                SqliteConnectOptions::from_str(&format!("sqlite://{clean}"))?
            }
            .create_if_missing(true);

            let pool = SqlitePoolOptions::new()
                .max_connections(5)
                .connect_with(opts)
                .await?;
            let store = SqliteStore::new(pool);
            store.migrate().await?;
            Ok(store.into_repositories())
        }
        "postgresql" | "postgres" => {
            let pool = PgPoolOptions::new()
                .max_connections(10)
                .connect(database_url)
                .await?;
            let store = PostgresStore::new(pool);
            store.migrate().await?;
            Ok(store.into_repositories())
        }
        other => Err(DbError::Config(format!(
            "Unsupported DB_PROVIDER '{other}'. Supported: sqlite, postgresql"
        ))),
    }
}

/// Ensure default Founder account exists (replaces `bootstrapFounder.ts`).
pub async fn bootstrap_founder(
    repos: &Repositories,
    email: &str,
    password: &str,
) -> DbResult<FounderRecord> {
    if let Some(existing) = repos.founders.find_by_email(email).await? {
        return Ok(existing);
    }
    let hash = bcrypt::hash(password, bcrypt::DEFAULT_COST)
        .map_err(|e| DbError::Config(format!("Failed to hash founder password: {e}")))?;
    let id = if repos.founders.find_by_id("founder_1").await?.is_some() {
        format!("founder_{}", &uuid::Uuid::new_v4().to_string()[..8])
    } else {
        "founder_1".to_string()
    };
    repos
        .founders
        .create(&id, email, &hash, "founder")
        .await
}

/// Seed default departments, tools, and initial agents if empty (replaces `seed.ts`).
pub async fn seed_defaults(repos: &Repositories) -> DbResult<()> {
    let depts = repos.departments.list().await?;
    if depts.is_empty() {
        for (id, name) in [
            ("dept_exec", "Executive & Strategy"),
            ("dept_ops", "Operations"),
            ("dept_fin", "Finance & Audit"),
        ] {
            repos
                .departments
                .create(Department {
                    id: id.to_string(),
                    name: name.to_string(),
                    manager_agent_id: None,
                })
                .await?;
        }
    }

    let tools = repos.tools.list().await?;
    if tools.is_empty() {
        let default_tools = vec![
            ToolDefinition {
                id: "knowledge_search".into(),
                name: "Knowledge Base Search".into(),
                description: Some("Search company knowledge chunks".into()),
                risk_level: RiskLevel::R0,
                requires_approval: false,
            },
            ToolDefinition {
                id: "read_external_db".into(),
                name: "External DB Query (Read)".into(),
                description: Some("Read-only whitelisted external database query".into()),
                risk_level: RiskLevel::R1,
                requires_approval: false,
            },
            ToolDefinition {
                id: "generate_report".into(),
                name: "Generate Report".into(),
                description: Some("Generate analytical report file".into()),
                risk_level: RiskLevel::R1,
                requires_approval: false,
            },
            ToolDefinition {
                id: "send_notification".into(),
                name: "Send Notification".into(),
                description: Some("Send outbound message via Telegram/Email/Zalo".into()),
                risk_level: RiskLevel::R2,
                requires_approval: false,
            },
            ToolDefinition {
                id: "write_external_db".into(),
                name: "External DB Mutation (Write)".into(),
                description: Some("Mutate external business data".into()),
                risk_level: RiskLevel::R3,
                requires_approval: true,
            },
        ];
        for t in default_tools {
            repos.tools.upsert(t).await?;
        }
    }

    let agents = repos.agents.list(true).await?;
    if agents.is_empty() {
        let now = Utc::now().to_rfc3339();
        let coo = Agent {
            id: "agent_coo".into(),
            name: "AI-COO".into(),
            title: "Chief Operating Officer".into(),
            department_id: Some("dept_exec".into()),
            reports_to: Some("FOUNDER".into()),
            mission: "Decompose founder goals, coordinate department agents, and enforce governance.".into(),
            status: AgentStatus::Ready,
            autonomy_level: 4,
            budget_cap_usd: Some(50.0),
            suspended_reason: None,
            monthly_cost_usd: 0.0,
            active: Some(true),
            can_control: Some(true),
            can_view: Some(true),
            created_at: now,
        };
        repos.agents.create(coo).await?;
        for tool_id in ["knowledge_search", "read_external_db", "generate_report", "send_notification"] {
            repos
                .agents
                .set_permission("agent_coo", tool_id, PermissionLevel::L5)
                .await?;
        }
    }

    Ok(())
}
