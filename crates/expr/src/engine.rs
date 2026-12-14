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
function __nodeless_pad(n, width) {
    const s = String(Math.trunc(n));
    return s.length >= width ? s : "0".repeat(width - s.length) + s;
}

function __nodeless_dt(ms) {
    const d = new Date(ms);
    const shift = (dur, sign) => {
        const next = new Date(d.getTime());
        if (dur && typeof dur === "object") {
            const y = dur.years !== undefined ? dur.years : dur.year;
            if (y) next.setUTCFullYear(next.getUTCFullYear() + sign * y);
            const m = dur.months !== undefined ? dur.months : dur.month;
            if (m) next.setUTCMonth(next.getUTCMonth() + sign * m);
            let delta = 0;
            delta += (dur.weeks || dur.week || 0) * 7 * 86400000;
            delta += (dur.days || dur.day || 0) * 86400000;
            delta += (dur.hours || dur.hour || 0) * 3600000;
            delta += (dur.minutes || dur.minute || 0) * 60000;
            delta += (dur.seconds || dur.second || 0) * 1000;
            delta += (dur.milliseconds || dur.millisecond || 0);
            return __nodeless_dt(next.getTime() + sign * delta);
        }
        return __nodeless_dt(next.getTime());
    };

    const obj = {
        get year() { return d.getUTCFullYear(); },
        get month() { return d.getUTCMonth() + 1; },
        get day() { return d.getUTCDate(); },
        get hour() { return d.getUTCHours(); },
        get minute() { return d.getUTCMinutes(); },
        get second() { return d.getUTCSeconds(); },
        get millisecond() { return d.getUTCMilliseconds(); },
        get weekday() {
            const w = d.getUTCDay();
            return w === 0 ? 7 : w;
        },
        toISO: () => d.toISOString(),
        toISODate: () => `${__nodeless_pad(d.getUTCFullYear(), 4)}-${__nodeless_pad(d.getUTCMonth() + 1, 2)}-${__nodeless_pad(d.getUTCDate(), 2)}`,
        toMillis: () => d.getTime(),
        toSeconds: () => d.getTime() / 1000,
        toJSDate: () => new Date(d.getTime()),
        toString: () => d.toISOString(),
        toJSON: () => d.toISOString(),
        toFormat: (fmt) => {
            return String(fmt).replace(/yyyy|MM|dd|HH|mm|ss|SSS/g, (tok) => {
                switch (tok) {
                    case "yyyy": return __nodeless_pad(d.getUTCFullYear(), 4);
                    case "MM": return __nodeless_pad(d.getUTCMonth() + 1, 2);
                    case "dd": return __nodeless_pad(d.getUTCDate(), 2);
                    case "HH": return __nodeless_pad(d.getUTCHours(), 2);
                    case "mm": return __nodeless_pad(d.getUTCMinutes(), 2);
                    case "ss": return __nodeless_pad(d.getUTCSeconds(), 2);
                    case "SSS": return __nodeless_pad(d.getUTCMilliseconds(), 3);
                    default: return tok;
                }
            });
        },
        plus: (dur) => shift(dur, 1),
        minus: (dur) => shift(dur, -1),
        startOf: (unit) => {
            switch (unit) {
                case "year": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), 0, 1, 0, 0, 0, 0));
                case "month": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), 1, 0, 0, 0, 0));
                case "day": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), 0, 0, 0, 0));
                case "hour": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), d.getUTCHours(), 0, 0, 0));
                case "minute": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), d.getUTCHours(), d.getUTCMinutes(), 0, 0));
                case "second": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), d.getUTCHours(), d.getUTCMinutes(), d.getUTCSeconds(), 0));
                default: return __nodeless_dt(d.getTime());
            }
        },
        endOf: (unit) => {
            switch (unit) {
                case "year": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), 11, 31, 23, 59, 59, 999));
                case "month": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + 1, 0, 23, 59, 59, 999));
                case "day": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), 23, 59, 59, 999));
                case "hour": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), d.getUTCHours(), 59, 59, 999));
                case "minute": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), d.getUTCHours(), d.getUTCMinutes(), 59, 999));
                case "second": return __nodeless_dt(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), d.getUTCHours(), d.getUTCMinutes(), d.getUTCSeconds(), 999));
                default: return __nodeless_dt(d.getTime());
            }
        },
    };
    return obj;
}

