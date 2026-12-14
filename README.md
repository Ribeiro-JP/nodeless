# nodeless

> **Status:** v0.1 complete (all 10 stages) — standalone Rust binary (**10.41 MiB** with embedded QuickJS & MCP server), **167 offline tests passing**, and reproducible benchmarks against `n8nio/n8n:3.5.5` (~558×–752× faster cold start, ~35× less peak RAM).

`nodeless` is a lightweight, standalone, headless runner written in Rust for n8n-compatible `workflow.json` files. It executes workflows directly from the command line in **~5–8 ms** using **~12 MiB** of RAM, without requiring Node.js, Docker, or a database at runtime.

---

## Benchmarks vs Official `n8n execute` (`n8nio/n8n:3.5.5`)

Measured inside Linux Docker containers (`6.18.58.1-microsoft-standard-WSL2`, `x86_64`, 12 CPUs) using [`bench/run_nodeless.sh`](bench/run_nodeless.sh) (release build with `lto = "thin"`, `strip = true`, 20 runs + 1 warmup) and [`bench/run_n8n.sh`](bench/run_n8n.sh) (`n8n 3.5.5` / `Node.js v26.13.1`, 5 runs + 1 warmup, SQLite import excluded):

| Scenario | `nodeless` Median | `n8n` Median | Speedup | `nodeless` Max RSS | `n8n` Max RSS | RAM Reduction |
|---|---:|---:|---:|---:|---:|---:|
| `01_manual_noop` *(Manual → NoOp)* | **5.61 ms** | 4,209.22 ms | **~750×** | **11.82 MiB** | 423.66 MiB | **~35.8×** |
| `04_expressions_set` *(JS `={{ ... }}`)* | **7.53 ms** | 4,202.84 ms | **~558×** | **11.96 MiB** | 424.69 MiB | **~35.5×** |
| `07_code_js` *(Code all + each item)* | **7.62 ms** | 5,679.70 ms | **~745×** | **11.96 MiB** | 424.25 MiB | **~35.5×** |
| `08_diamond_merge` *(Diamond + Merge + IF)* | **7.56 ms** | 5,683.03 ms | **~752×** | **11.96 MiB** | 429.62 MiB | **~35.9×** |

- **Footprint:** `nodeless` release binary (with QuickJS + MCP server) is **10.41 MiB** (`10,910,432 bytes`; **10.24 MiB** prior to Stage 10 MCP) with zero runtime dependencies; the `n8nio/n8n:3.5.5` container image is **2.16 GB**.
- **Fairness note:** `n8n execute` boots the full n8n Node.js framework, TypeORM/SQLite layer, and complete node catalog on every CLI invocation. `nodeless` is a focused native runner built specifically for fast headless execution of supported nodes in CLI, CI/CD, and cron pipelines. See [`bench/README.md`](bench/README.md) to reproduce on your machine.

---

## CLI Usage

```bash
# Execute a workflow JSON
nodeless run workflow.json

# Pass initial input items, credentials file, and $env variables
nodeless run workflow.json \
  --input input.json \
  --credentials credentials.json \
  --env API_HOST=api.example.com \
  --trace

# Inspect nodes and verify compatibility before running
nodeless inspect workflow.json
nodeless inspect --json workflow.json
```

---

## MCP Server (`nodeless mcp`)

Expose one or more `workflow.json` files (or a directory of `*.json` workflows) as tools for AI agents over the Model Context Protocol (`stdio` + JSON-RPC 2.0):

```bash
nodeless mcp workflow_a.json ./workflows/ \
  --credentials credentials.json \
  --env API_HOST=api.example.com
```

Example client configuration (Claude Desktop / Cursor / Antigravity):

```json
{
  "mcpServers": {
    "nodeless": {
      "command": "/path/to/nodeless",
      "args": ["mcp", "/path/to/workflows", "--env", "API_HOST=api.example.com"]
    }
  }
}
```

- Supports `initialize`, `notifications/initialized`, `ping`, `tools/list`, and `tools/call`.
- Passes `arguments` as `$json` (or `arguments.items` for multi-item inputs) and returns workflow failures with `isError: true` without terminating the server.

---

## Supported Nodes & Runtime Features (v0.1)

