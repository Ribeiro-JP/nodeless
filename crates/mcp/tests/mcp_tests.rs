use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use nodeless_core::{Workflow, WorkflowGraph};
use nodeless_expr::QuickJsEvaluator;
use nodeless_mcp::{McpServer, WorkflowTool, load_workflow_tools, sanitize_tool_name};
use nodeless_nodes::default_registry;
use serde_json::{Value, json};
use tokio::io::BufReader;

fn fixture_path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn tool_from_str(name: &str, desc: &str, raw_wf: &str) -> WorkflowTool {
    let wf = Workflow::from_json_str(raw_wf).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    WorkflowTool {
        name: name.to_string(),
        description: desc.to_string(),
        graph,
    }
}

#[tokio::test]
async fn mcp_initialize_returns_protocol_capabilities_and_server_info() {
    let reg = default_registry();
    let server = McpServer::new(Vec::new(), &reg);

    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "test-client", "version": "1.0" }
        }
    });

    let raw_resp = server
        .handle_line(&req.to_string())
        .await
        .expect("initialize must return response");
    let resp: Value = serde_json::from_str(&raw_resp).unwrap();

    assert_eq!(resp["jsonrpc"], "2.0");
    assert_eq!(resp["id"], 1);
    assert_eq!(resp["result"]["protocolVersion"], "2024-11-05");
    assert!(resp["result"]["capabilities"]["tools"].is_object());
    assert_eq!(resp["result"]["serverInfo"]["name"], "nodeless");
}

#[tokio::test]
async fn mcp_notifications_produce_no_response_and_ping_returns_empty_object() {
    let reg = default_registry();
    let server = McpServer::new(Vec::new(), &reg);

    assert!(
        server
            .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .await
            .is_none()
    );

    let raw_pong = server
        .handle_line(r#"{"jsonrpc":"2.0","id":"p1","method":"ping"}"#)
        .await
        .expect("ping must return response");
    let pong: Value = serde_json::from_str(&raw_pong).unwrap();
    assert_eq!(pong["id"], "p1");
    assert_eq!(pong["result"], json!({}));
}

#[tokio::test]
async fn mcp_tools_list_returns_sanitized_names_descriptions_and_schemas() {
    assert_eq!(
        sanitize_tool_name("04 Expressions Set!"),
        "04_Expressions_Set"
    );
    assert_eq!(sanitize_tool_name("  hello--world  "), "hello--world");
    assert_eq!(sanitize_tool_name("!!!"), "workflow");

    let reg = default_registry();
    let wf_raw = fs::read_to_string(fixture_path(
        "tests/conformance/01_manual_noop/workflow.json",
    ))
    .unwrap();
    let tool = tool_from_str("manual_noop", "Runs manual noop workflow", &wf_raw);
    let server = McpServer::new(vec![tool], &reg);

    let raw_resp = server
        .handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#)
        .await
        .unwrap();
    let resp: Value = serde_json::from_str(&raw_resp).unwrap();

    let tools = resp["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0]["name"], "manual_noop");
    assert_eq!(tools[0]["description"], "Runs manual noop workflow");
    assert_eq!(tools[0]["inputSchema"]["type"], "object");
}

#[tokio::test]
async fn mcp_tools_call_executes_workflow_with_object_arguments() {
    let reg = default_registry();
    let mut env = HashMap::new();
    env.insert("TAG".to_string(), "PROD".to_string());
    let eval = QuickJsEvaluator::new().with_env(env);

    let tool = tool_from_str(
        "upper_tag",
        "Uppercases name and appends TAG",
        r#"{
            "nodes": [
                { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
                {
                    "name": "Set",
                    "type": "n8n-nodes-base.set",
                    "typeVersion": 3.5,
                    "position": [224, 0],
                    "parameters": {
                        "assignments": {
                            "assignments": [
                                { "id": "1", "name": "resultado", "value": "={{ $json.nome.toUpperCase() }}-{{ $env.TAG }}", "type": "string" }
                            ]
                        }
                    }
                }
            ],
            "connections": {
                "Start": { "main": [[{ "node": "Set", "type": "main", "index": 0 }]] }
            }
        }"#,
    );

    let server = McpServer::new(vec![tool], &reg).with_evaluator(&eval);
    let req = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "upper_tag",
            "arguments": { "nome": "ana" }
        }
    });

    let raw_resp = server.handle_line(&req.to_string()).await.unwrap();
    let resp: Value = serde_json::from_str(&raw_resp).unwrap();
    assert_eq!(resp["id"], 3);
    assert_eq!(resp["result"]["isError"], false);
    assert_eq!(resp["result"]["content"][0]["type"], "text");

    let text = resp["result"]["content"][0]["text"].as_str().unwrap();
    let items: Value = serde_json::from_str(text).unwrap();
    assert_eq!(
        items,
        json!([{ "json": { "resultado": "ANA-PROD" }, "pairedItem": 0 }])
    );
}

