//! The "book": a household's budget data, shareable through any synced folder.
//!
//! Source of truth = an append-only event log per device, stored in the *vault*
//! folder (`<vault>/events/<device>.jsonl`). Each machine only ever appends to its
//! own file, so Google Drive, iCloud Drive, Dropbox, OneDrive or Syncthing never
//! see two machines writing the same file: no sync conflicts.
//!
//! The SQLite database is a local, disposable cache, rebuilt by replaying every
//! device's log in timestamp order (last writer wins) whenever another device's
//! file changed. Secrets (API keys) and per-machine preferences stay in the local
//! config, never in the vault.

use crate::import::stable_hash;
use crate::model::{Source, Transaction};
use crate::store::{data_dir, Store};
use anyhow::{Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Import {
        transactions: Vec<Transaction>,
    },
    Categorize {
        ids: Vec<String>,
        category: Option<String>,
        source: Option<Source>,
    },
    RuleAdd {
        pattern: String,
        category: String,
        sign: i8,
        /// Exact amount in cents, 0 = any (absent in logs written by v0.1).
        #[serde(default, skip_serializing_if = "is_zero")]
        amount: i64,
    },
    RuleDelete {
        pattern: String,
        sign: i8,
        #[serde(default, skip_serializing_if = "is_zero")]
        amount: i64,
    },
    Note {
        id: String,
        note: Option<String>,
    },
    Setting {
        key: String,
        value: serde_json::Value,
    },
}

fn is_zero(v: &i64) -> bool {
    *v == 0
}

#[derive(Debug, Serialize, Deserialize)]
struct Envelope {
    ts: String,
    dev: String,
    #[serde(flatten)]
    ev: Event,
}

/// Per-machine configuration (`<data_dir>/config.json`). Never synced.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalConfig {
    pub vault: PathBuf,
    pub device_id: String,
    pub device_name: String,
    #[serde(default)]
    pub llm_provider: Option<String>,
    #[serde(default)]
    pub llm_model: Option<String>,
}

impl LocalConfig {
    pub fn path() -> PathBuf {
        data_dir().join("config.json")
    }

    pub fn load_or_create() -> Result<Self> {
        let p = Self::path();
        if let Ok(s) = fs::read_to_string(&p) {
            return serde_json::from_str(&s).with_context(|| format!("lecture de {}", p.display()));
        }
        let name = std::env::var("HOSTNAME")
            .ok()
            .or_else(|| {
                std::process::Command::new("hostname")
                    .output()
                    .ok()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            })
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "appareil".into());
        let seed = format!(
            "{name}|{}|{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        );
        let cfg = LocalConfig {
            vault: data_dir().join("vault"),
            device_id: stable_hash(&seed)[..10].to_string(),
            device_name: name,
            llm_provider: None,
            llm_model: None,
        };
        cfg.save()?;
        Ok(cfg)
    }

    pub fn save(&self) -> Result<()> {
        let p = Self::path();
        fs::create_dir_all(p.parent().unwrap())?;
        fs::write(&p, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }
}

pub struct Book {
    pub config: LocalConfig,
    store: Store,
}

impl Book {
    /// Open the book of this machine (vault from config, or `BUDGET_VAULT`).
    pub fn open() -> Result<Self> {
        let mut config = LocalConfig::load_or_create()?;
        if let Ok(v) = std::env::var("BUDGET_VAULT") {
            config.vault = PathBuf::from(v);
        }
        Self::open_with(config)
    }

    pub fn open_with(config: LocalConfig) -> Result<Self> {
        let key = stable_hash(&config.vault.to_string_lossy());
        let cache = data_dir().join("cache").join(format!("{key}.db"));
        Self::open_at(config, &cache)
    }

    /// Open with an explicit cache database path.
    pub fn open_at(config: LocalConfig, cache: &Path) -> Result<Self> {
        fs::create_dir_all(config.vault.join("events"))
            .with_context(|| format!("création du coffre {}", config.vault.display()))?;
        let store = Store::open(cache)?;
        let mut book = Book { config, store };
        book.refresh()?;
        Ok(book)
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn vault(&self) -> &Path {
        &self.config.vault
    }

    fn events_dir(&self) -> PathBuf {
        self.config.vault.join("events")
    }

    fn own_log(&self) -> PathBuf {
        self.events_dir()
            .join(format!("{}.jsonl", self.config.device_id))
    }

    /// Fingerprint of every log file (name + size), to detect remote changes cheaply.
    fn signature(&self) -> Result<String> {
        let mut parts = Vec::new();
        for e in fs::read_dir(self.events_dir())? {
            let e = e?;
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".jsonl") {
                parts.push(format!("{name}:{}", e.metadata()?.len()));
            }
        }
        parts.sort();
        Ok(parts.join(","))
    }

