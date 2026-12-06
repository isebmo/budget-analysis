//! Optional AI providers. Everything works without them.
//!
//! - `gemini`: Google Gemini API (`GEMINI_API_KEY`)
//! - `openrouter`: OpenRouter, any model (`OPENROUTER_API_KEY`)
//! - `claude`: Claude Code CLI (`claude -p`), if installed
//! - `codex`: OpenAI Codex CLI (`codex exec`), if installed
//!
//! Privacy: only merchant keys, amounts and aggregated figures are sent, never
//! account numbers nor raw labels.

use crate::categories;
use crate::classify::MerchantGroup;
use crate::model::fmt_eur;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

pub const PROVIDERS: &[&str] = &["gemini", "openrouter", "claude", "codex"];

pub struct Provider {
    pub name: String,
    pub model: Option<String>,
    /// When chosen automatically: other available providers, tried in order if
    /// this one fails (expired login, quota…).
    pub fallbacks: Vec<String>,
}

fn in_path(bin: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|p| {
        let f = p.join(bin);
        f.is_file() || f.with_extension("exe").is_file()
    })
}

/// Which providers can be used on this machine, in preference order.
pub fn available() -> Vec<&'static str> {
    PROVIDERS
        .iter()
        .copied()
        .filter(|p| match *p {
            "gemini" => std::env::var("GEMINI_API_KEY").is_ok(),
            "openrouter" => std::env::var("OPENROUTER_API_KEY").is_ok(),
            "claude" => in_path("claude"),
            "codex" => in_path("codex"),
            _ => false,
        })
        .collect()
}

impl Provider {
    /// Pick `preferred` if given, otherwise the first available provider.
    pub fn select(preferred: Option<&str>, model: Option<String>) -> Result<Self> {
        let avail = available();
        let name = match preferred {
            Some(p) if PROVIDERS.contains(&p) => {
                if !avail.contains(&p) {
                    bail!("le fournisseur « {p} » n'est pas disponible (clé API absente ou CLI non installée)");
                }
                p
            }
            Some(p) => bail!("fournisseur inconnu « {p} » (choix : {})", PROVIDERS.join(", ")),
            None => avail.first().copied().ok_or_else(|| {
                anyhow!("aucun fournisseur IA : définissez GEMINI_API_KEY ou OPENROUTER_API_KEY, ou installez Claude Code / Codex")
            })?,
        };
        let fallbacks = if preferred.is_none() {
            avail
                .iter()
                .filter(|p| **p != name)
                .map(|p| p.to_string())
                .collect()
        } else {
            vec![]
        };
        Ok(Provider {
            name: name.to_string(),
            model,
            fallbacks,
        })
    }

    pub fn complete(&self, prompt: &str) -> Result<String> {
        match self.complete_one(prompt) {
            Ok(r) => Ok(r),
            Err(first) => {
                for name in &self.fallbacks {
                    // A model name only makes sense for the provider it was set for.
                    let p = Provider {
                        name: name.clone(),
                        model: None,
                        fallbacks: vec![],
                    };
                    if let Ok(r) = p.complete_one(prompt) {
                        return Ok(r);
                    }
                }
                Err(first)
            }
        }
    }

    fn complete_one(&self, prompt: &str) -> Result<String> {
        match self.name.as_str() {
            "gemini" => self.gemini(prompt),
            "openrouter" => self.openrouter(prompt),
            "claude" => self.claude(prompt),
            "codex" => self.codex(prompt),
            other => bail!("fournisseur inconnu {other}"),
        }
    }

