-- AI-OPC Company OS — Complete SQLite Schema (11 tables)

CREATE TABLE IF NOT EXISTS departments (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  manager_agent_id TEXT
);

CREATE TABLE IF NOT EXISTS agents (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  title TEXT NOT NULL,
  department_id TEXT REFERENCES departments(id),
  reports_to TEXT,
  mission TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'READY',
  autonomy_level INTEGER NOT NULL DEFAULT 1,
  budget_cap_usd REAL,
  suspended_reason TEXT,
  monthly_cost_usd REAL NOT NULL DEFAULT 0,
  active INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS tools (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  description TEXT,
  risk_level TEXT NOT NULL DEFAULT 'R1',
  requires_approval INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS agent_tool_permissions (
  agent_id TEXT NOT NULL REFERENCES agents(id),
  tool_id TEXT NOT NULL REFERENCES tools(id),
  permission_level TEXT NOT NULL,
  PRIMARY KEY (agent_id, tool_id)
);

CREATE TABLE IF NOT EXISTS tasks (
  id TEXT PRIMARY KEY,
  parent_task_id TEXT,
  title TEXT NOT NULL,
  objective TEXT NOT NULL,
  assigned_to TEXT REFERENCES agents(id),
  status TEXT NOT NULL DEFAULT 'NEW',
  risk_level TEXT NOT NULL DEFAULT 'R1',
  review_needed_by_role TEXT NOT NULL DEFAULT 'none',
  internal_review_notes TEXT,
  result TEXT,
  created_by TEXT NOT NULL DEFAULT 'FOUNDER',
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
  updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
  completed_at TEXT
);

CREATE TABLE IF NOT EXISTS decision_packages (
  id TEXT PRIMARY KEY,
  task_id TEXT REFERENCES tasks(id),
  agent_id TEXT REFERENCES agents(id),
  decision_title TEXT NOT NULL,
  reason TEXT NOT NULL,
  evidence TEXT,
  risk_level TEXT NOT NULL,
  ai_recommendation TEXT,
  confidence_score REAL,
  options_json TEXT,
  tool_id TEXT,
  params_json TEXT,
  status TEXT NOT NULL DEFAULT 'PENDING',
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
  decided_at TEXT
);

-- Immutable Audit Log: application layer enforces INSERT + SELECT only (never UPDATE/DELETE)
CREATE TABLE IF NOT EXISTS audit_logs (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  agent_id TEXT,
  task_id TEXT,
  tool_id TEXT,
  action TEXT NOT NULL,
  input_payload TEXT,
  result_summary TEXT,
  risk_level TEXT,
  timestamp TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS founders (
  id TEXT PRIMARY KEY DEFAULT 'founder_1',
  email TEXT NOT NULL UNIQUE,
  password_hash TEXT NOT NULL,
  role TEXT NOT NULL DEFAULT 'founder',
  totp_secret TEXT,
  totp_enabled INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS knowledge_chunks (
  id TEXT PRIMARY KEY,
  document_id TEXT NOT NULL,
  title TEXT NOT NULL,
  content TEXT NOT NULL,
  embedding TEXT NOT NULL,
  source TEXT,
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS company_settings (
  id TEXT PRIMARY KEY DEFAULT 'singleton',
  monthly_budget_cap_usd REAL,
  llm_provider TEXT,
  gemini_api_key TEXT,
  openai_api_key TEXT,
  anthropic_api_key TEXT,
  custom_llm_url TEXT,
  custom_llm_api_key TEXT,
  orchestrator_model TEXT,
  embedding_api_key TEXT,
  temperature REAL,
  updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS system_lookups (
  id TEXT PRIMARY KEY,
  category TEXT NOT NULL,
  raw_code INTEGER NOT NULL,
  standard_key TEXT NOT NULL,
  display_name TEXT NOT NULL,
  description TEXT,
  is_active INTEGER NOT NULL DEFAULT 1,
  updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
  UNIQUE(category, raw_code)
);