#[tokio::test]
async fn mcp_tools_call_supports_items_array_and_empty_arguments() {
    let reg = default_registry();
    let eval = QuickJsEvaluator::new();

    let noop_raw = fs::read_to_string(fixture_path(
        "tests/conformance/01_manual_noop/workflow.json",
    ))
    .unwrap();
    let tools = vec![tool_from_str("manual_noop", "NoOp", &noop_raw)];
    let server = McpServer::new(tools, &reg).with_evaluator(&eval);

    let req_items = json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {
            "name": "manual_noop",
            "arguments": { "items": [{ "n": 2 }, { "n": 5 }] }
        }
    });
    let resp_items: Value =
        serde_json::from_str(&server.handle_line(&req_items.to_string()).await.unwrap()).unwrap();
    let parsed_items: Value =
        serde_json::from_str(resp_items["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        parsed_items,
        json!([{ "json": { "n": 2 } }, { "json": { "n": 5 } }])
    );

    let req_empty = json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": "manual_noop",
            "arguments": {}
        }
    });
    let resp_empty: Value =
        serde_json::from_str(&server.handle_line(&req_empty.to_string()).await.unwrap()).unwrap();
    let parsed_empty: Value =
        serde_json::from_str(resp_empty["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(parsed_empty, json!([{ "json": {} }]));
}

#[tokio::test]
async fn mcp_tools_call_workflow_failure_returns_is_error_true_and_keeps_server_alive() {
    let reg = default_registry();
    let eval = QuickJsEvaluator::new();

    let failing = tool_from_str(
        "failing_tool",
        "Fails cleanly",
        r#"{
            "nodes": [
                { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
                {
                    "name": "Boom",
                    "type": "n8n-nodes-base.code",
                    "typeVersion": 2,
                    "position": [224, 0],
                    "parameters": {
                        "mode": "runOnceForAllItems",
                        "jsCode": "throw new Error('falha controlada');"
                    }
                }
            ],
            "connections": {
                "Start": { "main": [[{ "node": "Boom", "type": "main", "index": 0 }]] }
            }
        }"#,
    );

    let server = McpServer::new(vec![failing], &reg).with_evaluator(&eval);
    let call_req = json!({
        "jsonrpc": "2.0",
        "id": 6,
        "method": "tools/call",
        "params": { "name": "failing_tool", "arguments": {} }
    });
    let resp: Value =
        serde_json::from_str(&server.handle_line(&call_req.to_string()).await.unwrap()).unwrap();
    assert_eq!(resp["result"]["isError"], true);
    assert!(
        resp["result"]["content"][0]["text"]
            .as_str()
            .is_some_and(|s| s.contains("falha controlada"))
    );

    // Server stays alive and responds to subsequent requests
    let pong: Value = serde_json::from_str(
        &server
            .handle_line(r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(pong["result"], json!({}));
}

#[tokio::test]
async fn mcp_tools_call_unknown_tool_returns_invalid_params_error() {
    let reg = default_registry();
    let server = McpServer::new(Vec::new(), &reg);

    let req = json!({
        "jsonrpc": "2.0",
        "id": 8,
        "method": "tools/call",
        "params": { "name": "nao_existe", "arguments": {} }
    });
    let resp: Value =
        serde_json::from_str(&server.handle_line(&req.to_string()).await.unwrap()).unwrap();
    assert_eq!(resp["id"], 8);
    assert_eq!(resp["error"]["code"], -32602);
}

#[tokio::test]
async fn mcp_unknown_method_and_invalid_json_return_jsonrpc_errors() {
    let reg = default_registry();
    let server = McpServer::new(Vec::new(), &reg);

    let method_resp: Value = serde_json::from_str(
        &server
            .handle_line(r#"{"jsonrpc":"2.0","id":9,"method":"foo/bar"}"#)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(method_resp["id"], 9);
    assert_eq!(method_resp["error"]["code"], -32601);

    let parse_resp: Value =
        serde_json::from_str(&server.handle_line("{ invalid json").await.unwrap()).unwrap();
    assert_eq!(parse_resp["error"]["code"], -32700);
}

#[test]
fn mcp_load_workflow_tools_supports_directory_and_rejects_duplicates_or_unsupported() {
    let reg = default_registry();
    let base = std::env::temp_dir().join("nodeless_mcp_test_dir");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();

    let wf_a = base.join("alpha.json");
    let wf_b = base.join("beta.json");
    let min_wf = |name: &str, node_type: &str| {
        json!({
            "name": name,
            "nodes": [
                { "name": "Start", "type": node_type, "typeVersion": 1, "position": [0, 0] }
            ],
            "connections": {}
        })
        .to_string()
    };

    fs::write(&wf_a, min_wf("Tool Alpha", "n8n-nodes-base.manualTrigger")).unwrap();
    fs::write(&wf_b, min_wf("Tool Beta", "n8n-nodes-base.manualTrigger")).unwrap();

    let tools = load_workflow_tools(std::slice::from_ref(&base), &reg).unwrap();
    assert_eq!(tools.len(), 2);
    assert_eq!(tools[0].name, "Tool_Alpha");
    assert_eq!(tools[1].name, "Tool_Beta");

    // Duplicate sanitized name fails early
    fs::write(&wf_b, min_wf("Tool Alpha", "n8n-nodes-base.manualTrigger")).unwrap();
    assert!(load_workflow_tools(std::slice::from_ref(&base), &reg).is_err());

    // Unsupported node fails early
    fs::write(&wf_b, min_wf("Tool Beta", "n8n-nodes-base.unsupportedNode")).unwrap();
    assert!(load_workflow_tools(std::slice::from_ref(&base), &reg).is_err());

    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn mcp_serve_stdio_handles_full_session_over_async_streams() {
    let reg = default_registry();
    let eval = QuickJsEvaluator::new();
    let noop_raw = fs::read_to_string(fixture_path(
        "tests/conformance/01_manual_noop/workflow.json",
    ))
    .unwrap();
    let server = McpServer::new(vec![tool_from_str("manual_noop", "NoOp", &noop_raw)], &reg)
        .with_evaluator(&eval);

    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\"}}\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"manual_noop\",\"arguments\":{\"hello\":\"mcp\"}}}\n",
    );

    let reader = BufReader::new(Cursor::new(input.as_bytes()));
    let mut output = Vec::new();
    server.serve_stdio(reader, &mut output).await.unwrap();

    let stdout_str = String::from_utf8(output).unwrap();
    let lines: Vec<&str> = stdout_str.lines().collect();
    assert_eq!(lines.len(), 3, "expected 3 responses, got: {stdout_str}");

    let r1: Value = serde_json::from_str(lines[0]).unwrap();
    let r2: Value = serde_json::from_str(lines[1]).unwrap();
    let r3: Value = serde_json::from_str(lines[2]).unwrap();
    assert_eq!(r1["id"], 1);
    assert_eq!(r2["result"]["tools"][0]["name"], "manual_noop");
    assert_eq!(r3["result"]["isError"], false);
    let out_items: Value =
        serde_json::from_str(r3["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(out_items, json!([{ "json": { "hello": "mcp" } }]));
}
