use async_trait::async_trait;
use nodeless_core::{Item, NodeContext, NodeExecutor, NodelessError, Result};
use serde_json::{Map, Value};

pub struct MergeNode;

#[async_trait]
impl NodeExecutor for MergeNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.merge"
    }

    fn versions(&self) -> &[f64] {
        &[3.0, 3.1, 3.2]
    }

    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let params = &ctx.node.parameters;
        let mode = params
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("append");

        let out = match mode {
            "append" => input.into_iter().flatten().collect(),
            "chooseBranch" => execute_choose_branch(ctx, input)?,
            "combine" => execute_combine(ctx, &input)?,
            "sql" => {
                return Err(node_err(ctx, "Merge SQL mode is not supported in v0.1"));
            }
            other => {
                return Err(node_err(ctx, format!("Unsupported Merge mode '{other}'")));
            }
        };

        Ok(vec![out])
    }
}

fn node_err(ctx: &NodeContext<'_>, message: impl Into<String>) -> NodelessError {
    NodelessError::NodeExecution {
        node_name: ctx.node.name.clone(),
        message: message.into(),
    }
}

fn execute_choose_branch(ctx: &NodeContext<'_>, input: Vec<Vec<Item>>) -> Result<Vec<Item>> {
    let output = ctx
        .node
        .parameters
        .get("output")
        .and_then(Value::as_str)
        .unwrap_or("input1");

    match output {
        "input1" => Ok(input.into_iter().next().unwrap_or_default()),
        "input2" => Ok(input.into_iter().nth(1).unwrap_or_default()),
        "empty" => Ok(Vec::new()),
        other => Err(node_err(
            ctx,
            format!("Unsupported Merge chooseBranch output '{other}'"),
        )),
    }
}

fn execute_combine(ctx: &NodeContext<'_>, input: &[Vec<Item>]) -> Result<Vec<Item>> {
    let params = &ctx.node.parameters;
    let in0 = input.first().map(Vec::as_slice).unwrap_or(&[]);
    let in1 = input.get(1).map(Vec::as_slice).unwrap_or(&[]);

    let combine_by = params
        .get("combineBy")
        .or_else(|| params.get("combinationMode"))
        .and_then(Value::as_str)
        .unwrap_or("combineByFields");

    match combine_by {
        "combineByPosition" | "mergeByPosition" => Ok(combine_by_position(ctx, in0, in1)),
        "combineByFields" | "mergeByFields" => combine_by_fields(ctx, in0, in1),
        "combineAll" | "multiplex" => Ok(combine_all(in0, in1)),
        other => Err(node_err(
            ctx,
            format!("Unsupported Merge combineBy mode '{other}'"),
        )),
    }
}

fn combine_by_position(ctx: &NodeContext<'_>, in0: &[Item], in1: &[Item]) -> Vec<Item> {
    let include_unpaired = ctx
        .node
        .parameters
        .pointer("/options/includeUnpaired")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let len = if include_unpaired {
        in0.len().max(in1.len())
    } else {
        in0.len().min(in1.len())
    };

    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        match (in0.get(i), in1.get(i)) {
            (Some(a), Some(b)) => out.push(Item::new(merge_json(&a.json, &b.json))),
            (Some(a), None) => out.push(a.clone()),
            (None, Some(b)) => out.push(b.clone()),
            (None, None) => {}
        }
    }
    out
}

fn combine_all(in0: &[Item], in1: &[Item]) -> Vec<Item> {
    let mut out = Vec::with_capacity(in0.len() * in1.len());
    for a in in0 {
        for b in in1 {
            out.push(Item::new(merge_json(&a.json, &b.json)));
        }
    }
    out
}

