use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use nodeless_core::{CredentialStore, Executor, Item, Workflow, WorkflowGraph};
use nodeless_expr::QuickJsEvaluator;
use nodeless_nodes::default_registry;
use serde_json::{Value, json};

#[derive(Debug, Parser)]
#[command(
    name = "nodeless",
    version,
    about = "Lightweight headless runner for n8n workflows"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Execute a workflow JSON file
    Run {
        /// Path to the workflow JSON file
        workflow: PathBuf,
        /// Optional JSON file containing input items
        #[arg(long)]
        input: Option<PathBuf>,
        /// Optional JSON file containing credential definitions
        #[arg(long)]
        credentials: Option<PathBuf>,
        /// Environment variables exposed to $env (KEY=VALUE)
        #[arg(long = "env", value_name = "KEY=VALUE")]
        env_vars: Vec<String>,
        /// Print node execution trace to stderr
        #[arg(long)]
        trace: bool,
    },
    /// Inspect workflow nodes and check support status
    Inspect {
        /// Path to the workflow JSON file
        workflow: PathBuf,
        /// Output inspection report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Expose workflows as MCP tools over stdio (JSON-RPC 2.0)
    Mcp {
        /// Paths to workflow JSON files or directories containing *.json workflows
        #[arg(required = true)]
        workflows: Vec<PathBuf>,
        /// Optional JSON file containing credential definitions
        #[arg(long)]
        credentials: Option<PathBuf>,
        /// Environment variables exposed to $env (KEY=VALUE)
        #[arg(long = "env", value_name = "KEY=VALUE")]
        env_vars: Vec<String>,
    },
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let cli = Cli::parse();
    if let Err(err) = run_cli(cli).await {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

async fn run_cli(cli: Cli) -> Result<(), String> {
    match cli.command {
        Commands::Run {
            workflow,
            input,
            credentials,
            env_vars,
            trace,
        } => {
            let wf = load_workflow(&workflow)?;
            let graph = WorkflowGraph::from_workflow(&wf).map_err(|e| e.to_string())?;
            let initial_input = match input {
                Some(path) => Some(load_input_items(&path)?),
                None => None,
            };
            let env_map = parse_env_vars(&env_vars)?;
            let cred_store = match credentials {
                Some(path) => Some(load_credentials(&path)?),
                None => None,
            };

            let registry = default_registry();
            let evaluator = QuickJsEvaluator::new().with_env(env_map);
            let mut executor = Executor::new(&registry).with_evaluator(&evaluator);
            if let Some(ref store) = cred_store {
                executor = executor.with_credentials(store);
            }
            let result = executor
                .run(&graph, initial_input)
                .await
                .map_err(|e| e.to_string())?;

            if trace {
                for entry in &result.trace {
                    let status = if entry.disabled { " [disabled]" } else { "" };
                    eprintln!(
                        "[trace] {} ({}){} | in={} out={} | {:.3}ms",
                        entry.node_name,
                        entry.node_type,
                        status,
                        entry.input_items,
                        entry.output_items,
                        entry.duration_ms
                    );
                }
            }

            let out_json =
                serde_json::to_string_pretty(&result.output).map_err(|e| e.to_string())?;
            println!("{out_json}");
            Ok(())
        }
        Commands::Inspect { workflow, json } => {
            let wf = load_workflow(&workflow)?;
            let registry = default_registry();

            if json {
                let entries: Vec<Value> = wf
                    .nodes
                    .iter()
                    .map(|node| {
                        let supported = registry.is_supported(&node.node_type, node.type_version);
                        json!({
                            "name": node.name,
                            "type": node.node_type,
                            "typeVersion": node.type_version,
                            "disabled": node.disabled,
                            "supported": supported,
                        })
                    })
                    .collect();
                let rendered = serde_json::to_string_pretty(&entries).map_err(|e| e.to_string())?;
                println!("{rendered}");
            } else {
                for node in &wf.nodes {
                    let status = if registry.is_supported(&node.node_type, node.type_version) {
                        "supported"
                    } else {
                        "unsupported"
                    };
                    let disabled_tag = if node.disabled { " [disabled]" } else { "" };
                    println!(
                        "{} ({} v{}){} - {}",
                        node.name, node.node_type, node.type_version, disabled_tag, status
                    );
                }
            }
            Ok(())
        }
        Commands::Mcp {
            workflows,
            credentials,
            env_vars,
        } => {
            let env_map = parse_env_vars(&env_vars)?;
            let cred_store = match credentials {
                Some(path) => Some(load_credentials(&path)?),
                None => None,
            };

            let registry = default_registry();
            let evaluator = QuickJsEvaluator::new().with_env(env_map);
            let tools = nodeless_mcp::load_workflow_tools(&workflows, &registry)?;
            let mut server =
                nodeless_mcp::McpServer::new(tools, &registry).with_evaluator(&evaluator);
            if let Some(ref store) = cred_store {
                server = server.with_credentials(store);
            }

            let reader = tokio::io::BufReader::new(tokio::io::stdin());
            let writer = tokio::io::stdout();
            server
                .serve_stdio(reader, writer)
                .await
                .map_err(|e| e.to_string())
        }
    }
}

fn load_workflow(path: &Path) -> Result<Workflow, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read workflow '{}': {e}", path.display()))?;
    Workflow::from_json_str(&raw).map_err(|e| e.to_string())
}

fn load_input_items(path: &Path) -> Result<Vec<Item>, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read input '{}': {e}", path.display()))?;
    let value: Value =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid input JSON: {e}"))?;
    let items = match value {
        Value::Array(arr) => arr.into_iter().map(Item::new).collect(),
        other => vec![Item::new(other)],
    };
    Ok(items)
}

fn parse_env_vars(raw_vars: &[String]) -> Result<HashMap<String, String>, String> {
    let mut env_map = HashMap::with_capacity(raw_vars.len());
    for entry in raw_vars {
        let (key, val) = entry
            .split_once('=')
            .ok_or_else(|| format!("Invalid --env value '{entry}': expected KEY=VALUE"))?;
        if key.is_empty() {
            return Err(format!(
                "Invalid --env value '{entry}': variable name cannot be empty"
            ));
        }
        env_map.insert(key.to_string(), val.to_string());
    }
    Ok(env_map)
}

fn load_credentials(path: &Path) -> Result<CredentialStore, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read credentials '{}': {e}", path.display()))?;
    CredentialStore::from_json_str(&raw).map_err(|e| e.to_string())
}