function __nodeless_build_ctx(payloadJson) {
    const payload = JSON.parse(payloadJson);
    const items = payload.items || [];
    const itemIndex = payload.itemIndex || 0;
    const runData = payload.runData || {};
    const $env = payload.env || {};
    const currentNode = payload.currentNode || null;
    const nodeParents = payload.nodeParents || null;
    const nowMs = (payload.nowMs !== undefined && payload.nowMs !== null)
        ? payload.nowMs
        : Date.now();
    const $now = __nodeless_dt(nowMs);
    const $today = $now.startOf("day");

    const currentItem = items[itemIndex] || { json: {} };
    const $json = currentItem.json !== undefined ? currentItem.json : {};
    const $itemIndex = itemIndex;
    const $input = {
        item: currentItem,
        all: () => items,
        first: () => items[0],
        last: () => items[items.length - 1],
    };

    const nodeOutputList = (nodeName) => {
        const nodeOutputs = runData[nodeName];
        if (!nodeOutputs || nodeOutputs.length === 0) {
            return [];
        }
        if (nodeOutputs[0] && nodeOutputs[0].length > 0) {
            return nodeOutputs[0];
        }
        for (let i = 1; i < nodeOutputs.length; i++) {
            if (nodeOutputs[i] && nodeOutputs[i].length > 0) {
                return nodeOutputs[i];
            }
        }
        return nodeOutputs[0] || [];
    };

    const resolvePairedItem = (targetNode) => {
        const fallbackIdx = (currentItem.pairedItem !== undefined && currentItem.pairedItem !== null)
            ? currentItem.pairedItem
            : itemIndex;

        if (currentNode && nodeParents && nodeParents[currentNode]) {
            const directParent = nodeParents[currentNode];
            if (directParent === targetNode) {
                const list = nodeOutputList(targetNode);
                return list[itemIndex];
            }

            let idx = fallbackIdx;
            let cur = nodeParents[directParent];
            const visited = new Set([currentNode, directParent]);
            while (cur) {
                if (cur === targetNode) {
                    const list = nodeOutputList(targetNode);
                    return list[idx];
                }
                if (visited.has(cur)) {
                    break;
                }
                visited.add(cur);
                const curList = nodeOutputList(cur);
                const curItem = curList[idx];
                if (!curItem) {
                    break;
                }
                idx = (curItem.pairedItem !== undefined && curItem.pairedItem !== null)
                    ? curItem.pairedItem
                    : idx;
                cur = nodeParents[cur];
            }
        }

        const list = nodeOutputList(targetNode);
        return list[fallbackIdx];
    };

    const $ = (nodeName) => {
        const list = nodeOutputList(nodeName);
        return {
            item: resolvePairedItem(nodeName),
            all: () => list,
            first: () => list[0],
            last: () => list[list.length - 1],
        };
    };

    const $node = new Proxy({}, {
        get: (_t, prop) => {
            if (typeof prop !== "string") {
                return undefined;
            }
            const item = resolvePairedItem(prop);
            return {
                json: item ? item.json : undefined,
                pairedItem: item ? item.pairedItem : undefined,
            };
        },
    });

    return { items, itemIndex, $env, $json, $itemIndex, $input, $, $node, $now, $today };
}

