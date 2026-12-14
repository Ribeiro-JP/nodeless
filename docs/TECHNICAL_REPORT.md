# Technical Report — `nodeless`

> **Document status:** Public technical architecture, design decisions, test strategy, and benchmark report for `nodeless` v0.1.

---

## 1. Objective & MVP Scope

`nodeless` is a headless, standalone execution engine written in Rust for n8n-compatible `workflow.json` files. It runs directly from the CLI without requiring Node.js, a web server, or a database at runtime.

### Technical Goals
- Low cold-start latency (single-digit milliseconds) and minimal resident memory footprint (RSS).
- Semantic fidelity to n8n's `executionOrder: "v1"` engine, verified via conformance suites against official n8n reference outputs.
- Modular workspace crate architecture with an explicit `(type, typeVersion)` node registry so community contributors can add new nodes cleanly.
- Native exposure of workflows as AI agent tools over the Model Context Protocol (`nodeless mcp` over `stdio`).

### v0.1 Scope (Stages 1–10) & Explicit v0.2 Limitations
- Graph parsing and deterministic `executionOrder: "v1"` execution (including multi-input diamond synchronization, `continueOnFail`/`onError`, and multi-hop `pairedItem` resolution).
- Essential nodes: `Manual Trigger`, `Webhook` (headless), `Schedule Trigger` (headless), `Execute Workflow Trigger`, `NoOp`, `Edit Fields (Set v3)`, `IF` (v2), `Switch` (v3), `HTTP Request` (v4, with `CredentialStore` via `--credentials` and `--env`), `Code` (JS), and `Merge` (v3).
- Embedded QuickJS (`rquickjs`) expression & script engine (`={{ ... }}`, `$json`, `$('Node')`, `$node['Node']`, `$input`, `$env`, `$now`, `$today`).
- **Deferred to v0.2 (explicit errors instead of silent fallbacks):** binary payloads (`item.binary` / `multipart/form-data`), automatic HTTP pagination (`options.pagination`), interactive OAuth2 browser/refresh flows (v0.1 accepts pre-issued `accessToken` via `--credentials`), Python and Node.js `require()` in `Code`, Merge `sql` mode, full IANA timezone support for `$now`, legacy node versions (`Set` v1/v2, `IF` v1), and extra utility nodes (`Filter`, `Limit`, `Split Out`, `Aggregate`).

---

## 2. Anatomy of the `workflow.json` Format

An exported n8n workflow consists of four core structures relevant to headless execution:

1. **`nodes`:** Array of node objects containing `id`, `name` (unique graph key used in connections and expressions such as `$('Name')`), `type` (e.g., `n8n-nodes-base.httpRequest`), `typeVersion` (defines parameter schema), `position` (`[x, y]`), `parameters`, optional `credentials` references, and error-handling flags (`continueOnFail`, `onError`).
2. **`connections`:** Map keyed by source node `name` in the format `source -> "main" -> [output_slot_0, output_slot_1, ...] -> [{ node, type, index }]`. Multiple output slots model branches (`IF` outputs `0` and `1`; `Switch` has `N` outputs), while target `index` addresses multi-input nodes like `Merge`.
3. **Data Model (`Item`):** Data flows between nodes as arrays of items (`[{ json, pairedItem }]`). Most nodes operate item-by-item while `pairedItem` preserves provenance across upstream nodes.
4. **Expressions:** Parameter strings prefixed with `=` enable JavaScript interpolation inside `{{ ... }}` blocks with execution context (`$json`, `$('Node Name').item`, `$node['Node Name']`, `$input.all()`, `$now`, `$today`, `$env`).

---

## 3. System Architecture

The project is organized as a 5-crate Cargo workspace separated by concern:

```text
crates/
  core/   # Serde workflow model, indexed graph, Item, RunData, CredentialStore, and v1 Executor
  expr/   # "={{ }}" template parser, Code JS script runner, and QuickJS worker (rquickjs)
  nodes/  # One file per node, NodeContext, and (type, typeVersion) registry
  mcp/    # Model Context Protocol (MCP) server over stdio + JSON-RPC 2.0
  cli/    # clap binary (`run`, `inspect`, `mcp`, `--input`, `--credentials`, `--env`, `--trace`)
```

### Asynchronous Execution Contract
- `NodeExecutor` was defined asynchronously (`async-trait`) from Stage 2 so I/O-bound nodes (`HTTP Request`) fit cleanly without changing the engine contract.
- `NodeRegistry` maps `(type_name, type_version)`, allowing `Executor::validate` to fail upfront before execution when encountering an unsupported node or version.

### Execution Flow
1. `cli` reads `workflow.json`, optional `--input`, `--credentials`, and `--env` flags.
2. `core::model` deserializes JSON via `serde_json`.
3. `core::graph` resolves node names to indices, computes per-node `incoming_slots`, locates headless trigger start nodes (sorted by `[y, x]` position), and validates all active `(type, typeVersion)` pairs.
4. `core::executor` traverses the graph following `executionOrder: "v1"`, buffering multi-input nodes (`WaitingNode`) until all connected slots arrive (or flushing when conditional branches stop empty), recording `RunData` and `node_parents`, and handling `continueOnFail` / `onError`.
5. `nodes` executes each node via `NodeExecutor`, accessing evaluated parameters and credentials through `NodeContext`.
6. `expr` evaluates templates and `Code` JS scripts by lazily initializing and reusing a single `QuickJS-NG` (`rquickjs`) runtime on a dedicated worker thread with a 64 MB memory limit, 1 MB stack limit, and an `AtomicU64` interrupt handler against infinite loops, plus a pure-Rust fast path when no `{{ ... }}` blocks are present.
7. `mcp` exposes validated `workflow.json` files or directories as MCP tools over newline-delimited JSON-RPC 2.0 (`stdio`).

---

## 4. Technical Decisions & Rationale

| Decision | Choice | Rationale |
|---|---|---|
| Language | **Rust** | Single native binary, no Garbage Collector, predictable startup, and minimal memory overhead. |
| JS Engine | **QuickJS (`rquickjs`)** | Real n8n expressions and `Code` nodes require genuine JS semantics; QuickJS embeds cleanly (~1 MB) without pulling in V8 or Node.js. |
| Node Dispatch | **Registry by `(type, typeVersion)`** | n8n node parameter schemas change substantially across versions; explicit registration prevents silent misbehavior. |
| Execution Order | **`executionOrder: "v1"`** | Modern n8n default for deterministic depth-first branch ordering and convergent node synchronization. |
| Credentials & Env | **`CredentialStore` (`--credentials`) & `--env`** | Allows executing exported workflows containing `node.credentials` (`httpHeaderAuth`, `httpBearerAuth`, `httpBasicAuth`, `oAuth2Api` token) and explicit `$env` values without a database. |
| MCP Server | **JSON-RPC 2.0 over `stdio` (zero extra deps)** | Exposes workflow files/directories as MCP tools (`initialize`, `tools/list`, `tools/call`) while keeping the release binary compact (~10.41 MiB). |

---

## 5. Development Environment

Builds, lints, and tests run inside an isolated Linux Docker environment (`docker/dev.Dockerfile` on `rust:1-bookworm` + `compose.yaml`):
- **Base image (`rust:1-bookworm`):** provides `gcc` and C toolchain libraries required by `rquickjs`, along with `rustfmt` and `clippy`. Validated inside container: `rustc 1.100.1 (2026-11-25)` and `cargo 1.100.1 (2026-11-05)`.
- **Named volumes (`cargo-registry`, `cargo-target`):** avoid Windows bind-mount I/O overhead.
- **`test` service:** configured with `network_mode: none` and `cargo test --offline --workspace`, structurally guaranteeing zero external network calls during automated tests.
- **Reference `n8n` service (`profiles: ["ref"]`):** pinned `n8nio/n8n:3.5.5` image used only to verify reference behavior and run reproducible comparisons.

