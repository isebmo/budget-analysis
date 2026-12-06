//! SQLite persistence (single file, local only).

use crate::model::{Money, Source, Transaction};
use anyhow::{Context, Result};
use chrono::NaiveDate;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};

pub struct Store {
    conn: Connection,
}

#[derive(Debug, Clone, Serialize)]
pub struct Rule {
    pub id: i64,
    /// Folded text that must appear in the merchant key (or the label).
    pub pattern: String,
    pub category: String,
    /// Restrict to expenses (`-1`), income (`1`) or both (`0`).
    pub sign: i8,
    /// Exact amount in cents the transaction must have; 0 = any amount.
    pub amount: Money,
}

#[derive(Debug, Default, Clone)]
pub struct Filter {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub category: Option<String>,
    pub unclassified_only: bool,
    pub search: Option<String>,
    pub limit: Option<usize>,
}

/// Per-machine application directory (config, local cache, default vault).
pub fn data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("BUDGET_HOME") {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                let h = PathBuf::from(h);
                if cfg!(target_os = "macos") {
                    h.join("Library/Application Support")
                } else {
                    h.join(".local/share")
                }
            })
        })
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("budget-analysis")
}

const SCHEMA_VERSION: &str = "2";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS transactions (
    id TEXT PRIMARY KEY,
    date TEXT NOT NULL,
    value_date TEXT,
    label TEXT NOT NULL,
    merchant TEXT NOT NULL,
    amount INTEGER NOT NULL,
    bank_category TEXT,
    bank_category_parent TEXT,
    account TEXT,
    category TEXT,
    source TEXT,
    note TEXT,
    imported_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS tx_date ON transactions(date);
CREATE INDEX IF NOT EXISTS tx_merchant ON transactions(merchant);
CREATE TABLE IF NOT EXISTS rules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    pattern TEXT NOT NULL,
    category TEXT NOT NULL,
    sign INTEGER NOT NULL DEFAULT 0,
    amount INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(pattern, sign, amount)
);
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

fn row_to_tx(r: &Row) -> rusqlite::Result<Transaction> {
    let d = |s: String| NaiveDate::parse_from_str(&s, "%Y-%m-%d").unwrap_or_default();
    Ok(Transaction {
        id: r.get(0)?,
        date: d(r.get(1)?),
        value_date: r.get::<_, Option<String>>(2)?.map(d),
        label: r.get(3)?,
        merchant: r.get(4)?,
        amount: r.get(5)?,
        bank_category: r.get(6)?,
        bank_category_parent: r.get(7)?,
        account: r.get(8)?,
        category: r.get(9)?,
        source: r
            .get::<_, Option<String>>(10)?
            .as_deref()
            .and_then(Source::parse),
        note: r.get(11)?,
    })
}