fn combine_by_fields(ctx: &NodeContext<'_>, in0: &[Item], in1: &[Item]) -> Result<Vec<Item>> {
    let pairs = extract_match_fields(ctx)?;
    let join_mode = ctx
        .node
        .parameters
        .get("joinMode")
        .and_then(Value::as_str)
        .unwrap_or("keepMatches");

    let mut out = Vec::new();
    match join_mode {
        "keepMatches" => {
            for a in in0 {
                for b in in1 {
                    if items_match(a, b, &pairs) {
                        out.push(Item::new(merge_json(&a.json, &b.json)));
                    }
                }
            }
        }
        "enrichInput1" => {
            for a in in0 {
                let mut matched = false;
                for b in in1 {
                    if items_match(a, b, &pairs) {
                        matched = true;
                        out.push(Item::new(merge_json(&a.json, &b.json)));
                    }
                }
                if !matched {
                    out.push(a.clone());
                }
            }
        }
        "enrichInput2" => {
            for b in in1 {
                let mut matched = false;
                for a in in0 {
                    if items_match(a, b, &pairs) {
                        matched = true;
                        out.push(Item::new(merge_json(&a.json, &b.json)));
                    }
                }
                if !matched {
                    out.push(b.clone());
                }
            }
        }
        "keepEverything" => {
            let mut matched_in1 = vec![false; in1.len()];
            for a in in0 {
                let mut matched = false;
                for (j, b) in in1.iter().enumerate() {
                    if items_match(a, b, &pairs) {
                        matched = true;
                        matched_in1[j] = true;
                        out.push(Item::new(merge_json(&a.json, &b.json)));
                    }
                }
                if !matched {
                    out.push(a.clone());
                }
            }
            for (j, b) in in1.iter().enumerate() {
                if !matched_in1[j] {
                    out.push(b.clone());
                }
            }
        }
        "keepNonMatches" => {
            let mut matched_in0 = vec![false; in0.len()];
            let mut matched_in1 = vec![false; in1.len()];
            for (i, a) in in0.iter().enumerate() {
                for (j, b) in in1.iter().enumerate() {
                    if items_match(a, b, &pairs) {
                        matched_in0[i] = true;
                        matched_in1[j] = true;
                    }
                }
            }
            for (i, a) in in0.iter().enumerate() {
                if !matched_in0[i] {
                    out.push(a.clone());
                }
            }
            for (j, b) in in1.iter().enumerate() {
                if !matched_in1[j] {
                    out.push(b.clone());
                }
            }
        }
        other => {
            return Err(node_err(
                ctx,
                format!("Unsupported Merge joinMode '{other}'"),
            ));
        }
    }

    Ok(out)
}

fn extract_match_fields(ctx: &NodeContext<'_>) -> Result<Vec<(String, String)>> {
    let params = &ctx.node.parameters;
    let mut pairs = Vec::new();

    if let Some(values) = params
        .pointer("/mergeByFields/values")
        .and_then(Value::as_array)
    {
        for entry in values {
            let f1 = entry
                .get("field1")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let f2 = entry
                .get("field2")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if !f1.is_empty() && !f2.is_empty() {
                pairs.push((f1.to_string(), f2.to_string()));
            }
        }
    }

    if pairs.is_empty()
        && let Some(raw) = params.get("fieldsToMatchString").and_then(Value::as_str)
    {
        for field in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            pairs.push((field.to_string(), field.to_string()));
        }
    }

    if pairs.is_empty() {
        return Err(node_err(
            ctx,
            "Merge combineByFields requires 'mergeByFields.values' or 'fieldsToMatchString'",
        ));
    }

    Ok(pairs)
}

fn items_match(a: &Item, b: &Item, pairs: &[(String, String)]) -> bool {
    pairs.iter().all(|(f1, f2)| {
        matches!(
            (lookup_field(&a.json, f1), lookup_field(&b.json, f2)),
            (Some(va), Some(vb)) if values_match(va, vb)
        )
    })
}

fn lookup_field<'a>(val: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = val;
    for part in path.split('.') {
        current = current.get(part)?;
    }
    Some(current)
}

fn values_match(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    if let (Some(fa), Some(fb)) = (a.as_f64(), b.as_f64()) {
        return (fa - fb).abs() < f64::EPSILON;
    }
    false
}

fn merge_json(a: &Value, b: &Value) -> Value {
    let mut map = Map::new();
    if let Some(obj_a) = a.as_object() {
        for (k, v) in obj_a {
            map.insert(k.clone(), v.clone());
        }
    }
    if let Some(obj_b) = b.as_object() {
        for (k, v) in obj_b {
            map.insert(k.clone(), v.clone());
        }
    }
    Value::Object(map)
}
