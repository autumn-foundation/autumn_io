+++
title = "Autumn Harvest"
description = "Durable workflow orchestration for Autumn apps, released as autumn-harvest 0.12.0."
order = 1015
+++

# Autumn Harvest

Autumn Harvest 0.12.0 is the durable workflow engine for Autumn apps. Use it
when a request should start work that must survive restarts, retries, timers,
signals, child workflows, and scheduled dependency graphs.

It is the Autumn answer to the work that does not fit inside a single HTTP
request: onboarding flows, billing retries, multi-step imports, approval
handoffs, periodic reconciliation, and other orchestration that needs a real
history instead of a hopeful background task.

## What Harvest Adds

- Event-sourced workflow execution backed by Postgres.
- `#[workflow]`, `#[activity]`, and `#[dag]` macros for Rust-native workflow
  definitions.
- Activities with retries, timeouts, heartbeats, idempotency keys, queues, and
  concurrency caps.
- Durable timers, signals, queries, child workflows, cancellation, workflow
  reset, and continue-as-new support.
- DAG schedules, manual triggers, offline linting, simulation, and profiling.
- Inbound webhook triggers, Kafka and SQS broker connectors, worker routing by
  queue and capability, and a single-writer SQLite backend for edge and
  single-server deployments.
- Transactional workflow start, so a run is enqueued inside the caller's own
  database transaction and never escapes a rolled-back write.
- Durable per-execution workflow logs, business-day timers, cross-type
  continue-as-new, and DAG-node compensation.
- A management API, dashboard, CLI, dead-letter inspection and replay, queue and
  per-activity pause/resume, execution lineage and parked-awaitable
  diagnostics, audit trails, search attributes, and telemetry hooks.
- Safer production defaults: mutating management routes fail closed outside
  the `dev` profile, activities stop after a 10-minute start-to-close default,
  every run's history is capped, and retry, re-dispatch and cron fires are
  jittered.
- Liveness and readiness probes with a draining state, workers that release
  their claims on shutdown, automatic load shedding by backlog age, and
  optional per-client API rate limiting.
- `HarvestEmbedding`, a single entry point for running Harvest inside a plain
  Axum service with no autumn-web at all.
- Keyed entities: serialized handlers over durable state for each key.
- Durable routes: an Autumn route that hands its work to a keyed workflow, so a
  retry with the same `Idempotency-Key` gets the stored result.
- `autumn-harvest-agent`, an optional crate that runs an LLM agent loop as a
  workflow, with token and cost budgets and replay-as-evaluation.
- Agent profile overlays under ceilings, best-of-N draws with scorers, and a
  context reset for long agent runs.
- `HarvestPlugin` on SQLite, for an Autumn app built on `autumn-web/sqlite`,
  a SQLite fleet app included.
- Cost-aware deferral: a worker holds named activity types while the
  autumn-web `CostSignal` is high, and runs them when it falls.
- Process roles: a `web` replica serves the API, and `worker` replicas run
  the workflows. Operators override run defaults at runtime.

## What's New in 0.12.0

Harvest 0.12.0 moves to autumn-web 0.12. Bump every Harvest crate and
`autumn-web` in one change:

```toml
[dependencies]
autumn-harvest = { version = "0.12", features = ["db"] }
autumn-harvest-plugin = "0.12"
autumn-web = "0.12"
```

A leftover autumn-web 0.11 dependency builds two copies, and `HarvestPlugin`
does not match the app's `AppBuilder`. If you name it, bump `rusqlite` to 0.43
too. With the `metrics-rs` feature, move your exporter to `metrics` 0.25. The
minimum supported Rust version stays at 1.97.

Three changes affect every app:

- TLS uses the `aws-lc-rs` provider and offers post-quantum key exchange
  first. Each build host needs cmake and a C compiler. A peer without ML-KEM
  falls back to a classical group.
- A worker claims up to 8 rows in one statement. Read
  [Batch claim](harvest-claim-batch.md) before you change the cap.
- A claim loop sends a [lean claim](harvest-claim-lean.md) statement first.

New in this release:

- [Agent swarms](harvest-agent-swarm.md): a shared board, fenced claims and a
  merge gate for many durable agents, on Postgres and SQLite.
