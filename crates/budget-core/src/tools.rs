//! Actions an AI agent can run on the budget. Shared by the MCP server
//! (`budget mcp`) and the chat built into the desktop app.

use crate::{
    advice,
    categories::{self, Bucket},
    classify,
    household::{self, Household},
    import::boursorama,
    report, stats,
    store::Filter,
    Book, Money, Source,
};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required }
    })
}

/// Tool descriptions, in MCP format (`name`, `description`, `inputSchema`).
pub fn specs() -> Vec<Value> {
    let months = json!({ "type": "integer", "description": "Limiter aux N derniers mois" });
    vec![
        tool("budget_summary", "Vue d'ensemble : revenus, dépenses, épargne par mois, par catégorie, charges récurrentes, ratios essentiel/confort.", json!({ "months": months }), &[]),
        tool("spending_by_month", "Total mois par mois des opérations d'une catégorie et/ou contenant un texte (dépenses en positif). Pour répondre à « combien je dépense en X par mois ».", json!({
            "category": { "type": "string", "description": "Identifiant de catégorie" },
            "search": { "type": "string", "description": "Texte dans le libellé (ex. AMAZON)" },
            "months": months
        }), &[]),
        tool("recommendations", "Recommandations personnalisées (règles locales, tient compte du profil du foyer).", json!({ "months": months }), &[]),
        tool("list_transactions", "Lister des opérations, les plus récentes d'abord.", json!({
            "from": { "type": "string", "description": "AAAA-MM-JJ" },
            "to": { "type": "string", "description": "AAAA-MM-JJ" },
            "category": { "type": "string" },
            "unclassified": { "type": "boolean" },
            "search": { "type": "string", "description": "Texte dans le libellé" },
            "limit": { "type": "integer", "default": 100 }
        }), &[]),
        tool("list_categories", "Catégories disponibles (identifiant, libellé, type essentiel/confort/épargne/revenu/interne).", json!({}), &[]),
        tool("add_category", "Créer une catégorie personnalisée. bucket : needs (essentiel), wants (confort), savings (épargne), income (revenus), internal (exclue de l'analyse).", json!({
            "label": { "type": "string" },
            "bucket": { "type": "string", "enum": ["needs", "wants", "savings", "income", "internal"] }
        }), &["label", "bucket"]),
        tool("unclassified_merchants", "Opérations non classées regroupées par marchand, récurrentes d'abord.", json!({
            "recurring_only": { "type": "boolean" },
            "limit": { "type": "integer", "default": 50 }
        }), &[]),
        tool("classify_merchant", "Classer toutes les opérations non classées d'un marchand et mémoriser la règle.", json!({
            "merchant": { "type": "string", "description": "Clé marchand telle que renvoyée par unclassified_merchants" },
            "category": { "type": "string" },
            "remember": { "type": "boolean", "default": true }
        }), &["merchant", "category"]),
        tool("set_transaction_category", "Classer une opération précise.", json!({
            "id": { "type": "string" }, "category": { "type": "string" }
        }), &["id", "category"]),
        tool("add_rule", "Règle : tout libellé contenant le motif va dans la catégorie (sign -1 dépenses, 1 revenus, 0 tout). Avec amount_cents, seulement les opérations de ce montant exact (ex. -147906).", json!({
            "pattern": { "type": "string" }, "category": { "type": "string" }, "sign": { "type": "integer", "default": 0 },
            "amount_cents": { "type": "integer", "description": "Montant exact en centimes, signé (dépense négative)" }
        }), &["pattern", "category"]),
        tool("delete_rule", "Supprimer une règle (revert: déclasser les opérations qu'elle avait classées, puis reclasser automatiquement).", json!({
            "pattern": { "type": "string" }, "sign": { "type": "integer", "default": 0 },
            "amount_cents": { "type": "integer" }, "revert": { "type": "boolean", "default": false }
        }), &["pattern"]),
        tool("list_rules", "Règles de classement apprises.", json!({}), &[]),
        tool("auto_classify", "Relancer le classement automatique.", json!({}), &[]),
        tool("import_boursorama", "Importer un export CSV Boursorama (chemin absolu).", json!({ "path": { "type": "string" } }), &["path"]),
        tool("get_household", "Profil du foyer (adultes, âges des enfants, revenus, logement, objectifs).", json!({}), &[]),
        tool("set_household", "Mettre à jour le profil du foyer (champs fournis uniquement).", json!({
            "adults": { "type": "integer" },
            "children_ages": { "type": "array", "items": { "type": "integer" } },
            "monthly_income": { "type": "number", "description": "Revenu net mensuel (€)" },
            "housing": { "type": "string", "enum": ["proprietaire", "accedant", "locataire", "heberge"] },
            "housing_cost": { "type": "number" },
            "city": { "type": "string" },
            "savings_target_pct": { "type": "number" },
            "goals": { "type": "string" }
        }), &[]),
        tool("write_report", "Écrire le rapport Markdown dans le dossier partagé (reports/). Le paramètre analysis permet d'y joindre votre propre analyse.", json!({
            "months": months,
            "analysis": { "type": "string", "description": "Analyse rédigée par l'agent (Markdown)" }
        }), &[]),
    ]
}

