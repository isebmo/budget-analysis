//! Markdown report, readable by anyone who has access to the shared folder.

use crate::advice::{Advice, Level};
use crate::household::Household;
use crate::model::fmt_eur;
use crate::stats::Overview;

pub fn markdown(
    o: &Overview,
    h: Option<&Household>,
    advice: &[Advice],
    ai: Option<&str>,
) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "# Analyse du budget\n\nPériode : {} → {} ({} mois, {} opérations)\n\n",
        o.from, o.to, o.months_count, o.transactions
    ));
    if let Some(h) = h {
        s.push_str(&format!(
            "Foyer : {} adulte(s), {} enfant(s), {:.1} unités de consommation{}\n\n",
            h.adults,
            h.children_ages.len(),
            h.consumption_units(),
            h.city
                .as_deref()
                .map(|c| format!(", {c}"))
                .unwrap_or_default()
        ));
    }
    s.push_str("## En moyenne par mois\n\n| | Montant |\n|---|---:|\n");
    s.push_str(&format!("| Revenus | {} |\n", fmt_eur(o.avg_income)));
    s.push_str(&format!(
        "| Dépenses (hors épargne) | {} |\n",
        fmt_eur(o.avg_spending)
    ));
    s.push_str(&format!(
        "| Épargne placée | {} |\n",
        fmt_eur(o.avg_savings)
    ));
    s.push_str(&format!(
        "| Capacité d'épargne | {:.0} % |\n",
        o.savings_rate_pct
    ));
    s.push_str(&format!(
        "| Essentiel / confort | {:.0} % / {:.0} % des revenus |\n\n",
        o.needs_pct, o.wants_pct
    ));

    s.push_str("## Par mois\n\n| Mois | Revenus | Dépenses | Épargne | Solde |\n|---|---:|---:|---:|---:|\n");
    for m in &o.months {
        s.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            m.month,
            fmt_eur(m.income),
            fmt_eur(m.spending),
            fmt_eur(m.savings),
            fmt_eur(m.balance)
        ));
    }

    s.push_str(
        "\n## Par catégorie\n\n| Catégorie | Total | / mois | Part |\n|---|---:|---:|---:|\n",
    );
    for c in &o.categories {
        s.push_str(&format!(
            "| {} | {} | {} | {:.1} % |\n",
            c.label,
            fmt_eur(c.total),
            fmt_eur(c.monthly_average),
            c.share_pct
        ));
    }

    if !o.recurring.is_empty() {
        let total: i64 = o.recurring.iter().map(|r| r.monthly_amount).sum();
        s.push_str(&format!("\n## Charges récurrentes ({} / mois)\n\n| Marchand | / mois | Catégorie | Mois vus |\n|---|---:|---|---:|\n", fmt_eur(total)));
        for r in &o.recurring {
            s.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                r.merchant,
                fmt_eur(r.monthly_amount),
                r.category.as_deref().unwrap_or("—"),
                r.months_seen
            ));
        }
    }

    s.push_str("\n## Recommandations\n\n");
    for a in advice {
        let icon = match a.level {
            Level::Alert => "🔴",
            Level::Warning => "🟠",
            Level::Tip => "💡",
            Level::Good => "🟢",
        };
        s.push_str(&format!("- {icon} **{}** — {}\n", a.title, a.detail));
    }
    if let Some(ai) = ai {
        s.push_str("\n## Analyse IA\n\n");
        s.push_str(ai.trim());
        s.push('\n');
    }
    s
}
