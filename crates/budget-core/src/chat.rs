//! Chat with the budget: the AI answers questions and acts through the same
//! tools as the MCP server ([`crate::tools`]).
//!
//! Every provider is driven through plain text (so the Claude Code and Codex
//! CLIs work too): at each step the model answers with a JSON object, either a
//! tool call or the final reply.

use crate::llm::extract_json;
use crate::tools;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const MAX_STEPS: usize = 8;
/// Tool results longer than this are cut before being shown to the model.
const MAX_RESULT_CHARS: usize = 14_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    /// `user` or `assistant`.
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub tool: String,
    pub args: Value,
    pub ok: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Reply {
    pub reply: String,
    pub steps: Vec<Step>,
    /// A tool changed the data: the app should refresh.
    pub changed: bool,
    /// Screen the app should open (`show` pseudo-tool): `{view, search, category, month, unclassified}`.
    pub show: Option<Value>,
}

/// Pseudo-tool handled by the app itself.
fn show_spec() -> Value {
    json!({
        "name": "show",
        "description": "Ouvrir un écran de l'application pour l'utilisateur. view : dashboard, transactions, classify, analysis, household, settings. Pour transactions, filtres optionnels search, category, month (AAAA-MM), unclassified.",
        "inputSchema": { "type": "object", "properties": {
            "view": { "type": "string" }, "search": { "type": "string" }, "category": { "type": "string" },
            "month": { "type": "string" }, "unclassified": { "type": "boolean" }
        }, "required": ["view"] }
    })
}

