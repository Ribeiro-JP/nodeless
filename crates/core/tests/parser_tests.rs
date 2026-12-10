use nodeless_core::{NodelessError, Workflow};

#[test]
fn parse_minimal_manual_trigger_workflow() {
    let raw = r#"{
        "name": "Minimal Workflow",
        "nodes": [
            {
                "id": "1",
                "name": "When clicking 'Execute workflow'",
                "type": "n8n-nodes-base.manualTrigger",
                "typeVersion": 1,
                "position": [0, 0],
                "parameters": {}
            }
        ],
        "connections": {},
        "settings": {
            "executionOrder": "v1"
        }
    }"#;

    let wf = Workflow::from_json_str(raw).expect("valid workflow should parse");
    assert_eq!(wf.name.as_deref(), Some("Minimal Workflow"));
    assert_eq!(wf.nodes.len(), 1);
    assert_eq!(wf.nodes[0].node_type, "n8n-nodes-base.manualTrigger");
    assert_eq!(wf.nodes[0].type_version, 1.0);
    assert_eq!(wf.settings.execution_order, "v1");
}

#[test]
fn parse_workflow_ignores_unknown_n8n_ui_fields() {
    let raw = r#"{
        "id": "wf-123",
        "name": "UI Fields",
        "active": false,
        "nodes": [
            {
                "id": "node-1",
                "name": "Start",
                "type": "n8n-nodes-base.manualTrigger",
                "typeVersion": 1,
                "position": [120, 240],
                "parameters": {},
                "webhookId": "ignored-webhook-id"
            }
        ],
        "connections": {},
        "pinData": {},
        "meta": {
            "templateCredsSetupCompleted": true,
            "instanceId": "abc"
        },
        "versionId": "v-001",
        "staticData": null,
        "tags": []
    }"#;

    let wf = Workflow::from_json_str(raw).expect("extra UI fields must be ignored");
    assert_eq!(wf.nodes.len(), 1);
    assert_eq!(wf.nodes[0].position, [120.0, 240.0]);
    assert_eq!(wf.settings.execution_order, "v1");
}

#[test]
fn parse_workflow_handles_null_output_slots_in_connections() {
    let raw = r#"{
        "name": "Null Slots",
        "nodes": [
            {
                "name": "Start",
                "type": "n8n-nodes-base.manualTrigger",
                "typeVersion": 1,
                "position": [0, 0],
                "parameters": {}
            },
            {
                "name": "Next",
                "type": "n8n-nodes-base.noOp",
                "typeVersion": 1,
                "position": [200, 0],
                "parameters": {}
            }
        ],
        "connections": {
            "Start": {
                "main": [
                    null,
                    [
                        {
                            "node": "Next",
                            "type": "main",
                            "index": 0
                        }
                    ]
                ]
            }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).expect("null output slot should become empty vec");
    let start_conns = wf
        .connections
        .get("Start")
        .expect("Start connection exists");
    assert_eq!(start_conns.main.len(), 2);
    assert!(start_conns.main[0].is_empty());
    assert_eq!(start_conns.main[1].len(), 1);
    assert_eq!(start_conns.main[1][0].node, "Next");
}

#[test]
fn parse_invalid_json_returns_invalid_json_error() {
    let err = Workflow::from_json_str("{ not valid json").expect_err("must fail on bad JSON");
    assert!(matches!(err, NodelessError::InvalidJson(_)));
}
