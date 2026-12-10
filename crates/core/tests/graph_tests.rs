use nodeless_core::{NodelessError, Workflow, WorkflowGraph};

#[test]
fn build_graph_resolves_names_and_edges() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            { "name": "A", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [200, 0] },
            { "name": "B", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [400, 0] }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "A", "type": "main", "index": 0 }]] },
            "A": { "main": [[{ "node": "B", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();

    let start_idx = graph.index_of("Start").unwrap();
    let a_idx = graph.index_of("A").unwrap();
    let b_idx = graph.index_of("B").unwrap();

    assert_eq!(graph.start_nodes, vec![start_idx]);
    assert_eq!(graph.outgoing[start_idx][0][0].target_node, a_idx);
    assert_eq!(graph.outgoing[a_idx][0][0].target_node, b_idx);
    assert_eq!(graph.node(b_idx).name, "B");
}

#[test]
fn build_graph_rejects_duplicate_node_names() {
    let raw = r#"{
        "nodes": [
            { "name": "Dup", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] },
            { "name": "Dup", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [200, 0] }
        ],
        "connections": {}
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let err = WorkflowGraph::from_workflow(&wf).expect_err("duplicate names must fail");
    assert!(matches!(err, NodelessError::DuplicateNodeName(name) if name == "Dup"));
}

#[test]
fn build_graph_rejects_unknown_connection_target() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] }
        ],
        "connections": {
            "Start": { "main": [[{ "node": "Ghost", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let err = WorkflowGraph::from_workflow(&wf).expect_err("unknown target must fail");
    assert!(matches!(
        err,
        NodelessError::UnknownConnectionTarget { from, to } if from == "Start" && to == "Ghost"
    ));
}

#[test]
fn build_graph_rejects_unknown_connection_source() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 0] }
        ],
        "connections": {
            "Phantom": { "main": [[{ "node": "Start", "type": "main", "index": 0 }]] }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let err = WorkflowGraph::from_workflow(&wf).expect_err("unknown source must fail");
    assert!(matches!(err, NodelessError::UnknownConnectionSource(src) if src == "Phantom"));
}

#[test]
fn build_graph_rejects_workflow_without_start_node() {
    let raw = r#"{
        "nodes": [],
        "connections": {}
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let err = WorkflowGraph::from_workflow(&wf).expect_err("empty workflow has no start node");
    assert!(matches!(err, NodelessError::NoStartNode));
}

#[test]
fn build_graph_orders_branches_by_y_position_for_v1() {
    let raw = r#"{
        "nodes": [
            { "name": "Start", "type": "n8n-nodes-base.manualTrigger", "typeVersion": 1, "position": [0, 200] },
            { "name": "Lower", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [300, 400] },
            { "name": "Upper", "type": "n8n-nodes-base.noOp", "typeVersion": 1, "position": [300, 100] }
        ],
        "connections": {
            "Start": {
                "main": [[
                    { "node": "Lower", "type": "main", "index": 0 },
                    { "node": "Upper", "type": "main", "index": 0 }
                ]]
            }
        }
    }"#;

    let wf = Workflow::from_json_str(raw).unwrap();
    let graph = WorkflowGraph::from_workflow(&wf).unwrap();
    let start_idx = graph.index_of("Start").unwrap();
    let upper_idx = graph.index_of("Upper").unwrap();
    let lower_idx = graph.index_of("Lower").unwrap();

    let targets: Vec<usize> = graph.outgoing[start_idx][0]
        .iter()
        .map(|edge| edge.target_node)
        .collect();
    assert_eq!(targets, vec![upper_idx, lower_idx]);
}
