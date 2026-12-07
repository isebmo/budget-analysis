//! Minimal MCP server (JSON-RPC 2.0 over stdio, one message per line) exposing
//! the budget to an AI agent: Claude Code, Codex, Claude Desktop, etc.

use anyhow::Result;
use budget_core::{tools, Book};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

const PROTOCOL: &str = "2025-06-18";

pub fn serve() -> Result<()> {
    let mut book = Book::open()?;
    let stdin = io::stdin();
    let mut out = io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                write(
                    &mut out,
                    json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":e.to_string()}}),
                )?;
                continue;
            }
        };
        let Some(id) = msg.get("id").cloned() else {
            continue;
        }; // notification
        let method = msg["method"].as_str().unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let resp = match method {
            "initialize" => Ok(json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "budget-analysis", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Budget d'un foyer (montants en centimes d'euro, dépenses négatives). \
                    Pour classer : unclassified_merchants puis classify_merchant (mémorise une règle). \
                    Pour analyser : budget_summary, recommendations, get_household."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools::specs() })),
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                Ok(match tools::call(&mut book, name, &args) {
                    Ok(v) => {
                        json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&v)? }] })
                    }
                    Err(e) => {
                        json!({ "content": [{ "type": "text", "text": format!("Erreur : {e:#}") }], "isError": true })
                    }
                })
            }
            _ => Err(json!({"code":-32601,"message":format!("méthode inconnue : {method}")})),
        };
        let reply = match resp {
            Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
            Err(error) => json!({"jsonrpc":"2.0","id":id,"error":error}),
        };
        write(&mut out, reply)?;
    }
    Ok(())
}

fn write(out: &mut impl Write, v: Value) -> Result<()> {
    writeln!(out, "{}", serde_json::to_string(&v)?)?;
    out.flush()?;
    Ok(())
}