/// Whether the tool only reads data (the others change it).
pub fn is_read_only(name: &str) -> bool {
    matches!(
        name,
        "budget_summary"
            | "spending_by_month"
            | "recommendations"
            | "list_transactions"
            | "list_categories"
            | "unclassified_merchants"
            | "list_rules"
            | "get_household"
    )
}

fn months(args: &Value) -> Option<u32> {
    args["months"].as_u64().map(|m| m as u32)
}

fn str_arg<'a>(args: &'a Value, k: &str) -> Result<&'a str> {
    args[k]
        .as_str()
        .ok_or_else(|| anyhow!("paramètre « {k} » manquant"))
}

fn check_category(c: &str) -> Result<()> {
    if !categories::is_valid(c) {
        bail!("catégorie inconnue « {c} » (voir list_categories)");
    }
    Ok(())
}

fn overview(book: &Book, m: Option<u32>) -> Result<stats::Overview> {
    stats::overview(&stats::window(&book.store().all()?, m))
        .ok_or_else(|| anyhow!("aucune opération importée"))
}

fn household(book: &Book) -> Result<Option<Household>> {
    book.store()
        .get_setting::<Household>(household::SETTING_KEY)
}

/// Run a tool. Picks up changes made on other devices first.
pub fn call(book: &mut Book, name: &str, args: &Value) -> Result<Value> {
    book.refresh()?;
    Ok(match name {
        "budget_summary" => serde_json::to_value(overview(book, months(args))?)?,
        "spending_by_month" => {
            let category = args["category"].as_str().filter(|c| !c.is_empty());
            if let Some(c) = category {
                check_category(c)?;
            }
            let txs = book.store().list(&Filter {
                category: category.map(str::to_owned),
                search: args["search"].as_str().map(str::to_owned),
                ..Default::default()
            })?;
            // Same window as the other figures: the last N months of the whole history.
            let all = book.store().all()?;
            let start = stats::window(&all, months(args))
                .iter()
                .map(|t| t.date)
                .min();
            let mut per_month: BTreeMap<String, (Money, usize)> = BTreeMap::new();
            for t in txs.iter().filter(|t| start.is_none_or(|s| t.date >= s)) {
                let e = per_month
                    .entry(t.date.format("%Y-%m").to_string())
                    .or_default();
                e.0 -= t.amount;
                e.1 += 1;
            }
            let total: Money = per_month.values().map(|v| v.0).sum();
            let n = per_month.len().max(1) as i64;
            json!({
                "amounts": "centimes, dépenses en positif, remboursements et revenus en négatif",
                "months": per_month.iter().map(|(m, (a, c))| json!({ "month": m, "total_cents": a, "count": c })).collect::<Vec<_>>(),
                "total_cents": total,
                "monthly_average_cents": total / n,
            })
        }
        "recommendations" => {
            let o = overview(book, months(args))?;
            serde_json::to_value(advice::recommendations(&o, household(book)?.as_ref()))?
        }
        "list_transactions" => {
            let date = |k: &str| args[k].as_str().and_then(|s| s.parse().ok());
            let txs = book.store().list(&Filter {
                from: date("from"),
                to: date("to"),
                category: args["category"].as_str().map(str::to_owned),
                unclassified_only: args["unclassified"].as_bool().unwrap_or(false),
                search: args["search"].as_str().map(str::to_owned),
                limit: Some(args["limit"].as_u64().unwrap_or(100) as usize),
            })?;
            json!(txs
                .iter()
                .map(|t| json!({
                    "id": t.id, "date": t.date, "label": t.label, "merchant": t.merchant,
                    "amount_cents": t.amount, "category": t.category, "source": t.source,
                    "bank_category": t.bank_category, "note": t.note
                }))
                .collect::<Vec<_>>())
        }
        "list_categories" => serde_json::to_value(categories::visible())?,
        "add_category" => {
            let bucket: Bucket = serde_json::from_value(args["bucket"].clone())
                .map_err(|_| anyhow!("type inconnu (needs, wants, savings, income, internal)"))?;
            let id = book.add_category(str_arg(args, "label")?, bucket)?;
            json!({ "id": id })
        }
        "unclassified_merchants" => {
            let txs = book.store().list(&Filter {
                unclassified_only: true,
                ..Default::default()
            })?;
            let mut groups = classify::group_by_merchant(&txs);
            if args["recurring_only"].as_bool().unwrap_or(false) {
                groups.retain(|g| g.recurring);
            }
            groups.truncate(args["limit"].as_u64().unwrap_or(50) as usize);
            serde_json::to_value(groups)?
        }
        "classify_merchant" => {
            let merchant = str_arg(args, "merchant")?;
            let category = str_arg(args, "category")?;
            check_category(category)?;
            let txs = book.store().list(&Filter {
                unclassified_only: true,
                ..Default::default()
            })?;
            let groups: Vec<_> = classify::group_by_merchant(&txs)
                .into_iter()
                .filter(|g| g.merchant == merchant)
                .collect();
            if groups.is_empty() {
                bail!("aucune opération non classée pour « {merchant} »");
            }
            let remember = args["remember"].as_bool().unwrap_or(true);
            let mut n = 0;
            for g in &groups {
                n += classify::classify_group(book, g, category, remember)?;
            }
            json!({ "classified": n })
        }
        "set_transaction_category" => {
            let id = str_arg(args, "id")?;
            let category = str_arg(args, "category")?;
            check_category(category)?;
            let n = book.categorize(
                vec![id.to_string()],
                Some(category.to_string()),
                Some(Source::User),
            )?;
            json!({ "classified": n })
        }
        "add_rule" => {
            let category = str_arg(args, "category")?;
            check_category(category)?;
            let sign = args["sign"].as_i64().unwrap_or(0).clamp(-1, 1) as i8;
            let amount = args["amount_cents"].as_i64().unwrap_or(0);
            let n = classify::add_rule_and_apply(
                book,
                str_arg(args, "pattern")?,
                category,
                sign,
                amount,
            )?;
            json!({ "reclassified": n })
        }
        "delete_rule" => {
            let amount = args["amount_cents"].as_i64().unwrap_or(0);
            let sign = if amount != 0 {
                amount.signum() as i8
            } else {
                args["sign"].as_i64().unwrap_or(0).clamp(-1, 1) as i8
            };
            let n = classify::delete_rule(
                book,
                str_arg(args, "pattern")?,
                sign,
                amount,
                args["revert"].as_bool().unwrap_or(false),
            )?;
            json!({ "unclassified": n })
        }
        "list_rules" => serde_json::to_value(book.store().rules()?)?,
        "auto_classify" => serde_json::to_value(classify::auto_classify(book)?)?,
        "import_boursorama" => {
            let r = boursorama::parse_file(std::path::Path::new(str_arg(args, "path")?))?;
            let read = r.transactions.len();
            let added = book.import(r.transactions)?;
            let auto = classify::auto_classify(book)?;
            json!({ "read": read, "added": added, "skipped_lines": r.skipped.len(), "auto_classify": auto })
        }
        "get_household" => {
            let h = household(book)?;
            json!({ "household": h, "consumption_units": h.as_ref().map(|h| h.consumption_units()) })
        }
        "set_household" => {
            let mut cur = serde_json::to_value(household(book)?.unwrap_or_default())?;
            if let (Some(obj), Some(upd)) = (cur.as_object_mut(), args.as_object()) {
                for (k, v) in upd {
                    obj.insert(k.clone(), v.clone());
                }
            }
            let h: Household = serde_json::from_value(cur)?;
            book.set_setting(household::SETTING_KEY, &h)?;
            serde_json::to_value(&h)?
        }
        "write_report" => {
            let o = overview(book, months(args))?;
            let h = household(book)?;
            let adv = advice::recommendations(&o, h.as_ref());
            let md = report::markdown(&o, h.as_ref(), &adv, args["analysis"].as_str());
            let path = book.write_report(
                &format!("analyse-{}.md", chrono::Local::now().format("%Y-%m-%d")),
                &md,
            )?;
            json!({ "path": path })
        }
        other => bail!("outil inconnu : {other}"),
    })
}
