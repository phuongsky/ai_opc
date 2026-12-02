-- AI-OPC Company OS — Complete PostgreSQL Schema (11 tables)

CREATE TABLE IF NOT EXISTS departments (
  id VARCHAR(50) PRIMARY KEY,
  name VARCHAR(100) NOT NULL,
  manager_agent_id VARCHAR(50)
);

CREATE TABLE IF NOT EXISTS agents (
  id VARCHAR(50) PRIMARY KEY,
  name VARCHAR(100) NOT NULL,
  title VARCHAR(100) NOT NULL,
  department_id VARCHAR(50) REFERENCES departments(id),
  reports_to VARCHAR(50),
  mission TEXT NOT NULL,
  status VARCHAR(30) NOT NULL DEFAULT 'READY',
  autonomy_level INTEGER NOT NULL DEFAULT 1,
  budget_cap_usd DOUBLE PRECISION,
  suspended_reason TEXT,
  monthly_cost_usd DOUBLE PRECISION NOT NULL DEFAULT 0,
  active BOOLEAN NOT NULL DEFAULT TRUE,
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP::TEXT
);

CREATE TABLE IF NOT EXISTS tools (
  id VARCHAR(50) PRIMARY KEY,
  name VARCHAR(100) NOT NULL,
  description TEXT,
  risk_level VARCHAR(10) NOT NULL DEFAULT 'R1',
  requires_approval BOOLEAN NOT NULL DEFAULT FALSE
);

CREATE TABLE IF NOT EXISTS agent_tool_permissions (
  agent_id VARCHAR(50) NOT NULL REFERENCES agents(id),
  tool_id VARCHAR(50) NOT NULL REFERENCES tools(id),
  permission_level VARCHAR(10) NOT NULL,
  PRIMARY KEY (agent_id, tool_id)
);

CREATE TABLE IF NOT EXISTS tasks (
  id VARCHAR(50) PRIMARY KEY,
  parent_task_id VARCHAR(50),
  title VARCHAR(255) NOT NULL,
  objective TEXT NOT NULL,
  assigned_to VARCHAR(50) REFERENCES agents(id),
  status VARCHAR(30) NOT NULL DEFAULT 'NEW',
  risk_level VARCHAR(10) NOT NULL DEFAULT 'R1',
  review_needed_by_role VARCHAR(30) NOT NULL DEFAULT 'none',
  internal_review_notes TEXT,
  result TEXT,
  created_by VARCHAR(50) NOT NULL DEFAULT 'FOUNDER',
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP::TEXT,
  updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP::TEXT,
  completed_at TEXT
);

CREATE TABLE IF NOT EXISTS decision_packages (
  id VARCHAR(50) PRIMARY KEY,
  task_id VARCHAR(50) REFERENCES tasks(id),
  agent_id VARCHAR(50) REFERENCES agents(id),
  decision_title VARCHAR(255) NOT NULL,
  reason TEXT NOT NULL,
  evidence TEXT,
  risk_level VARCHAR(10) NOT NULL,
  ai_recommendation TEXT,
  confidence_score DOUBLE PRECISION,
  options_json TEXT,
  tool_id VARCHAR(50),
  params_json TEXT,
  status VARCHAR(20) NOT NULL DEFAULT 'PENDING',
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP::TEXT,
  decided_at TEXT
);

-- Immutable Audit Log: only INSERT and SELECT are permitted
CREATE TABLE IF NOT EXISTS audit_logs (
  id BIGSERIAL PRIMARY KEY,
  agent_id VARCHAR(50),
  task_id VARCHAR(50),
  tool_id VARCHAR(50),
  action VARCHAR(100) NOT NULL,
  input_payload TEXT,
  result_summary TEXT,
  risk_level VARCHAR(10),
  timestamp TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP::TEXT
);

CREATE TABLE IF NOT EXISTS founders (
  id VARCHAR(50) PRIMARY KEY DEFAULT 'founder_1',
  email VARCHAR(255) NOT NULL UNIQUE,
  password_hash TEXT NOT NULL,
  role VARCHAR(30) NOT NULL DEFAULT 'founder',
  totp_secret TEXT,
  totp_enabled BOOLEAN NOT NULL DEFAULT FALSE,
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP::TEXT
);

CREATE TABLE IF NOT EXISTS knowledge_chunks (
  id VARCHAR(64) PRIMARY KEY,
  document_id VARCHAR(64) NOT NULL,
  title VARCHAR(255) NOT NULL,
  content TEXT NOT NULL,
  embedding TEXT NOT NULL,
  source TEXT,
  created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP::TEXT
);

CREATE TABLE IF NOT EXISTS company_settings (
  id VARCHAR(50) PRIMARY KEY DEFAULT 'singleton',
  monthly_budget_cap_usd DOUBLE PRECISION,
  llm_provider VARCHAR(50),
  gemini_api_key TEXT,
  openai_api_key TEXT,
  anthropic_api_key TEXT,
  custom_llm_url TEXT,
  custom_llm_api_key TEXT,
  orchestrator_model VARCHAR(100),
  embedding_api_key TEXT,
  temperature DOUBLE PRECISION,
  updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP::TEXT
);

CREATE TABLE IF NOT EXISTS system_lookups (
  id VARCHAR(64) PRIMARY KEY,
  category VARCHAR(100) NOT NULL,
  raw_code INTEGER NOT NULL,
  standard_key VARCHAR(100) NOT NULL,
  display_name VARCHAR(255) NOT NULL,
  description TEXT,
  is_active BOOLEAN NOT NULL DEFAULT TRUE,
  updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP::TEXT,
  UNIQUE(category, raw_code)
);
