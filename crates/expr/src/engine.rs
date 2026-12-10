use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Instant;

use nodeless_core::{EvalContext, ExprEvaluator, NodelessError, Result};
use rquickjs::{CatchResultExt, Context, Function, Runtime};
use serde_json::{Value, json};

use crate::template::{ParsedTemplate, TemplatePart, parse_template};

const SETUP_JS: &str = r#"
globalThis.__nodeless_eval = function(exprSource, payloadJson) {
    const payload = JSON.parse(payloadJson);
    const items = payload.items || [];
    const itemIndex = payload.itemIndex || 0;
    const runData = payload.runData || {};
    const $env = payload.env || {};
    const currentItem = items[itemIndex] || { json: {} };
    const $json = currentItem.json !== undefined ? currentItem.json : {};
    const $itemIndex = itemIndex;
    const $input = {
        item: currentItem,
        all: () => items,
        first: () => items[0],
        last: () => items[items.length - 1],
    };
    const $ = (nodeName) => {
        const nodeOutputs = runData[nodeName];
        const list = (nodeOutputs && nodeOutputs[0]) ? nodeOutputs[0] : [];
        const pairedIdx = (currentItem.pairedItem !== undefined && currentItem.pairedItem !== null)
            ? currentItem.pairedItem
            : itemIndex;
        return {
            item: list[pairedIdx],
            all: () => list,
            first: () => list[0],
            last: () => list[list.length - 1],
        };
    };
    const fn = new Function(
        "$json",
        "$itemIndex",
        "$input",
        "$",
        "$env",
        "return (" + exprSource + ");"
    );
    const res = fn($json, $itemIndex, $input, $, $env);
    if (res === undefined) {
        return "null";
    }
    return JSON.stringify(res);
};
"#;

struct EvalRequest {
    expr: String,
    payload_json: String,
    max_execution_ms: u64,
    reply: mpsc::Sender<Result<Value>>,
}

struct WorkerHandle {
    tx: mpsc::Sender<EvalRequest>,
}

pub struct QuickJsEvaluator {
    default_env: HashMap<String, String>,
    max_execution_ms: u64,
    worker: Mutex<Option<WorkerHandle>>,
}

impl Default for QuickJsEvaluator {
    fn default() -> Self {
        Self::new()
    }
}

impl QuickJsEvaluator {
    pub fn new() -> Self {
        Self {
            default_env: HashMap::new(),
            max_execution_ms: 1000,
            worker: Mutex::new(None),
        }
    }

    pub fn with_env(mut self, env: HashMap<String, String>) -> Self {
        self.default_env = env;
        self
    }

    pub fn with_max_execution_ms(mut self, max_ms: u64) -> Self {
        self.max_execution_ms = max_ms;
        self
    }

    fn eval_js(&self, expr: &str, payload_json: &str) -> Result<Value> {
        let tx = {
            let mut guard = self
                .worker
                .lock()
                .map_err(|_| NodelessError::ExpressionError {
                    expression: expr.to_string(),
                    message: "Expression worker lock poisoned".to_string(),
                })?;
            if guard.is_none() {
                *guard = Some(spawn_worker()?);
            }
            guard.as_ref().expect("worker initialized").tx.clone()
        };

        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(EvalRequest {
            expr: expr.to_string(),
            payload_json: payload_json.to_string(),
            max_execution_ms: self.max_execution_ms,
            reply: reply_tx,
        })
        .map_err(|_| NodelessError::ExpressionError {
            expression: expr.to_string(),
            message: "Expression worker terminated unexpectedly".to_string(),
        })?;

        reply_rx
            .recv()
            .map_err(|_| NodelessError::ExpressionError {
                expression: expr.to_string(),
                message: "Expression worker closed reply channel".to_string(),
            })?
    }
}

impl ExprEvaluator for QuickJsEvaluator {
    fn eval_value(&self, value: &Value, ctx: &EvalContext<'_>) -> Result<Value> {
        let Value::String(raw) = value else {
            return Ok(value.clone());
        };

        match parse_template(raw)? {
            ParsedTemplate::Literal(lit) => Ok(Value::String(lit)),
            ParsedTemplate::SingleExpression(expr) => {
                let payload_json = build_payload_json(ctx, &self.default_env)?;
                self.eval_js(&expr, &payload_json)
            }
            ParsedTemplate::Interpolated(parts) => {
                let payload_json = build_payload_json(ctx, &self.default_env)?;
                let mut out = String::new();
                for part in parts {
                    match part {
                        TemplatePart::Literal(lit) => out.push_str(&lit),
                        TemplatePart::Expression(expr) => {
                            let val = self.eval_js(&expr, &payload_json)?;
                            append_interpolated_value(&mut out, &val);
                        }
                    }
                }
                Ok(Value::String(out))
            }
        }
    }
}

