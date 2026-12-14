use std::collections::HashMap;

use nodeless_core::{Item, Node, NodeContext, NodeExecutor, NodelessError, Result};
use nodeless_nodes::{MergeNode, default_registry};
use serde_json::{Value, json};

fn make_merge_node(parameters: Value) -> Node {
    Node {
        id: Some("merge-1".to_string()),
        name: "Merge".to_string(),
        node_type: "n8n-nodes-base.merge".to_string(),
        type_version: 3.2,
        position: [400.0, 0.0],
        disabled: false,
        parameters,
        credentials: HashMap::new(),
        continue_on_fail: false,
        on_error: None,
    }
}

async fn run_merge(parameters: Value, inputs: Vec<Vec<Item>>) -> Result<Vec<Vec<Item>>> {
    let node = make_merge_node(parameters);
    let run_data = HashMap::new();
    let ctx = NodeContext {
        node: &node,
        initial_input: None,
        run_data: &run_data,
        evaluator: None,
        credentials: None,
        node_parents: None,
    };
    MergeNode.execute(&ctx, inputs).await
}

#[test]
fn default_registry_supports_merge_v3_and_rejects_legacy() {
    let reg = default_registry();
    for version in [3.0, 3.1, 3.2] {
        assert!(
            reg.is_supported("n8n-nodes-base.merge", version),
            "expected merge v{version} to be supported"
        );
    }
    for version in [1.0, 2.0, 4.0] {
        assert!(
            !reg.is_supported("n8n-nodes-base.merge", version),
            "expected merge v{version} to be unsupported"
        );
    }
}

#[tokio::test]
async fn merge_append_concatenates_multiple_inputs_preserving_order() {
    let in0 = vec![Item::new(json!({ "id": 1 })), Item::new(json!({ "id": 2 }))];
    let in1 = vec![Item::new(json!({ "id": 3 }))];
    let in2 = vec![Item::new(json!({ "id": 4 }))];

    let out = run_merge(json!({ "mode": "append" }), vec![in0.clone(), in1.clone()])
        .await
        .unwrap();
    assert_eq!(
        out,
        vec![vec![
            Item::new(json!({ "id": 1 })),
            Item::new(json!({ "id": 2 })),
            Item::new(json!({ "id": 3 })),
        ]]
    );

    // Omitted mode defaults to append and handles 3+ inputs
    let out3 = run_merge(json!({}), vec![in0, in1, in2]).await.unwrap();
    assert_eq!(out3[0].len(), 4);
    assert_eq!(out3[0][3].json, json!({ "id": 4 }));
}

#[tokio::test]
async fn merge_combine_by_position_zips_items_and_respects_include_unpaired() {
    let in0 = vec![
        Item::new(json!({ "id": 1, "nome": "Ana" })),
        Item::new(json!({ "id": 2, "nome": "Bruno" })),
    ];
    let in1 = vec![Item::new(json!({ "nota": 10 }))];

    let out_strict = run_merge(
        json!({
            "mode": "combine",
            "combineBy": "combineByPosition"
        }),
        vec![in0.clone(), in1.clone()],
    )
    .await
    .unwrap();
    assert_eq!(
        out_strict,
        vec![vec![Item::new(
            json!({ "id": 1, "nome": "Ana", "nota": 10 })
        )]]
    );

    let out_unpaired = run_merge(
        json!({
            "mode": "combine",
            "combineBy": "combineByPosition",
            "options": { "includeUnpaired": true }
        }),
        vec![in0, in1],
    )
    .await
    .unwrap();
    assert_eq!(
        out_unpaired,
        vec![vec![
            Item::new(json!({ "id": 1, "nome": "Ana", "nota": 10 })),
            Item::new(json!({ "id": 2, "nome": "Bruno" })),
        ]]
    );
}

#[tokio::test]
async fn merge_combine_by_fields_keep_matches_inner_join() {
    let in0 = vec![
        Item::new(json!({ "id": 1, "nome": "Ana" })),
        Item::new(json!({ "id": 2, "nome": "Bruno" })),
        Item::new(json!({ "id": 3, "nome": "Carla" })),
    ];
    let in1 = vec![
        Item::new(json!({ "userId": 2, "total": 150 })),
        Item::new(json!({ "userId": 99, "total": 50 })),
    ];

    let out = run_merge(
        json!({
            "mode": "combine",
            "combineBy": "combineByFields",
            "mergeByFields": {
                "values": [{ "field1": "id", "field2": "userId" }]
            },
            "joinMode": "keepMatches"
        }),
        vec![in0, in1],
    )
    .await
    .unwrap();
    assert_eq!(
        out,
        vec![vec![Item::new(
            json!({ "id": 2, "nome": "Bruno", "userId": 2, "total": 150 })
        )]]
    );

    // Also supports fieldsToMatchString when both inputs share the same key
    let same_key_out = run_merge(
        json!({
            "mode": "combine",
            "combineBy": "combineByFields",
            "fieldsToMatchString": "sku"
        }),
        vec![
            vec![Item::new(json!({ "sku": "A1", "qty": 2 }))],
            vec![Item::new(json!({ "sku": "A1", "price": 50 }))],
        ],
    )
    .await
    .unwrap();
    assert_eq!(
        same_key_out,
        vec![vec![Item::new(
            json!({ "sku": "A1", "qty": 2, "price": 50 })
        )]]
    );
}