globalThis.__nodeless_eval = function(exprSource, payloadJson) {
    const c = __nodeless_build_ctx(payloadJson);
    const fn = new Function(
        "$json",
        "$itemIndex",
        "$input",
        "$",
        "$env",
        "$node",
        "$now",
        "$today",
        "return (" + exprSource + ");"
    );
    const res = fn(c.$json, c.$itemIndex, c.$input, c.$, c.$env, c.$node, c.$now, c.$today);
    if (res === undefined) {
        return "null";
    }
    return JSON.stringify(res);
};

const __NodelessAsyncFunction = Object.getPrototypeOf(async function() {}).constructor;
const __nodeless_console = {
    log: () => {},
    warn: () => {},
    error: () => {},
    info: () => {},
    debug: () => {},
};
const __nodeless_require = (mod) => {
    throw new Error("require('" + String(mod) + "') is not supported in nodeless (QuickJS runtime)");
};

globalThis.__nodeless_script_state = null;

globalThis.__nodeless_run_script_start = function(codeSource, payloadJson) {
    const c = __nodeless_build_ctx(payloadJson);
    const state = { status: "pending", value: undefined, error: null };
    globalThis.__nodeless_script_state = state;

    const fn = new __NodelessAsyncFunction(
        "$json",
        "$itemIndex",
        "$input",
        "$",
        "$env",
        "items",
        "console",
        "require",
        "$node",
        "$now",
        "$today",
        codeSource
    );

    const promise = fn(
        c.$json,
        c.$itemIndex,
        c.$input,
        c.$,
        c.$env,
        c.items,
        __nodeless_console,
        __nodeless_require,
        c.$node,
        c.$now,
        c.$today
    );

    promise.then(
        (val) => {
            state.status = "resolved";
            state.value = val;
        },
        (err) => {
            state.status = "rejected";
            state.error = (err && err.message) ? String(err.message) : String(err);
        }
    );
};

globalThis.__nodeless_run_script_collect = function() {
    const state = globalThis.__nodeless_script_state;
    globalThis.__nodeless_script_state = null;
    if (!state || state.status === "pending") {
        throw new Error("Async operation did not resolve synchronously (unresolved Promise; timers and network I/O are not supported in Code node)");
    }
    if (state.status === "rejected") {
        throw new Error(state.error || "Script rejected");
    }
    if (state.value === undefined) {
        return "null";
    }
    return JSON.stringify(state.value);
};
"#;

enum RequestKind {
    Expression,
    Script,
}

struct EvalRequest {
    kind: RequestKind,
    source: String,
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
    fixed_now_ms: Option<i64>,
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
            fixed_now_ms: None,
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

    pub fn with_fixed_now_ms(mut self, epoch_ms: i64) -> Self {
        self.fixed_now_ms = Some(epoch_ms);
        self
    }

    fn send_request(&self, kind: RequestKind, source: &str, payload_json: &str) -> Result<Value> {
        let tx = {
            let mut guard = self
                .worker
                .lock()
                .map_err(|_| NodelessError::ExpressionError {
                    expression: source.to_string(),
                    message: "Expression worker lock poisoned".to_string(),
                })?;
            if guard.is_none() {
                *guard = Some(spawn_worker()?);
            }
            guard.as_ref().expect("worker initialized").tx.clone()
        };

        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(EvalRequest {
            kind,
            source: source.to_string(),
            payload_json: payload_json.to_string(),
            max_execution_ms: self.max_execution_ms,
            reply: reply_tx,
        })
        .map_err(|_| NodelessError::ExpressionError {
            expression: source.to_string(),
            message: "Expression worker terminated unexpectedly".to_string(),
        })?;

        reply_rx
            .recv()
            .map_err(|_| NodelessError::ExpressionError {
                expression: source.to_string(),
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
                let payload_json = build_payload_json(ctx, &self.default_env, self.fixed_now_ms)?;
                self.send_request(RequestKind::Expression, &expr, &payload_json)
            }
            ParsedTemplate::Interpolated(parts) => {
                let payload_json = build_payload_json(ctx, &self.default_env, self.fixed_now_ms)?;
                let mut out = String::new();
                for part in parts {
                    match part {
                        TemplatePart::Literal(lit) => out.push_str(&lit),
                        TemplatePart::Expression(expr) => {
                            let val =
                                self.send_request(RequestKind::Expression, &expr, &payload_json)?;
                            append_interpolated_value(&mut out, &val);
                        }
                    }
                }
                Ok(Value::String(out))
            }
        }
    }