fn build_payload_json(
    ctx: &EvalContext<'_>,
    default_env: &HashMap<String, String>,
) -> Result<String> {
    let env = ctx.env.unwrap_or(default_env);
    let payload = json!({
        "items": ctx.items,
        "itemIndex": ctx.item_index,
        "runData": ctx.run_data,
        "env": env,
    });
    serde_json::to_string(&payload).map_err(NodelessError::InvalidJson)
}

fn append_interpolated_value(out: &mut String, val: &Value) {
    match val {
        Value::Null => {}
        Value::String(s) => out.push_str(s),
        Value::Bool(b) => out.push_str(&b.to_string()),
        Value::Number(n) => out.push_str(&n.to_string()),
        other => out.push_str(&other.to_string()),
    }
}

fn spawn_worker() -> Result<WorkerHandle> {
    let (tx, rx) = mpsc::channel::<EvalRequest>();
    let (init_tx, init_rx) = mpsc::channel::<Result<()>>();

    thread::spawn(move || {
        let rt = match Runtime::new() {
            Ok(rt) => rt,
            Err(e) => {
                let _ = init_tx.send(Err(NodelessError::ExpressionError {
                    expression: "<init>".to_string(),
                    message: format!("Failed to create QuickJS runtime: {e}"),
                }));
                return;
            }
        };

        rt.set_memory_limit(64 * 1024 * 1024);
        rt.set_max_stack_size(1024 * 1024);

        let epoch = Instant::now();
        let deadline_ms = Arc::new(AtomicU64::new(0));
        let deadline_check = Arc::clone(&deadline_ms);
        rt.set_interrupt_handler(Some(Box::new(move || {
            let limit = deadline_check.load(Ordering::Relaxed);
            limit != 0 && (epoch.elapsed().as_millis() as u64) >= limit
        })));

        let ctx = match Context::full(&rt) {
            Ok(ctx) => ctx,
            Err(e) => {
                let _ = init_tx.send(Err(NodelessError::ExpressionError {
                    expression: "<init>".to_string(),
                    message: format!("Failed to create QuickJS context: {e}"),
                }));
                return;
            }
        };

        let setup_res = ctx.with(|js| {
            js.eval::<(), _>(SETUP_JS)
                .catch(&js)
                .map_err(|e| NodelessError::ExpressionError {
                    expression: "<init>".to_string(),
                    message: format!("Failed to install expression harness: {e}"),
                })
        });

        if let Err(err) = setup_res {
            let _ = init_tx.send(Err(err));
            return;
        }
        let _ = init_tx.send(Ok(()));

        while let Ok(req) = rx.recv() {
            let limit = if req.max_execution_ms == 0 {
                0
            } else {
                (epoch.elapsed().as_millis() as u64).saturating_add(req.max_execution_ms)
            };
            deadline_ms.store(limit, Ordering::Relaxed);

            let res = ctx.with(|js| -> Result<Value> {
                let eval_fn: Function =
                    js.globals()
                        .get("__nodeless_eval")
                        .catch(&js)
                        .map_err(|e| NodelessError::ExpressionError {
                            expression: req.expr.clone(),
                            message: format!("{e}"),
                        })?;

                let result_json: String = eval_fn
                    .call((req.expr.as_str(), req.payload_json.as_str()))
                    .catch(&js)
                    .map_err(|e| NodelessError::ExpressionError {
                        expression: req.expr.clone(),
                        message: format!("{e}"),
                    })?;

                serde_json::from_str(&result_json).map_err(|e| NodelessError::ExpressionError {
                    expression: req.expr.clone(),
                    message: format!("Failed to deserialize JS result: {e}"),
                })
            });

            deadline_ms.store(0, Ordering::Relaxed);
            let _ = req.reply.send(res);
        }
    });

    init_rx
        .recv()
        .map_err(|_| NodelessError::ExpressionError {
            expression: "<init>".to_string(),
            message: "Failed to initialize QuickJS worker thread".to_string(),
        })??;

    Ok(WorkerHandle { tx })
}