| Node / Feature | Type Identifier | Supported Versions | Notes |
|---|---|---|---|
| **Manual Trigger** | `n8n-nodes-base.manualTrigger` | `1` | Emits `--input` items or `[{}]` |
| **Webhook** *(headless)* | `n8n-nodes-base.webhook` | `1`, `1.1`, `2`, `2.1` | Wraps plain `--input` JSON into `{ headers, params, query, body }` |
| **Schedule Trigger** *(headless)* | `n8n-nodes-base.scheduleTrigger` | `1`–`1.3` | Executes once immediately with UTC `timestamp` (or `--input`) |
| **Execute Workflow Trigger** | `n8n-nodes-base.executeWorkflowTrigger` | `1`, `1.1` | Passes `--input` items or `[{}]` |
| **NoOp** | `n8n-nodes-base.noOp` | `1` | Passthrough |
| **Edit Fields (Set)** | `n8n-nodes-base.set` | `3.0`–`3.5` | `manual` & `raw` modes, 5 types, dot notation, `includeOtherFields` |
| **IF** | `n8n-nodes-base.if` | `2.0`–`2.3` | `and`/`or`, `strict`/`loose`, string/regex, number, boolean, array, object |
| **Switch** | `n8n-nodes-base.switch` | `3.0`–`3.3` | `rules` & `expression` modes, `allMatchingOutputs`, `fallbackOutput` |
| **HTTP Request** | `n8n-nodes-base.httpRequest` | `4.0`–`4.3` | JSON/form/raw bodies, `fullResponse`, `neverError`, header/bearer/basic/OAuth2 token |
| **Code (JavaScript)** | `n8n-nodes-base.code` | `2` | `runOnceForAllItems`, `runOnceForEachItem`, `async`/`await` (QuickJS) |
| **Merge** | `n8n-nodes-base.merge` | `3.0`–`3.2` | `append`, `chooseBranch`, `combineByPosition`, `combineByFields` (5 join modes), `combineAll` |
| **CLI & MCP Server** | `run`, `inspect`, `mcp` | `stdio` JSON-RPC 2.0 | Exposes `workflow.json` files/directories as AI agent tools |
| **Core Engine** | — | `executionOrder: "v1"` | Multi-input diamond sync, multi-hop `pairedItem`, `continueOnFail`, `onError` |
| **Expression Engine** | QuickJS (`rquickjs`) | `={{ ... }}` | `$json`, `$input`, `$('Node')`, `$node['Node']`, `$env`, `$now`, `$today` |

---

## Architecture

```text
crates/
  core/   → workflow model (serde), Item, WorkflowGraph, v1 Executor, CredentialStore
  expr/   → template parser & QuickJS worker ($json, $input, $('Node'), $node, $env, $now, $today)
  nodes/  → modular NodeExecutor implementations registered by (type, typeVersion)
  mcp/    → Model Context Protocol (MCP) server exposing workflows as tools over stdio
  cli/    → clap CLI (`run`, `inspect`, `mcp`, `--input`, `--credentials`, `--env`, `--trace`)
tests/conformance/<case>/
  workflow.json + expected.json
bench/    → reproducible latency & Max RSS benchmark scripts vs official n8n
docs/     → technical report (see docs/TECHNICAL_REPORT.md)
```

For deeper architectural details, execution semantics, and benchmark methodology, see [`docs/TECHNICAL_REPORT.md`](docs/TECHNICAL_REPORT.md).

---

## Current Limitations & v0.2 Roadmap

`nodeless` v0.1 focuses on JSON, HTTP API, and JavaScript data workflows with explicit errors for unsupported features rather than silent fallbacks. Planned for **v0.2** (and community PRs):

- Binary payloads (`item.binary` and `multipart/form-data` uploads/downloads)
- Automatic HTTP pagination (`options.pagination`)
- Interactive OAuth2 browser/refresh flows (v0.1 accepts pre-issued `accessToken` via `--credentials`)
- Python and Node.js `require()` inside `Code` nodes (QuickJS runs standard JS only)
- Merge SQL mode (`mode: "sql"`) and full IANA timezone support for `$now`
- Extra utility nodes (`Filter`, `Limit`, `Split Out`, `Aggregate`) and legacy node versions (`Set` v1/v2, `IF` v1)

See [`CONTRIBUTING.md`](CONTRIBUTING.md) for a step-by-step guide to adding a new node.

---

## Development Environment

Development, linting, and testing run inside an isolated Linux Docker container (`rust:1-bookworm`):

```bash
# Build the development container
docker compose build dev

# Run tests completely offline (network_mode: none)
docker compose run --rm test

# Lint and formatting checks
docker compose run --rm dev cargo clippy --offline --workspace --all-targets -- -D warnings
docker compose run --rm dev cargo fmt --all -- --check

# Build release binary
docker compose run --rm dev cargo build --release --offline -p nodeless-cli
```

## Disclaimer

`nodeless` is an independent project and is **not** affiliated with, endorsed by, or sponsored by n8n GmbH. "n8n" is a trademark of its respective owner.

## License

MIT — see [LICENSE](LICENSE).