#[tokio::test]
async fn merge_combine_by_fields_enrich_input1_left_join() {
    let in0 = vec![
        Item::new(json!({ "id": 1, "nome": "Ana" })),
        Item::new(json!({ "id": 2, "nome": "Bruno" })),
    ];
    let in1 = vec![Item::new(json!({ "userId": 2, "vip": true }))];

    let out = run_merge(
        json!({
            "mode": "combine",
            "combineBy": "combineByFields",
            "mergeByFields": { "values": [{ "field1": "id", "field2": "userId" }] },
            "joinMode": "enrichInput1"
        }),
        vec![in0, in1],
    )
    .await
    .unwrap();
    assert_eq!(
        out,
        vec![vec![
            Item::new(json!({ "id": 1, "nome": "Ana" })),
            Item::new(json!({ "id": 2, "nome": "Bruno", "userId": 2, "vip": true })),
        ]]
    );
}

#[tokio::test]
async fn merge_combine_by_fields_enrich_input2_right_join() {
    let in0 = vec![Item::new(json!({ "id": 2, "nome": "Bruno" }))];
    let in1 = vec![
        Item::new(json!({ "userId": 2, "vip": true })),
        Item::new(json!({ "userId": 3, "vip": false })),
    ];

    let out = run_merge(
        json!({
            "mode": "combine",
            "combineBy": "combineByFields",
            "mergeByFields": { "values": [{ "field1": "id", "field2": "userId" }] },
            "joinMode": "enrichInput2"
        }),
        vec![in0, in1],
    )
    .await
    .unwrap();
    assert_eq!(
        out,
        vec![vec![
            Item::new(json!({ "id": 2, "nome": "Bruno", "userId": 2, "vip": true })),
            Item::new(json!({ "userId": 3, "vip": false })),
        ]]
    );
}

#[tokio::test]
async fn merge_combine_by_fields_keep_everything_full_outer_join() {
    let in0 = vec![
        Item::new(json!({ "id": 1, "nome": "Ana" })),
        Item::new(json!({ "id": 2, "nome": "Bruno" })),
    ];
    let in1 = vec![
        Item::new(json!({ "userId": 2, "total": 10 })),
        Item::new(json!({ "userId": 3, "total": 30 })),
    ];

    let out = run_merge(
        json!({
            "mode": "combine",
            "combineBy": "combineByFields",
            "mergeByFields": { "values": [{ "field1": "id", "field2": "userId" }] },
            "joinMode": "keepEverything"
        }),
        vec![in0, in1],
    )
    .await
    .unwrap();
    assert_eq!(
        out,
        vec![vec![
            Item::new(json!({ "id": 1, "nome": "Ana" })),
            Item::new(json!({ "id": 2, "nome": "Bruno", "userId": 2, "total": 10 })),
            Item::new(json!({ "userId": 3, "total": 30 })),
        ]]
    );
}

#[tokio::test]
async fn merge_combine_by_fields_keep_non_matches() {
    let in0 = vec![
        Item::new(json!({ "id": 1, "nome": "Ana" })),
        Item::new(json!({ "id": 2, "nome": "Bruno" })),
    ];
    let in1 = vec![
        Item::new(json!({ "userId": 2, "total": 10 })),
        Item::new(json!({ "userId": 3, "total": 30 })),
    ];

    let out = run_merge(
        json!({
            "mode": "combine",
            "combineBy": "combineByFields",
            "mergeByFields": { "values": [{ "field1": "id", "field2": "userId" }] },
            "joinMode": "keepNonMatches"
        }),
        vec![in0, in1],
    )
    .await
    .unwrap();
    assert_eq!(
        out,
        vec![vec![
            Item::new(json!({ "id": 1, "nome": "Ana" })),
            Item::new(json!({ "userId": 3, "total": 30 })),
        ]]
    );
}

#[tokio::test]
async fn merge_combine_all_cartesian_product() {
    let in0 = vec![
        Item::new(json!({ "cor": "azul" })),
        Item::new(json!({ "cor": "verde" })),
    ];
    let in1 = vec![
        Item::new(json!({ "tam": "P" })),
        Item::new(json!({ "tam": "M" })),
    ];

    let out = run_merge(
        json!({
            "mode": "combine",
            "combineBy": "combineAll"
        }),
        vec![in0, in1],
    )
    .await
    .unwrap();
    assert_eq!(
        out,
        vec![vec![
            Item::new(json!({ "cor": "azul", "tam": "P" })),
            Item::new(json!({ "cor": "azul", "tam": "M" })),
            Item::new(json!({ "cor": "verde", "tam": "P" })),
            Item::new(json!({ "cor": "verde", "tam": "M" })),
        ]]
    );
}

#[tokio::test]
async fn merge_choose_branch_selects_input1_input2_or_empty() {
    let in0 = vec![Item::new(json!({ "from": 1 }))];
    let in1 = vec![Item::new(json!({ "from": 2 }))];

    let out1 = run_merge(
        json!({ "mode": "chooseBranch", "output": "input1" }),
        vec![in0.clone(), in1.clone()],
    )
    .await
    .unwrap();
    assert_eq!(out1, vec![in0.clone()]);

    let out2 = run_merge(
        json!({ "mode": "chooseBranch", "output": "input2" }),
        vec![in0.clone(), in1.clone()],
    )
    .await
    .unwrap();
    assert_eq!(out2, vec![in1]);

    let out_empty = run_merge(
        json!({ "mode": "chooseBranch", "output": "empty" }),
        vec![in0, vec![]],
    )
    .await
    .unwrap();
    assert_eq!(out_empty, vec![Vec::<Item>::new()]);
}

#[tokio::test]
async fn merge_sql_mode_returns_explicit_error() {
    let err = run_merge(
        json!({ "mode": "sql", "query": "SELECT * FROM input1" }),
        vec![vec![Item::empty()], vec![Item::empty()]],
    )
    .await
    .unwrap_err();
    assert!(matches!(err, NodelessError::NodeExecution { .. }));
}