    /// Rebuild the cache if any log changed since last time. Returns true if rebuilt.
    pub fn refresh(&mut self) -> Result<bool> {
        let sig = self.signature()?;
        if self.store.meta_get("signature")?.as_deref() == Some(sig.as_str()) {
            return Ok(false);
        }
        self.rebuild()?;
        Ok(true)
    }

    /// Replay every device's log into a fresh cache.
    pub fn rebuild(&mut self) -> Result<RebuildStats> {
        let mut entries: Vec<(String, String, usize, Event)> = Vec::new();
        let mut stats = RebuildStats::default();
        for e in fs::read_dir(self.events_dir())? {
            let path = e?.path();
            if path.extension().and_then(|x| x.to_str()) != Some("jsonl") {
                continue;
            }
            stats.devices += 1;
            let f = fs::File::open(&path)?;
            for (i, line) in BufReader::new(f).lines().enumerate() {
                let Ok(line) = line else { continue };
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<Envelope>(&line) {
                    Ok(env) => entries.push((env.ts, env.dev, i, env.ev)),
                    // A half-synced last line: it will be read on the next refresh.
                    Err(_) => stats.unreadable += 1,
                }
            }
        }
        entries.sort_by(|a, b| (&a.0, &a.1, a.2).cmp(&(&b.0, &b.1, b.2)));
        self.store.begin()?;
        self.store.reset()?;
        for (_, _, _, ev) in &entries {
            self.apply_local(ev)?;
        }
        self.store.commit()?;
        stats.events = entries.len();
        self.store.meta_set("signature", &self.signature()?)?;
        Ok(stats)
    }

    fn apply_local(&mut self, ev: &Event) -> Result<()> {
        match ev {
            Event::Import { transactions } => {
                self.store.insert(transactions)?;
            }
            Event::Categorize {
                ids,
                category,
                source,
            } => {
                self.store.set_category(ids, category.as_deref(), *source)?;
            }
            Event::RuleAdd {
                pattern,
                category,
                sign,
                amount,
            } => self.store.add_rule(pattern, category, *sign, *amount)?,
            Event::RuleDelete {
                pattern,
                sign,
                amount,
            } => {
                self.store.delete_rule(pattern, *sign, *amount)?;
            }
            Event::Note { id, note } => {
                self.store.set_note(id, note.as_deref())?;
            }
            Event::Setting { key, value } => self.store.set_setting(key, value)?,
        }
        Ok(())
    }

    /// Record an event in this device's log, then apply it to the cache.
    pub fn record(&mut self, ev: Event) -> Result<()> {
        // Pick up other devices' changes first so the cache stays consistent.
        self.refresh()?;
        let env = Envelope {
            ts: Utc::now().format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string(),
            dev: self.config.device_id.clone(),
            ev,
        };
        let mut line = serde_json::to_string(&env)?;
        line.push('\n');
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.own_log())?;
        f.write_all(line.as_bytes())?;
        f.sync_data().ok();
        self.apply_local(&env.ev)?;
        self.store.meta_set("signature", &self.signature()?)?;
        Ok(())
    }

    // ---- convenience mutations -------------------------------------------------

    /// Import transactions; those already known are skipped. Returns the number added.
    pub fn import(&mut self, txs: Vec<Transaction>) -> Result<usize> {
        let known: HashSet<String> = self.store.all()?.into_iter().map(|t| t.id).collect();
        let fresh: Vec<Transaction> = txs.into_iter().filter(|t| !known.contains(&t.id)).collect();
        let n = fresh.len();
        // Keep log lines reasonably small.
        for chunk in fresh.chunks(500) {
            self.record(Event::Import {
                transactions: chunk.to_vec(),
            })?;
        }
        Ok(n)
    }