    fn http() -> Result<reqwest::blocking::Client> {
        Ok(reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(180))
            .build()?)
    }

    fn gemini(&self, prompt: &str) -> Result<String> {
        let key = std::env::var("GEMINI_API_KEY")?;
        let model = self
            .model
            .clone()
            .unwrap_or_else(|| "gemini-flash-latest".into());
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
        );
        let resp: Value = Self::http()?
            .post(url)
            .header("x-goog-api-key", key)
            .json(&json!({ "contents": [{ "parts": [{ "text": prompt }] }] }))
            .send()?
            .error_for_status()?
            .json()?;
        resp["candidates"][0]["content"]["parts"]
            .as_array()
            .map(|parts| {
                parts
                    .iter()
                    .filter_map(|p| p["text"].as_str())
                    .collect::<String>()
            })
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("réponse Gemini inattendue : {resp}"))
    }

    fn openrouter(&self, prompt: &str) -> Result<String> {
        let key = std::env::var("OPENROUTER_API_KEY")?;
        let model = self
            .model
            .clone()
            .unwrap_or_else(|| "openrouter/auto".into());
        let resp: Value = Self::http()?
            .post("https://openrouter.ai/api/v1/chat/completions")
            .bearer_auth(key)
            .header("X-Title", "Budget Analysis")
            .json(&json!({ "model": model, "messages": [{ "role": "user", "content": prompt }] }))
            .send()?
            .error_for_status()?
            .json()?;
        resp["choices"][0]["message"]["content"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| anyhow!("réponse OpenRouter inattendue : {resp}"))
    }

    fn claude(&self, prompt: &str) -> Result<String> {
        let mut cmd = Command::new("claude");
        cmd.args(["-p", "--output-format", "text", "--tools", ""]);
        if let Some(m) = &self.model {
            cmd.args(["--model", m]);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("lancement de `claude`")?;
        child.stdin.take().unwrap().write_all(prompt.as_bytes())?;
        let out = child.wait_with_output()?;
        if !out.status.success() {
            bail!("claude a échoué : {}", String::from_utf8_lossy(&out.stderr));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn codex(&self, prompt: &str) -> Result<String> {
        let out_file =
            std::env::temp_dir().join(format!("budget-codex-{}.txt", std::process::id()));
        let mut cmd = Command::new("codex");
        cmd.args(["exec", "--skip-git-repo-check", "-s", "read-only", "-o"])
            .arg(&out_file);
        if let Some(m) = &self.model {
            cmd.args(["-m", m]);
        }
        cmd.arg(prompt).current_dir(std::env::temp_dir());
        let out = cmd
            .stdin(Stdio::null())
            .output()
            .context("lancement de `codex`")?;
        if !out.status.success() {
            bail!("codex a échoué : {}", String::from_utf8_lossy(&out.stderr));
        }
        let text = std::fs::read_to_string(&out_file)
            .unwrap_or_else(|_| String::from_utf8_lossy(&out.stdout).into_owned());
        std::fs::remove_file(&out_file).ok();
        Ok(text)
    }
}

/// Extract the first JSON object from a model answer (tolerates ```json fences and prose).
pub fn extract_json(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str(&text[start..=end]).ok()
}

/// Ask the provider a category for each merchant group. Returns merchant → category id.
pub fn suggest_categories(
    p: &Provider,
    groups: &[MerchantGroup],
) -> Result<HashMap<String, String>> {
    let mut result = HashMap::new();
    for chunk in groups.chunks(60) {
        let lines: Vec<String> = chunk
            .iter()
            .map(|g| {
                format!(
                    "- \"{}\" | {} | {} opérations | moyenne {} | {} mois{}",
                    g.merchant,
                    if g.sign < 0 { "dépense" } else { "revenu" },
                    g.count,
                    fmt_eur(g.average),
                    g.months,
                    g.bank_category
                        .as_deref()
                        .map(|c| format!(" | catégorie banque : {c}"))
                        .unwrap_or_default()
                )
            })
            .collect();
        let prompt = format!(
            "Tu classes des opérations bancaires françaises d'un foyer.\n\
             Catégories autorisées (identifiant: description) :\n{}\n\n\
             Pour chaque marchand ci-dessous, choisis UN identifiant de catégorie. \
             Si tu ne peux pas savoir, utilise \"divers\" (dépense) ou \"revenus_autres\" (revenu).\n\
             Réponds UNIQUEMENT avec un objet JSON {{\"MARCHAND\": \"identifiant\"}}, sans texte autour.\n\n{}",
            categories::prompt_list(),
            lines.join("\n")
        );
        let answer = p.complete(&prompt)?;
        let Some(Value::Object(map)) = extract_json(&answer) else {
            bail!(
                "réponse IA non JSON : {}",
                answer.chars().take(300).collect::<String>()
            );
        };
        for (merchant, v) in map {
            if let Some(c) = v.as_str().filter(|c| categories::is_valid(c)) {
                result.insert(merchant, c.to_string());
            }
        }
    }
    Ok(result)
}

/// Personalised written analysis from aggregated figures only.
pub fn narrative_report(
    p: &Provider,
    overview_json: &Value,
    household_json: &Value,
) -> Result<String> {
    let prompt = format!(
        "Tu es un conseiller en budget familial, bienveillant et concret. Voici les chiffres agrégés \
         d'un foyer français (montants en centimes d'euro, dépenses en positif) et son profil.\n\n\
         PROFIL DU FOYER :\n{}\n\nCHIFFRES :\n{}\n\n\
         Rédige en français, en Markdown, une analyse de son train de vie : \
         1) synthèse en 3 phrases ; 2) points forts ; 3) postes à surveiller avec montants ; \
         4) 5 recommandations chiffrées et priorisées (gain mensuel estimé) ; \
         5) un plan d'épargne réaliste au regard de ses objectifs. \
         Ne donne pas de conseil en investissement sur des produits nommés.",
        serde_json::to_string_pretty(household_json)?,
        serde_json::to_string_pretty(overview_json)?
    );
    p.complete(&prompt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_in_fences() {
        let v = extract_json("Voici :\n```json\n{\"NETFLIX\": \"abonnements\"}\n```").unwrap();
        assert_eq!(v["NETFLIX"], "abonnements");
    }
}
