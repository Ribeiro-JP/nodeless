use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use nodeless_core::{
    CredentialStore, Executor, ExprEvaluator, Item, NodeRegistry, Workflow, WorkflowGraph,
};
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt};

pub struct WorkflowTool {
    pub name: String,
    pub description: String,
    pub graph: WorkflowGraph,
}

pub fn sanitize_tool_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_underscore = false;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
            last_underscore = ch == '_';
        } else if !last_underscore {
            out.push('_');
            last_underscore = true;
        }
    }

    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "workflow".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn load_workflow_tools(
    paths: &[PathBuf],
    registry: &NodeRegistry,
) -> Result<Vec<WorkflowTool>, String> {
    if paths.is_empty() {
        return Err("At least one workflow path or directory must be provided".to_string());
    }

    let files = collect_workflow_files(paths)?;
    if files.is_empty() {
        return Err("No *.json workflow files found in provided paths".to_string());
    }

    let executor = Executor::new(registry);
    let mut tools = Vec::with_capacity(files.len());
    let mut seen_names = HashSet::with_capacity(files.len());

    for file_path in files {
        let raw = fs::read_to_string(&file_path)
            .map_err(|e| format!("Failed to read workflow '{}': {e}", file_path.display()))?;
        let wf = Workflow::from_json_str(&raw)
            .map_err(|e| format!("Invalid workflow '{}': {e}", file_path.display()))?;
        let graph = WorkflowGraph::from_workflow(&wf)
            .map_err(|e| format!("Invalid graph in '{}': {e}", file_path.display()))?;
        executor
            .validate(&graph)
            .map_err(|e| format!("Unsupported workflow '{}': {e}", file_path.display()))?;

        let raw_name = wf
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| file_path.file_stem().and_then(|s| s.to_str()))
            .unwrap_or("workflow");
        let name = sanitize_tool_name(raw_name);
        if !seen_names.insert(name.clone()) {
            return Err(format!(
                "Duplicate MCP tool name '{name}' (from '{}')",
                file_path.display()
            ));
        }

        let description = format!(
            "Execute n8n workflow '{}' ({} nodes)",
            raw_name,
            wf.nodes.len()
        );
        tools.push(WorkflowTool {
            name,
            description,
            graph,
        });
    }

    Ok(tools)
}

fn collect_workflow_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for path in paths {
        if path.is_dir() {
            let entries = fs::read_dir(path)
                .map_err(|e| format!("Failed to read directory '{}': {e}", path.display()))?;
            let mut dir_files: Vec<PathBuf> = Vec::new();
            for entry in entries {
                let entry = entry.map_err(|e| {
                    format!(
                        "Failed to read directory entry in '{}': {e}",
                        path.display()
                    )
                })?;
                let p = entry.path();
                if p.is_file() && is_json_file(&p) {
                    dir_files.push(p);
                }
            }
            dir_files.sort();
            files.extend(dir_files);
        } else {
            files.push(path.clone());
        }
    }
    Ok(files)
}

fn is_json_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
}

pub struct McpServer<'a> {
    tools: Vec<WorkflowTool>,
    registry: &'a NodeRegistry,
    evaluator: Option<&'a dyn ExprEvaluator>,
    credentials: Option<&'a CredentialStore>,
}

impl<'a> McpServer<'a> {
    pub fn new(tools: Vec<WorkflowTool>, registry: &'a NodeRegistry) -> Self {
        Self {
            tools,
            registry,
            evaluator: None,
            credentials: None,
        }
    }

    pub fn with_evaluator(mut self, evaluator: &'a dyn ExprEvaluator) -> Self {
        self.evaluator = Some(evaluator);
        self
    }

    pub fn with_credentials(mut self, credentials: &'a CredentialStore) -> Self {
        self.credentials = Some(credentials);
        self
    }

