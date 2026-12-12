#![forbid(unsafe_code)]

//! Pure safe Rust domain engine for `adrkeep`.
//!
//! `adrkeep-core` implements all repository-level Architecture Decision Record (ADR)
//! logic with zero `unsafe` code (`#![forbid(unsafe_code)]`), zero C `-sys` library
//! dependencies, and zero outbound network calls during normal operations (`ADR-0001`).
//!
//! # Data-Flow Architecture
//!
//! ```text
//! .adr.toml / pyproject.toml / .adr / .git/config / ADR_* env
//!                       │
//!                       ▼
//!               config::ResolvedConfig
//!                       │
//!       ┌───────────────┼───────────────┐
//!       ▼               ▼               ▼
//!   parser::        templates::       git::GitClient
//! (Format v1/v2)  (3-tier minijinja)  (hardened git CLI)
//!       │               │               │
//!       └───────┬───────┴───────────────┘
//!               ▼
//!         lifecycle:: (State machine + DAG + index.md)
//!               │
//!       ┌───────┴───────────────┬───────────────────┐
//!       ▼                       ▼                   ▼
//!    audit::                context::           bootstrap::
//! (ADR001-ADR011)   (Scoped I6 + budget)  (AGENTS / .mcp.json)
//! ```
//!
//! # Core Invariants (`I1`–`I6`)
//!
//! - **I1 — Draft & Numeric ID Exclusivity:** Unpromoted drafts use `XXXX-<slug>.md` with
//!   `status: proposed` and `numeric_id = None`; promoted records hold unique 4-digit IDs (`0000`–`9999`).
//! - **I2 — Supersession DAG & Reciprocity:** `supersedes` / `superseded_by` links form a strict
//!   directed acyclic graph with reciprocal backlinks validated prior to disk mutation.
//! - **I3 — Monotonic Terminal States:** `rejected`, `deprecated`, and `superseded` are terminal
//!   sink states; lifecycle commands reject transitions out of them.
//! - **I4 — Format-Preserving Updates:** Format v1 (`MADR 2.1.2`) edits patch bullet metadata
//!   in-place without rewriting prose or converting to Format v2 unless `adr migrate` is invoked.
//! - **I5 — Bounded Waiver TTL:** Archetypes declaring `max_ttl_days` require `review_after`
//!   within `(date, date + max_ttl_days]`.
//! - **I6 — Negative-Constraint Completeness:** Scoped agent context separates active
//!   `accepted` decisions from `do_not_follow` tombstones (`rejected`, `deprecated`, `superseded`).

/// Static governance audit engine (`ADR001`–`ADR011`), repo scanner, and output reporters.
pub mod audit;
/// Idempotent agent skill, `AGENTS.md`, and `.mcp.json` workspace bootstrapper.
pub mod bootstrap;
/// Layered repository configuration resolution (`.adr.toml`, `pyproject.toml`, `.adr`, `.git/config`, `ADR_*`).
pub mod config;
/// Path/diff-scoped agent context resolver, search engine, and token-budget packer (`I6`).
pub mod context;
/// Calendar-date helpers (`jiff`-backed).
pub mod dates;
/// Hardened `std::process::Command` wrapper around the system `git` binary (`ADR-0001`).
pub mod git;
/// ADR lifecycle state machine, supersession DAG validator, and `index.md` renderer.
pub mod lifecycle;
/// Shared serializable domain types, CLI JSON envelopes, and built-in rule/command catalogs.
pub mod models;
/// Dual Format v1 (`MADR 2.1.2`) / Format v2 (`YAML` frontmatter) parser and atomic writer.
pub mod parser;
/// Changelog fragments, SemVer, and release-cut gates (REL001-REL010).
pub mod release;
/// Embedded Draft 2020-12 JSON Schemas served offline by `adr schema`.
pub mod schemas;
/// Deterministic Unicode NFKD-to-ASCII kebab-case slug generator.
pub mod slug;
/// 3-tier sandboxed `minijinja` template resolver and declarative `schema.yaml` contracts.
pub mod templates;
