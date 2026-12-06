//! Rule-based recommendations. Deterministic and local: the AI report is optional.

use crate::household::Household;
use crate::model::fmt_eur;
use crate::stats::Overview;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Alert,
    Warning,
    Tip,
    Good,
}

#[derive(Debug, Clone, Serialize)]
pub struct Advice {
    pub level: Level,
    pub title: String,
    pub detail: String,
}

fn adv(level: Level, title: impl Into<String>, detail: impl Into<String>) -> Advice {
    Advice {
        level,
        title: title.into(),
        detail: detail.into(),
    }
}

fn cat_monthly(o: &Overview, id: &str) -> i64 {
    o.categories
        .iter()
        .find(|c| c.category == id)
        .map(|c| c.monthly_average)
        .unwrap_or(0)
}

pub fn recommendations(o: &Overview, h: Option<&Household>) -> Vec<Advice> {
    let mut out = Vec::new();
    let income = h
        .and_then(|h| h.monthly_income)
        .map(|e| (e * 100.0) as i64)
        .filter(|v| *v > 0)
        .unwrap_or(o.avg_income);

    // Data quality first: everything else depends on it.
    if o.transactions > 0 {
        let share = o.unclassified as f64 * 100.0 / o.transactions as f64;
        if share > 10.0 {
            out.push(adv(
                Level::Warning,
                "Classement incomplet",
                format!("{:.0} % des opérations ne sont pas classées : classez-les (page « À classer » ou `budget assist`) pour fiabiliser l'analyse.", share),
            ));
        }
    }
    if o.months_count < 3 {
        out.push(adv(
            Level::Tip,
            "Historique court",
            "Importez au moins 3 mois (idéalement 12) pour lisser les dépenses annuelles.",
        ));
    }

    if income > 0 {
        let saved = income - o.avg_spending;
        let rate = saved as f64 * 100.0 / income as f64;
        let target = h.and_then(|h| h.savings_target_pct).unwrap_or(15.0);
        if rate < 0.0 {
            out.push(adv(
                Level::Alert,
                "Dépenses supérieures aux revenus",
                format!(
                    "Vous dépensez en moyenne {} de plus que vos revenus chaque mois.",
                    fmt_eur(-saved)
                ),
            ));
        } else if rate < target {
            out.push(adv(Level::Warning, "Taux d'épargne sous l'objectif",
                format!("Capacité d'épargne {:.0} % ({} / mois) pour un objectif de {:.0} %. Écart : {} / mois.",
                    rate, fmt_eur(saved), target, fmt_eur(income * target as i64 / 100 - saved))));
        } else {
            out.push(adv(Level::Good, "Bonne capacité d'épargne",
                format!("{:.0} % des revenus restent disponibles ({} / mois). Pensez à automatiser un virement d'épargne en début de mois.", rate, fmt_eur(saved))));
        }

        let needs = o.needs_pct;
        let wants = o.wants_pct;
        if needs > 55.0 {
            out.push(adv(Level::Warning, "Dépenses contraintes élevées",
                format!("Les dépenses essentielles pèsent {:.0} % des revenus (repère : 50 %). Logement, énergie, assurances et abonnements télécom sont les leviers à renégocier.", needs)));
        }
        if wants > 35.0 {
            out.push(adv(
                Level::Warning,
                "Dépenses de confort élevées",
                format!(
                    "Les dépenses de confort représentent {:.0} % des revenus (repère : 30 %).",
                    wants
                ),
            ));
        }

        let housing = h
            .and_then(|h| h.housing_cost)
            .map(|e| (e * 100.0) as i64)
            .unwrap_or_else(|| cat_monthly(o, "logement"));
        if housing > 0 {
            let effort = housing as f64 * 100.0 / income as f64;
            if effort > 35.0 {
                out.push(adv(
                    Level::Alert,
                    "Taux d'effort logement élevé",
                    format!(
                        "Le logement absorbe {:.0} % des revenus (repère bancaire : 35 %).",
                        effort
                    ),
                ));
            }
        }

        // Debt ratio: mortgage/rent is counted in "logement" only when the household
        // is repaying a mortgage; car and consumer loans always count.
        let loans = cat_monthly(o, "credit_auto") + cat_monthly(o, "credit_conso");
        if loans > 0 {
            let mortgage = if h.and_then(|h| h.housing.as_deref()) == Some("accedant") {
                housing
            } else {
                0
            };
            let ratio = (loans + mortgage) as f64 * 100.0 / income as f64;
            let level = if ratio > 35.0 {
                Level::Alert
            } else {
                Level::Tip
            };
            out.push(adv(
                level,
                "Taux d'endettement",
                format!(
                    "Crédits : {} / mois{}, soit {:.0} % des revenus (repère : 35 %).",
                    fmt_eur(loans + mortgage),
                    if mortgage > 0 {
                        format!(" dont {} de crédit immobilier", fmt_eur(mortgage))
                    } else {
                        String::new()
                    },
                    ratio
                ),
            ));
        }

        let resto = cat_monthly(o, "restaurants");
        if resto * 100 > income * 8 {
            out.push(adv(
                Level::Tip,
                "Restaurants et livraisons",
                format!(
                    "{} / mois ({:.0} % des revenus). Réduire d'un tiers libérerait {} / mois.",
                    fmt_eur(resto),
                    resto as f64 * 100.0 / income as f64,
                    fmt_eur(resto / 3)
                ),
            ));
        }
    }

    let subs: i64 = o
        .recurring
        .iter()
        .filter(|r| {
            matches!(
                r.category.as_deref(),
                Some("abonnements") | Some("telecom") | Some("loisirs")
            )
        })
        .map(|r| r.monthly_amount)
        .sum();
    let n_subs = o
        .recurring
        .iter()
        .filter(|r| {
            matches!(
                r.category.as_deref(),
                Some("abonnements") | Some("telecom") | Some("loisirs")
            )
        })
        .count();
    if subs > 5000 {
        out.push(adv(Level::Tip, "Abonnements à auditer",
            format!("{} abonnements récurrents pour {} / mois, soit {} / an. Vérifiez ceux que vous n'utilisez plus.",
                n_subs, fmt_eur(subs), fmt_eur(subs * 12))));
    }

    let home = cat_monthly(o, "emploi_domicile");
    if home > 0 {
        out.push(adv(Level::Tip, "Emploi à domicile : crédit d'impôt",
            format!("{} / mois ({} / an) pour l'emploi à domicile. Ces sommes ouvrent droit à un crédit d'impôt de 50 % dans la limite des plafonds : vérifiez qu'elles sont bien déclarées (montant déjà déduit des aides perçues).",
                fmt_eur(home), fmt_eur(home * 12))));
    }

    let fees = cat_monthly(o, "banque");
    if fees > 300 {
        out.push(adv(Level::Tip, "Frais bancaires",
            format!("{} / mois de frais bancaires ({} / an) : vérifiez les commissions d'intervention et l'offre de votre carte.", fmt_eur(fees), fmt_eur(fees * 12))));
    }

    let cash = cat_monthly(o, "retraits");
    if cash > 15000 {
        out.push(adv(
            Level::Tip,
            "Retraits d'espèces",
            format!(
                "{} / mois retirés en espèces : ces dépenses échappent à l'analyse.",
                fmt_eur(cash)
            ),
        ));
    }

    if let Some(h) = h {
        if let (Some(declared), true) = (h.monthly_income, o.avg_income > 0) {
            let observed = o.avg_income as f64 / 100.0;
            if (observed - declared).abs() / declared > 0.2 {
                out.push(adv(Level::Tip, "Revenus déclarés ≠ revenus observés",
                    format!("Déclarés : {:.0} €/mois, observés sur le compte : {:.0} €/mois. D'autres comptes sont-ils à importer ?", declared, observed)));
            }
        }
        let uc = h.consumption_units();
        if uc > 0.0 && o.avg_spending > 0 {
            out.push(adv(Level::Tip, "Train de vie par unité de consommation",
                format!("{} / mois par unité de consommation ({:.1} UC, échelle OCDE/INSEE) : utile pour comparer des foyers de tailles différentes.",
                    fmt_eur((o.avg_spending as f64 / uc) as i64), uc)));
        }
    } else {
        out.push(adv(Level::Tip, "Profil du foyer manquant",
            "Renseignez le foyer (`budget household set`) pour une analyse personnalisée : revenus, enfants, logement, objectifs."));
    }

    out.sort_by_key(|a| a.level);
    out
}