    fn eval_script(&self, code: &str, ctx: &EvalContext<'_>) -> Result<Value> {
        let payload_json = build_payload_json(ctx, &self.default_env, self.fixed_now_ms)?;
        self.send_request(RequestKind::Script, code, &payload_json)
    }
}

fn build_payload_json(
    ctx: &EvalContext<'_>,
    default_env: &HashMap<String, String>,
    fixed_now_ms: Option<i64>,
) -> Result<String> {
    let env = ctx.env.unwrap_or(default_env);
    let payload = json!({
        "items": ctx.items,
        "itemIndex": ctx.item_index,
        "runData": ctx.run_data,
        "env": env,
        "currentNode": ctx.current_node,
        "nodeParents": ctx.node_parents,
        "nowMs": fixed_now_ms,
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

fn run_expression(ctx: &Context, req: &EvalRequest) -> Result<Value> {
    ctx.with(|js| -> Result<Value> {
        let eval_fn: Function = js
            .globals()
            .get("__nodeless_eval")
            .catch(&js)
            .map_err(|e| NodelessError::ExpressionError {
                expression: req.source.clone(),
                message: format!("{e}"),
            })?;

        let result_json: String = eval_fn
            .call((req.source.as_str(), req.payload_json.as_str()))
            .catch(&js)
            .map_err(|e| NodelessError::ExpressionError {
                expression: req.source.clone(),
                message: format!("{e}"),
            })?;

        serde_json::from_str(&result_json).map_err(|e| NodelessError::ExpressionError {
            expression: req.source.clone(),
            message: format!("Failed to deserialize JS result: {e}"),
        })
    })
}

fn run_script(rt: &Runtime, ctx: &Context, req: &EvalRequest) -> Result<Value> {
    ctx.with(|js| -> Result<()> {
        let start_fn: Function = js
            .globals()
            .get("__nodeless_run_script_start")
            .catch(&js)
            .map_err(|e| NodelessError::ExpressionError {
                expression: req.source.clone(),
                message: format!("{e}"),
            })?;

        let _: () = start_fn
            .call((req.source.as_str(), req.payload_json.as_str()))
            .catch(&js)
            .map_err(|e| NodelessError::ExpressionError {
                expression: req.source.clone(),
                message: format!("{e}"),
            })?;
        Ok(())
    })?;

    while rt.is_job_pending() {
        match rt.execute_pending_job() {
            Ok(true) => {}
            Ok(false) => break,
            Err(_) => {
                return Err(NodelessError::ExpressionError {
                    expression: req.source.clone(),
                    message: "Unhandled error in pending JS microtask".to_string(),
                });
            }
        }
    }

    ctx.with(|js| -> Result<Value> {
        let collect_fn: Function = js
            .globals()
            .get("__nodeless_run_script_collect")
            .catch(&js)
            .map_err(|e| NodelessError::ExpressionError {
                expression: req.source.clone(),
                message: format!("{e}"),
            })?;

        let result_json: String =
            collect_fn
                .call(())
                .catch(&js)
                .map_err(|e| NodelessError::ExpressionError {
                    expression: req.source.clone(),
                    message: format!("{e}"),
                })?;

        serde_json::from_str(&result_json).map_err(|e| NodelessError::ExpressionError {
            expression: req.source.clone(),
            message: format!("Failed to deserialize JS result: {e}"),
        })
    })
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

            let res = match req.kind {
                RequestKind::Expression => run_expression(&ctx, &req),
                RequestKind::Script => run_script(&rt, &ctx, &req),
            };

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