- [Debounced workflow starts](harvest-debounce.md) on both backends.
- [Durable agents](harvest-durable-agents.md) gain write reversibility (an
  unknown outcome, compensation and a write ledger), imported MCP tools, MCP
  export hints and end-user authorization.
- [The SQLite backend](harvest-sqlite-backend.md) runs DAGs, worker sessions,
  workflow admission, fork and rerun, erasure, codec key rotation and dead
  letters. [HarvestPlugin on SQLite](harvest-sqlite-plugin.md) serves the
  matching routes.
- An operator can require post-quantum TLS, and a WebAssembly publisher can
  sign with ML-DSA-87.
- [Pre-deploy analyses](harvest-dag-and-retry-analyses.md) add a DAG slot
  scheduler, a retry ride-through check and new CLI tapes.

Some behaviors changed. An agent answer moves to the answer route of its
kind. The member crates move under `crates/`, so a path dependency changes.
Turn on a new feature only after every process runs 0.12.0. Before you
deploy, read the
[0.12.0 upgrade guide](https://github.com/autumn-foundation/autumn-harvest/blob/trunk-dev/docs/upgrading/0.12.0.md)
and the
[`autumn-web` 0.12 guide](https://github.com/autumn-foundation/autumn-harvest/blob/trunk-dev/docs/upgrading/autumn-web-0.12.md).
Each change has its own section and check.

## Autumn Integration

Autumn apps wire Harvest in through the plugin. The plugin owns the workflow
runtime lifecycle, mounts the management API, and keeps the web process and
worker pool in the same operational footprint. Outside the `dev` profile, the
management API's mutating routes answer `401` until you declare an auth
boundary for them, for example with `api_with_auth` in place of `api`. The
management API reference covers
[token scopes and the authorizer hook](https://github.com/autumn-foundation/autumn-harvest/blob/trunk-dev/docs/management-api.md#authorization-token-scopes-and-the-authorizer-hook).

```rust
use autumn_harvest::prelude::*;
use autumn_harvest_plugin::HarvestPlugin;
use autumn_web::prelude::*;

#[workflow]
async fn onboarding(ctx: &WorkflowContext, user_id: i64) -> HarvestResult<()> {
    ctx.execute_activity_raw(
        "send_welcome_email",
        serde_json::json!({ "user_id": user_id }),
        "default",
    )
    .await?;

    ctx.timer("follow-up-delay", 30).await?;
    Ok(())
}

#[activity(start_to_close = "30s")]
async fn send_welcome_email(
    _ctx: &ActivityContext,
    input: serde_json::Value,
) -> HarvestResult<serde_json::Value> {
    Ok(serde_json::json!({ "sent": input["user_id"].is_i64() }))
}

#[autumn_web::main]
async fn main() {
    autumn_web::app()
        .plugin(
            HarvestPlugin::new()
                .workflows(workflows![onboarding])
                .activities(activities![send_welcome_email])
                .worker(WorkerConfig::default())
                .api("/api/harvest"),
        )
        .run()
        .await;
}
```

## Guide and Reference

The Harvest guide is folded into this site — the thirteen chapters below the
Harvest heading in the sidebar walk from a bare project skeleton through
activities, durable timers, signals, child workflows, idempotency, reliability
knobs, DAG schedules, worker routing, operations, testing, inbound webhooks,
and Kafka/SQS broker connectors. Running on plain Axum instead of autumn-web?
Take the fork after chapter 2,
[The first workflow on plain Axum](harvest-standalone-axum.md).

- [Start the Harvest guide](harvest-project-skeleton.md)
- [Harvest repository](https://github.com/autumn-foundation/autumn-harvest)
- [autumn-harvest on crates.io](https://crates.io/crates/autumn-harvest)
- [autumn-harvest API docs](https://docs.rs/autumn-harvest)
- [Autumn billing integration example](https://github.com/autumn-foundation/autumn-harvest/tree/trunk-dev/examples/billing-autumn-web)
- [Standalone runner example](https://github.com/autumn-foundation/autumn-harvest/tree/trunk-dev/examples/standalone-runner)

## When to Reach for It

Use `#[scheduled]` or a normal background task when a job is simple, short, and
fine to retry from the top. Use Harvest when the work needs durable state,
operator visibility, external handoffs, replayable history, or multiple steps
that must be recovered precisely after a deploy or crash.