fn tool_list() -> String {
    tools::specs()
        .into_iter()
        .chain([show_spec()])
        .map(|t| {
            format!(
                "- {} {} : {}",
                t["name"].as_str().unwrap_or(""),
                t["inputSchema"]["properties"],
                t["description"].as_str().unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn truncate(s: String) -> String {
    if s.chars().count() <= MAX_RESULT_CHARS {
        return s;
    }
    let cut: String = s.chars().take(MAX_RESULT_CHARS).collect();
    format!("{cut}… [tronqué : précisez les filtres]")
}

fn prompt(history: &[Message], trace: &[String], last_step: bool) -> String {
    let conversation = history
        .iter()
        .map(|m| {
            format!(
                "{} : {}",
                if m.role == "user" {
                    "UTILISATEUR"
                } else {
                    "ASSISTANT"
                },
                m.content
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut p = format!(
        "Tu es l'assistant intégré à l'application Budget Analysis, qui analyse le budget d'un foyer français \
         à partir de ses relevés bancaires. Date du jour : {today}.\n\
         Dans les outils, les montants sont en centimes d'euro et les dépenses sont négatives ; \
         dans tes réponses, écris les montants en euros (ex. 1 234,56 €).\n\n\
         OUTILS (nom, paramètres, description) :\n{tools}\n\n\
         PROTOCOLE : réponds UNIQUEMENT par un objet JSON, sans texte autour :\n\
         - {{\"tool\": \"nom\", \"args\": {{…}}}} pour appeler un outil ; tu recevras son résultat puis tu continueras ;\n\
         - {{\"tools\": [{{\"tool\": …, \"args\": …}}, …]}} pour en appeler plusieurs d'un coup quand ils ne dépendent pas l'un de l'autre (plus rapide) ;\n\
         - {{\"reply\": \"…\"}} pour répondre à l'utilisateur (Markdown court, en français).\n\
         Règles : n'invente aucun chiffre, appelle les outils. Va droit au but. \
         Pour une modification (classement, règle, catégorie, profil), fais-la si la demande est claire, \
         sinon demande confirmation. Ne supprime une règle que sur demande explicite. \
         Après une modification, dis ce qui a changé. Utilise « show » quand il est utile de montrer les opérations concernées.\n\n\
         CONVERSATION :\n{conversation}\n",
        today = chrono::Local::now().format("%Y-%m-%d"),
        tools = tool_list(),
    );
    if !trace.is_empty() {
        p.push_str("\nOUTILS DÉJÀ APPELÉS POUR CETTE QUESTION :\n");
        p.push_str(&trace.join("\n"));
        p.push('\n');
    }
    if last_step {
        p.push_str(
            "\nTu ne peux plus appeler d'outil : réponds maintenant avec {\"reply\": \"…\"}.\n",
        );
    }
    p
}

/// Answer the last user message of `history`. `complete` sends a prompt to the
/// model (usually [`crate::llm::Provider::complete`]). `exec` runs a tool on the book;
/// it is called without holding anything else, so the app stays usable while
/// the model thinks.
pub fn run(
    mut complete: impl FnMut(&str) -> Result<String>,
    history: &[Message],
    mut exec: impl FnMut(&str, &Value) -> Result<Value>,
) -> Result<Reply> {
    let mut out = Reply::default();
    let mut trace = Vec::new();
    for step in 0..=MAX_STEPS {
        let answer = complete(&prompt(history, &trace, step == MAX_STEPS))?;
        let Some(v) = extract_json(&answer) else {
            // Not JSON: take the text as the answer.
            out.reply = answer.trim().to_string();
            return Ok(out);
        };
        let calls: Vec<Value> = match (&v["tools"], v["tool"].is_string()) {
            (Value::Array(list), _) if !list.is_empty() => list.clone(),
            (_, true) => vec![v.clone()],
            _ => {
                out.reply = v["reply"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| answer.trim().to_string());
                return Ok(out);
            }
        };
        for c in calls {
            let name = c["tool"].as_str().unwrap_or_default().to_string();
            let args = match &c["args"] {
                Value::Null => json!({}),
                a => a.clone(),
            };
            let result = if name == "show" {
                out.show = Some(args.clone());
                Ok(json!({ "shown": true }))
            } else {
                exec(&name, &args)
            };
            let ok = result.is_ok();
            if ok && name != "show" && !tools::is_read_only(&name) {
                out.changed = true;
            }
            let text = match result {
                Ok(r) => truncate(serde_json::to_string(&r)?),
                Err(e) => format!("ERREUR : {e:#}"),
            };
            trace.push(format!("→ {name} {args}\n  résultat : {text}"));
            out.steps.push(Step {
                tool: name,
                args,
                ok,
            });
        }
    }
    out.reply = "Je n'ai pas réussi à conclure : reformulez ou précisez la question.".into();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_tools_then_replies() {
        let mut answers = vec![
            r#"{"reply": "Vous dépensez **120,00 €** par mois en restaurants."}"#.to_string(),
            r#"{"tool": "show", "args": {"view": "transactions", "category": "restaurants"}}"#
                .into(),
            "```json\n{\"tool\": \"add_rule\", \"args\": {\"pattern\": \"X\"}}\n```".into(),
            r#"{"tools": [{"tool": "spending_by_month", "args": {"category": "restaurants"}}, {"tool": "list_categories"}]}"#.into(),
        ];
        let mut prompts = Vec::new();
        let mut calls = Vec::new();
        let history = [Message {
            role: "user".into(),
            content: "Combien en restaurants ?".into(),
        }];
        let r = run(
            |p| {
                prompts.push(p.to_string());
                Ok(answers.pop().unwrap())
            },
            &history,
            |name, _| {
                calls.push(name.to_string());
                if name == "add_rule" {
                    anyhow::bail!("catégorie manquante")
                }
                Ok(json!({ "total_cents": 12000 }))
            },
        )
        .unwrap();
        assert_eq!(calls, ["spending_by_month", "list_categories", "add_rule"]);
        assert!(r.reply.contains("120,00"));
        assert_eq!(r.steps.len(), 4);
        assert!(!r.steps[2].ok);
        assert!(!r.changed, "a failed change is not a change");
        assert_eq!(r.show.unwrap()["category"], "restaurants");
        // Each step sees the previous results.
        assert!(prompts[3].contains("12000") && prompts[3].contains("ERREUR"));
    }

    #[test]
    fn plain_text_is_the_reply() {
        let r = run(
            |_| Ok("Bonjour !".into()),
            &[Message {
                role: "user".into(),
                content: "salut".into(),
            }],
            |_, _| unreachable!(),
        )
        .unwrap();
        assert_eq!(r.reply, "Bonjour !");
    }
}
