# Contributing to `nodeless`

Thank you for your interest in contributing to `nodeless`! This project is designed around a small, modular workspace so adding support for a new n8n-compatible node or expression helper is straightforward and safe.

## Legal & Clean-Room Rule

`nodeless` is an independent MIT-licensed project. The official n8n source repository uses the Sustainable Use License (not OSI open-source). **Do not copy source code from n8n's repository.** Instead, read exported `workflow.json` schemas and re-implement node behavior cleanly in Rust from scratch.

---

## Workspace Architecture

```text
crates/
  core/   → workflow JSON parser (serde), Item, WorkflowGraph, v1 Executor, CredentialStore
  expr/   → "={{ ... }}" template parser and QuickJS evaluator (rquickjs)
  nodes/  → one file per node, NodeExecutor trait, default_registry() by (type, typeVersion)
  cli/    → clap CLI (`run`, `inspect`, `--input`, `--credentials`, `--env`, `--trace`)
tests/conformance/<case>/
  workflow.json + expected.json
bench/    → reproducible latency and Max RSS comparison scripts vs `n8n execute`
```

---

## Development Environment

All Rust builds, lints, and tests run inside an isolated Linux Docker container (`rust:1-bookworm`):

```bash
# Build the dev image (first time or after Dockerfile changes)
docker compose build dev

# Run the offline test suite (network_mode: none)
docker compose run --rm test

# Run Clippy with warnings treated as errors
docker compose run --rm dev cargo clippy --offline --workspace --all-targets -- -D warnings

# Check formatting
docker compose run --rm dev cargo fmt --all -- --check
```

---

## How to Add a New Node

1. **Create `crates/nodes/src/<your_node>.rs`** and implement `NodeExecutor`:

```rust
use async_trait::async_trait;
use nodeless_core::{Item, NodeContext, NodeExecutor, Result};

pub struct LimitNode;

#[async_trait]
impl NodeExecutor for LimitNode {
    fn type_name(&self) -> &'static str {
        "n8n-nodes-base.limit"
    }

    fn versions(&self) -> &[f64] {
        &[1.0]
    }

    async fn execute(
        &self,
        ctx: &NodeContext<'_>,
        input: Vec<Vec<Item>>,
    ) -> Result<Vec<Vec<Item>>> {
        let items = input.into_iter().next().unwrap_or_default();
        // Read parameters via ctx.node.parameters
        // Evaluate expressions with ctx.eval_value(val, &items, idx)?
        // Preserve pairedItem when emitting items: Item::with_paired_item(json, idx)
        Ok(vec![items])
    }
}
```

2. **Export and register the node in `crates/nodes/src/lib.rs`**:
   - Add `pub mod <your_node>;`
   - Re-export `pub use <your_node>::<YourNode>;`
   - Register `registry.register(Arc::new(<YourNode>));` inside `default_registry()`.

3. **Follow strict TDD and offline testing**:
   - Add unit/integration tests in `crates/nodes/tests/<your_node>_tests.rs`.
   - Never make real network requests in tests (tests run under `network_mode: none`; use local loopback mocks when needed).
   - Add a conformance fixture in `tests/conformance/<nn>_<name>/{workflow.json,expected.json}` and wire it in `crates/cli/tests/conformance_tests.rs`.
   - Document unsupported options explicitly by returning `NodelessError::NodeExecution` instead of ignoring them silently.

4. **Verify before opening a PR**:
   - `docker compose run --rm dev cargo fmt --all -- --check`
   - `docker compose run --rm dev cargo clippy --offline --workspace --all-targets -- -D warnings`
   - `docker compose run --rm test`

---

## Good First Issues (v0.2 Roadmap)

- **Utility nodes:** `Filter` (`n8n-nodes-base.filter` v2), `Limit` (`n8n-nodes-base.limit` v1), `Split Out` (`n8n-nodes-base.splitOut` v1), `Aggregate` (`n8n-nodes-base.aggregate` v1), `Remove Duplicates`
- **Legacy node versions:** `Set` v1/v2, `IF` v1
- **HTTP Request extensions:** `options.pagination` and `multipart-form-data` / binary payloads
