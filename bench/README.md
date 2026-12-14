# Benchmarks

Reproducible cold-start latency and peak memory (Max RSS) benchmarks comparing `nodeless` (`--release`) against official `n8n execute` (`n8nio/n8n:3.5.5`) inside Linux Docker containers.

## Prerequisites

- Docker Desktop (or Docker Engine + Compose)

## Scenarios

1. **`01_manual_noop`** — Minimal workflow (`Manual Trigger -> NoOp`) measuring pure CLI process startup.
2. **`04_expressions_set`** — Expression evaluation (`Manual Trigger -> Set -> Set` with JS templates `={{ ... }}`).
3. **`07_code_js`** — JavaScript node execution (`Manual Trigger -> Set -> Code (all items) -> Code (each item)`).
4. **`08_diamond_merge`** — Multi-branch diamond DAG (`Manual Trigger -> [Code, Code] -> Merge (combineByFields) -> IF -> Set -> Set` with multi-hop `pairedItem`). Uses `Manual Trigger` instead of `Webhook` so `n8n execute` can run the identical workflow graph via CLI (whereas `nodeless` also runs `Webhook`-triggered workflows headlessly).

## How to Run

### 1. Benchmark `nodeless` (release binary)

```bash
docker compose run --rm dev sh /work/bench/run_nodeless.sh
```

Environment variables:
- `RUNS=20` (default)
- `WARMUP=1` (default)
- `SKIP_BUILD=1` to skip `cargo build --release --offline`

### 2. Benchmark official `n8n execute` (`n8nio/n8n:3.5.5`)

```bash
docker compose --profile ref run --rm --entrypoint sh n8n /work/bench/run_n8n.sh
```

Environment variables:
- `RUNS=5` (default)
- `WARMUP=1` (default)

## Methodology & Fairness Notes

- **Pre-import exclusion for n8n:** `n8n execute` requires a workflow ID stored in n8n's SQLite database. `bench/run_n8n.sh` imports each workflow via `n8n import:workflow` **before** starting the timer so only `n8n execute --id=... --rawOutput` is measured.
- **Warmup:** Both scripts run 1 unmeasured warmup execution per workflow before collecting metrics so filesystem page caches are warmed fairly.
- **Peak memory (Max RSS):** `run_nodeless.sh` reads kernel `rusage.ru_maxrss` via `os.wait4`, and `run_n8n.sh` reads `/usr/bin/time -v` (`Maximum resident set size (kbytes)`).
- **Architectural difference:** `n8n execute` boots the full n8n Node.js runtime, TypeORM/SQLite layer, and node catalog on every CLI invocation. `nodeless` is a focused single-binary Rust + QuickJS runner targeting headless workflow execution without a database or server.