---

## 6. Testing Strategy

The project follows **strict per-stage TDD**:
1. Every stage begins with stubs and a comprehensive test suite covering the full stage scope, verified failing (Red) before production implementation begins.
2. **Offline unit & integration tests:** cover JSON parsing, graph construction, item provenance, error handling, QuickJS evaluation/timeouts, local HTTP loopback mocks (for `HTTP Request` under `network_mode: none`), JS `Code` execution, `Merge` join modes, headless triggers, and `stdio` MCP roundtrips.
3. **Conformance tests (`tests/conformance/<case>/`):** assert exact `executionOrder` and `output` items against reference fixtures.

---

## 7. Benchmark Methodology & Results

Measurements were captured inside Linux Docker containers (`6.18.58.1-microsoft-standard-WSL2`, `x86_64`, 12 CPUs) using [`bench/run_nodeless.sh`](../bench/run_nodeless.sh) and [`bench/run_n8n.sh`](../bench/run_n8n.sh), after building `--release` with `lto = "thin"` and `strip = true`:

- **Artifact footprint:** `nodeless` release binary measured `10,735,872 bytes` (`10.24 MiB`) in Stage 9 during benchmarks (`10,910,432 bytes` / `10.41 MiB` in final v0.1 with the MCP server included), with zero runtime dependencies — compared against the `n8nio/n8n:3.5.5` Docker image (`2.16 GB`, running `Node.js v26.13.1`).
- **Fairness methodology:**
  - `n8n execute` requires workflows to exist in n8n's SQLite database. `run_n8n.sh` imports each workflow via `n8n import:workflow` **before** starting the timer so only `n8n execute --id=<ID> --rawOutput` is measured (5 measured runs + 1 warmup).
  - `run_nodeless.sh` runs `nodeless run <workflow.json>` directly from disk (20 measured runs + 1 warmup).
  - Peak RSS is collected via Linux kernel `os.wait4` (`ru_maxrss`) for `nodeless` and `/usr/bin/time -v` (*Maximum resident set size*) for `n8n`.

| Scenario | `nodeless` Median | `n8n` Median | Speedup | `nodeless` Max RSS | `n8n` Max RSS | RAM Reduction |
|---|---:|---:|---:|---:|---:|---:|
| `01_manual_noop` | 5.61 ms | 4,209.22 ms | ~750× | 11.82 MiB | 423.66 MiB | ~35.8× |
| `04_expressions_set` | 7.53 ms | 4,202.84 ms | ~558× | 11.96 MiB | 424.69 MiB | ~35.5× |
| `07_code_js` | 7.62 ms | 5,679.70 ms | ~745× | 11.96 MiB | 424.25 MiB | ~35.5× |
| `08_diamond_merge` | 7.56 ms | 5,683.03 ms | ~752× | 11.96 MiB | 429.62 MiB | ~35.9× |

*(Methodological note: `08_diamond_merge` uses `Manual Trigger` instead of `Webhook` because `n8n execute` cannot start CLI runs on `Webhook`-triggered workflows, whereas `nodeless` supports `Webhook` headlessly. Running `Merge v3.2` against official `n8n 3.5.5` also confirmed that `mergeByFields` with distinct field names requires `"advanced": true` in exported workflow JSON.)*

---

## 8. Release Status

- **v0.1 complete (Stages 1–10):** all core nodes, expression engine, headless triggers, error handling, benchmarks, `CONTRIBUTING.md`, and `nodeless mcp` server are implemented and verified.
- **Validation summary:** **167 offline tests passing (`network_mode: none`)**, `cargo clippy --offline --workspace --all-targets -- -D warnings` clean (0 warnings), `cargo fmt --all -- --check` clean (0 diffs), and release binary size **10,910,432 bytes (10.41 MiB)**.