    pub fn categorize(
        &mut self,
        ids: Vec<String>,
        category: Option<String>,
        source: Option<Source>,
    ) -> Result<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        let n = ids.len();
        self.record(Event::Categorize {
            ids,
            category,
            source,
        })?;
        Ok(n)
    }

    /// `amount`: exact amount in cents the transaction must have, 0 = any.
    pub fn add_rule(&mut self, pattern: &str, category: &str, sign: i8, amount: i64) -> Result<()> {
        self.record(Event::RuleAdd {
            pattern: crate::normalize::fold(pattern),
            category: category.to_string(),
            sign,
            amount,
        })
    }

    pub fn delete_rule(&mut self, pattern: &str, sign: i8, amount: i64) -> Result<()> {
        self.record(Event::RuleDelete {
            pattern: crate::normalize::fold(pattern),
            sign,
            amount,
        })
    }

    pub fn set_note(&mut self, id: &str, note: Option<String>) -> Result<()> {
        self.record(Event::Note {
            id: id.to_string(),
            note,
        })
    }

    pub fn set_setting<T: Serialize>(&mut self, key: &str, value: &T) -> Result<()> {
        self.record(Event::Setting {
            key: key.to_string(),
            value: serde_json::to_value(value)?,
        })
    }

    /// Write a shareable document into `<vault>/reports/`.
    pub fn write_report(&self, file_name: &str, content: &str) -> Result<PathBuf> {
        let dir = self.config.vault.join("reports");
        fs::create_dir_all(&dir)?;
        let p = dir.join(file_name);
        fs::write(&p, content)?;
        Ok(p)
    }

    /// Point this machine at another vault folder. With `migrate`, this device's
    /// existing log is copied there (to move local data into a shared folder).
    pub fn switch_vault(
        mut config: LocalConfig,
        new_vault: &Path,
        migrate: bool,
    ) -> Result<LocalConfig> {
        let new_events = new_vault.join("events");
        fs::create_dir_all(&new_events)?;
        if migrate {
            let old_events = config.vault.join("events");
            if old_events.exists() && old_events != new_events {
                for e in fs::read_dir(&old_events)? {
                    let p = e?.path();
                    if p.extension().and_then(|x| x.to_str()) == Some("jsonl") {
                        let dest = new_events.join(p.file_name().unwrap());
                        if !dest.exists() {
                            fs::copy(&p, &dest)?;
                        }
                    }
                }
            }
        }
        config.vault = new_vault.to_path_buf();
        config.save()?;
        Ok(config)
    }

    pub fn devices(&self) -> Result<Vec<(String, u64)>> {
        let mut out = Vec::new();
        for e in fs::read_dir(self.events_dir())? {
            let e = e?;
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(id) = name.strip_suffix(".jsonl") {
                out.push((id.to_string(), e.metadata()?.len()));
            }
        }
        out.sort();
        Ok(out)
    }
}

#[derive(Debug, Default)]
pub struct RebuildStats {
    pub devices: usize,
    pub events: usize,
    pub unreadable: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(vault: &Path, id: &str) -> LocalConfig {
        LocalConfig {
            vault: vault.to_path_buf(),
            device_id: id.into(),
            device_name: id.into(),
            llm_provider: None,
            llm_model: None,
        }
    }

    #[test]
    fn two_devices_share_a_vault() {
        let root = std::env::temp_dir().join(format!("budget-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let vault = root.join("shared");
        let sample = crate::import::boursorama::parse(
            "dateOp;dateVal;label;category;categoryParent;supplierFound;amount\n\
             2024-03-12;2024-03-12;CARTE NETFLIX;;;;-13,49\n\
             2024-03-13;2024-03-13;CARTE BOULANGERIE DUPONT;;;;-4,20\n",
        )
        .unwrap();

        let mut a = Book::open_at(cfg(&vault, "aaa"), &root.join("a.db")).unwrap();
        assert_eq!(a.import(sample.transactions.clone()).unwrap(), 2);
        // Re-import is a no-op.
        assert_eq!(a.import(sample.transactions.clone()).unwrap(), 0);

        let mut b = Book::open_at(cfg(&vault, "bbb"), &root.join("b.db")).unwrap();
        assert_eq!(b.store().count().unwrap(), (2, 0));
        let id = b.store().all().unwrap()[0].id.clone();
        b.categorize(vec![id.clone()], Some("loisirs".into()), Some(Source::User))
            .unwrap();
        b.add_rule("NETFLIX", "abonnements", -1, 0).unwrap();

        // A sees B's changes after refresh.
        assert!(a.refresh().unwrap());
        let t = a
            .store()
            .all()
            .unwrap()
            .into_iter()
            .find(|t| t.id == id)
            .unwrap();
        assert_eq!(t.category.as_deref(), Some("loisirs"));
        assert_eq!(a.store().rules().unwrap().len(), 1);
        assert_eq!(a.devices().unwrap().len(), 2);
        fs::remove_dir_all(&root).ok();
    }
}