const TX_COLS: &str = "id,date,value_date,label,merchant,amount,bank_category,bank_category_parent,account,category,source,note";

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        let conn =
            Connection::open(path).with_context(|| format!("ouverture de {}", path.display()))?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        // The database is only a cache of the event logs: on a schema change,
        // drop it and let `Book::refresh` rebuild it.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )?;
        let version: Option<String> = conn
            .query_row("SELECT value FROM meta WHERE key = 'schema'", [], |r| {
                r.get(0)
            })
            .optional()?;
        if version.as_deref() != Some(SCHEMA_VERSION) {
            conn.execute_batch(
                "DROP TABLE IF EXISTS transactions; DROP TABLE IF EXISTS rules;
                 DROP TABLE IF EXISTS settings; DELETE FROM meta;",
            )?;
            conn.execute_batch(SCHEMA)?;
            conn.execute(
                "INSERT INTO meta (key, value) VALUES ('schema', ?1)",
                [SCHEMA_VERSION],
            )?;
        }
        Ok(Self { conn })
    }

    pub fn in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    /// Insert new transactions; already known ids are ignored. Returns how many were added.
    pub fn insert(&mut self, txs: &[Transaction]) -> Result<usize> {
        let tx = self.conn.savepoint()?;
        let mut added = 0;
        {
            let mut st = tx.prepare(&format!(
                "INSERT OR IGNORE INTO transactions ({TX_COLS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)"
            ))?;
            for t in txs {
                added += st.execute(params![
                    t.id,
                    t.date.to_string(),
                    t.value_date.map(|d| d.to_string()),
                    t.label,
                    t.merchant,
                    t.amount,
                    t.bank_category,
                    t.bank_category_parent,
                    t.account,
                    t.category,
                    t.source.map(Source::as_str),
                    t.note,
                ])?;
            }
        }
        tx.commit()?;
        Ok(added)
    }

    pub fn list(&self, f: &Filter) -> Result<Vec<Transaction>> {
        let mut sql = format!("SELECT {TX_COLS} FROM transactions WHERE 1=1");
        let mut args: Vec<String> = Vec::new();
        if let Some(d) = f.from {
            sql.push_str(" AND date >= ?");
            args.push(d.to_string());
        }
        if let Some(d) = f.to {
            sql.push_str(" AND date <= ?");
            args.push(d.to_string());
        }
        if let Some(c) = &f.category {
            sql.push_str(" AND category = ?");
            args.push(c.clone());
        }
        if f.unclassified_only {
            sql.push_str(" AND category IS NULL");
        }
        if let Some(s) = &f.search {
            sql.push_str(" AND (label LIKE ? OR merchant LIKE ?)");
            let like = format!("%{s}%");
            args.push(like.clone());
            args.push(like);
        }
        sql.push_str(" ORDER BY date DESC, id");
        if let Some(l) = f.limit {
            sql.push_str(&format!(" LIMIT {l}"));
        }
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map(params_from_iter(args.iter()), row_to_tx)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn all(&self) -> Result<Vec<Transaction>> {
        self.list(&Filter::default())
    }

    pub fn set_category(
        &mut self,
        ids: &[String],
        category: Option<&str>,
        source: Option<Source>,
    ) -> Result<usize> {
        let tx = self.conn.savepoint()?;
        let mut n = 0;
        {
            let mut st =
                tx.prepare("UPDATE transactions SET category = ?1, source = ?2 WHERE id = ?3")?;
            for id in ids {
                n += st.execute(params![category, source.map(Source::as_str), id])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    pub fn set_note(&self, id: &str, note: Option<&str>) -> Result<bool> {
        Ok(self.conn.execute(
            "UPDATE transactions SET note = ?1 WHERE id = ?2",
            params![note, id],
        )? > 0)
    }

    pub fn rules(&self) -> Result<Vec<Rule>> {
        let mut st = self.conn.prepare(
            // Most specific first: rules with an amount, then the longest pattern.
            "SELECT id, pattern, category, sign, amount FROM rules
             ORDER BY amount = 0, length(pattern) DESC",
        )?;
        let rows = st.query_map([], |r| {
            Ok(Rule {
                id: r.get(0)?,
                pattern: r.get(1)?,
                category: r.get(2)?,
                sign: r.get(3)?,
                amount: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_rule(&self, pattern: &str, category: &str, sign: i8, amount: Money) -> Result<()> {
        self.conn.execute(
            "INSERT INTO rules (pattern, category, sign, amount) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(pattern, sign, amount) DO UPDATE SET category = excluded.category",
            params![crate::normalize::fold(pattern), category, sign, amount],
        )?;
        Ok(())
    }

    pub fn delete_rule(&self, pattern: &str, sign: i8, amount: Money) -> Result<bool> {
        Ok(self.conn.execute(
            "DELETE FROM rules WHERE pattern = ?1 AND sign = ?2 AND amount = ?3",
            params![pattern, sign, amount],
        )? > 0)
    }

    /// Empty every table (the cache is about to be rebuilt from the event logs).
    pub fn reset(&self) -> Result<()> {
        self.conn
            .execute_batch("DELETE FROM transactions; DELETE FROM rules; DELETE FROM settings;")?;
        Ok(())
    }

    /// Cache bookkeeping that must survive [`Store::reset`].
    pub fn meta_get(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn meta_set(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn begin(&self) -> Result<()> {
        self.conn.execute_batch("BEGIN")?;
        Ok(())
    }

    pub fn commit(&self) -> Result<()> {
        self.conn.execute_batch("COMMIT")?;
        Ok(())
    }

    pub fn get_setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let v: Option<String> = self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(match v {
            Some(s) => Some(serde_json::from_str(&s)?),
            None => None,
        })
    }

    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, serde_json::to_string(value)?],
        )?;
        Ok(())
    }

    pub fn count(&self) -> Result<(usize, usize)> {
        Ok(self.conn.query_row(
            "SELECT count(*), count(category) FROM transactions",
            [],
            |r| Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize)),
        )?)
    }

    pub fn total(&self) -> Result<Money> {
        Ok(self.conn.query_row(
            "SELECT coalesce(sum(amount),0) FROM transactions",
            [],
            |r| r.get(0),
        )?)
    }
}