    pub async fn handle_line(&self, line: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }

        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                return Some(jsonrpc_error(
                    Value::Null,
                    -32700,
                    format!("Parse error: {err}"),
                ));
            }
        };

        let Some(id) = req.get("id").cloned() else {
            // JSON-RPC notifications have no "id" and must not receive a response.
            return None;
        };

        let Some(method) = req.get("method").and_then(Value::as_str) else {
            return Some(jsonrpc_error(
                id,
                -32600,
                "Invalid Request: missing 'method'",
            ));
        };

        let resp = match method {
            "initialize" => self.handle_initialize(&req, id),
            "ping" => jsonrpc_ok(id, json!({})),
            "tools/list" => self.handle_tools_list(id),
            "tools/call" => self.handle_tools_call(&req, id).await,
            other => jsonrpc_error(id, -32601, format!("Method not found: '{other}'")),
        };

        Some(resp)
    }

    pub async fn serve_stdio<R, W>(&self, mut reader: R, mut writer: W) -> std::io::Result<()>
    where
        R: AsyncBufRead + Unpin,
        W: AsyncWrite + Unpin,
    {
        let mut line = String::new();
        loop {
            line.clear();
            let bytes = reader.read_line(&mut line).await?;
            if bytes == 0 {
                break;
            }
            if let Some(resp) = self.handle_line(&line).await {
                writer.write_all(resp.as_bytes()).await?;
                writer.write_all(b"\n").await?;
                writer.flush().await?;
            }
        }
        Ok(())
    }

    fn handle_initialize(&self, req: &Value, id: Value) -> String {
        let proto = req
            .pointer("/params/protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or("2024-11-05");

        jsonrpc_ok(
            id,
            json!({
                "protocolVersion": proto,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "nodeless",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        )
    }

    fn handle_tools_list(&self, id: Value) -> String {
        let tools_json: Vec<Value> = self
            .tools
            .iter()
            .map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.description,
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "items": {
                                "type": "array",
                                "description": "Optional list of input item objects for multi-item workflows",
                                "items": { "type": "object" }
                            }
                        },
                        "additionalProperties": true
                    }
                })
            })
            .collect();

        jsonrpc_ok(id, json!({ "tools": tools_json }))
    }

    async fn handle_tools_call(&self, req: &Value, id: Value) -> String {
        let Some(tool_name) = req.pointer("/params/name").and_then(Value::as_str) else {
            return jsonrpc_error(id, -32602, "Invalid params: missing tool 'name'");
        };

        let Some(tool) = self.tools.iter().find(|t| t.name == tool_name) else {
            return jsonrpc_error(id, -32602, format!("Unknown tool: '{tool_name}'"));
        };

        let initial_input = parse_call_arguments(req.pointer("/params/arguments"));
        let mut executor = Executor::new(self.registry);
        if let Some(eval) = self.evaluator {
            executor = executor.with_evaluator(eval);
        }
        if let Some(creds) = self.credentials {
            executor = executor.with_credentials(creds);
        }

        match executor.run(&tool.graph, initial_input).await {
            Ok(result) => match serde_json::to_string(&result.output) {
                Ok(out_text) => jsonrpc_ok(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": out_text }],
                        "isError": false
                    }),
                ),
                Err(err) => jsonrpc_ok(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": format!("Output serialization error: {err}") }],
                        "isError": true
                    }),
                ),
            },
            Err(err) => jsonrpc_ok(
                id,
                json!({
                    "content": [{ "type": "text", "text": format!("Workflow execution error: {err}") }],
                    "isError": true
                }),
            ),
        }
    }
}

fn parse_call_arguments(args: Option<&Value>) -> Option<Vec<Item>> {
    match args {
        None | Some(Value::Null) => None,
        Some(Value::Object(map)) if map.is_empty() => None,
        Some(Value::Object(map))
            if map.len() == 1 && map.get("items").is_some_and(Value::is_array) =>
        {
            let arr = map.get("items")?.as_array()?;
            Some(arr.iter().cloned().map(Item::new).collect())
        }
        Some(Value::Array(arr)) => Some(arr.iter().cloned().map(Item::new).collect()),
        Some(other) => Some(vec![Item::new(other.clone())]),
    }
}

fn jsonrpc_ok(id: Value, result: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
    .to_string()
}

fn jsonrpc_error(id: Value, code: i64, message: impl Into<String>) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
        }
    })
    .to_string()
}
