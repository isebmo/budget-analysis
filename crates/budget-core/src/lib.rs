//! Budget Analysis core library.
//!
//! - [`import`]: bank statement parsers (Boursorama CSV for now)
//! - [`store`]: SQLite persistence
//! - [`classify`]: rule engine, merchant grouping, recurrence detection
//! - [`stats`]: monthly figures, category breakdown, lifestyle ratios
//! - [`advice`]: rule-based recommendations, personalised with the [`household`] profile
//! - [`llm`]: optional AI providers (Gemini, OpenRouter, Claude Code CLI, Codex CLI)
//! - [`tools`]: actions for AI agents (MCP server, in-app [`chat`])

pub mod advice;
pub mod book;
pub mod categories;
pub mod chat;
pub mod classify;
pub mod household;
pub mod import;
pub mod llm;
pub mod model;
pub mod normalize;
pub mod report;
pub mod stats;
pub mod store;
pub mod tools;

pub use book::{Book, Event, LocalConfig};
pub use model::{Money, Source, Transaction};
pub use store::Store;
