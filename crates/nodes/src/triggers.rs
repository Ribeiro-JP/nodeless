use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use nodeless_core::{Item, NodeContext, NodeExecutor, Result};
use serde_json::json;

pub struct WebhookNode;

#[async_trait]
impl NodeExecutor for WebhookNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.webhook"
    }

    fn versions(&self) -> &[f64] {
        &[1.0, 1.1, 2.0, 2.1]
    }

    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        _input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let items = match ctx.initial_input {
            Some(initial) => initial
                .iter()
                .map(|item| {
                    let has_body = item
                        .json
                        .as_object()
                        .is_some_and(|m| m.contains_key("body"));
                    if has_body {
                        item.clone()
                    } else {
                        Item::new(json!({
                            "headers": {},
                            "params": {},
                            "query": {},
                            "body": item.json.clone(),
                        }))
                    }
                })
                .collect(),
            None => vec![Item::new(json!({
                "headers": {},
                "params": {},
                "query": {},
                "body": {},
            }))],
        };
        Ok(vec![items])
    }
}

pub struct ScheduleTriggerNode;

#[async_trait]
impl NodeExecutor for ScheduleTriggerNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.scheduleTrigger"
    }

    fn versions(&self) -> &[f64] {
        &[1.0, 1.1, 1.2, 1.3]
    }

    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        _input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let items = match ctx.initial_input {
            Some(initial) => initial.to_vec(),
            None => {
                let dur = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or(Duration::ZERO);
                vec![Item::new(json!({
                    "timestamp": format_utc_iso(dur),
                }))]
            }
        };
        Ok(vec![items])
    }
}

pub struct ExecuteWorkflowTriggerNode;

#[async_trait]
impl NodeExecutor for ExecuteWorkflowTriggerNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.executeWorkflowTrigger"
    }

    fn versions(&self) -> &[f64] {
        &[1.0, 1.1]
    }

    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        _input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let items = match ctx.initial_input {
            Some(initial) => initial.to_vec(),
            None => vec![Item::empty()],
        };
        Ok(vec![items])
    }
}

fn format_utc_iso(dur: Duration) -> String {
    let total_secs = dur.as_secs() as i64;
    let millis = dur.subsec_millis();
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400);

    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Howard Hinnant civil-from-days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if month <= 2 { 1 } else { 0 };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}
