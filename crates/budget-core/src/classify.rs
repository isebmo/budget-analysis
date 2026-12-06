//! Categorisation: user rules > built-in keywords > bank category, then
//! grouping of what is left by merchant so the user (or an AI) can decide once
//! per merchant instead of once per transaction.

use crate::book::Book;
use crate::model::{Money, Source, Transaction};
use crate::normalize::fold;
use crate::store::Rule;
use anyhow::Result;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// (pattern found in merchant or label, category, sign: -1 expense / 1 income / 0 both)
pub const BUILTIN_RULES: &[(&str, &str, i8)] = &[
    // Courses
    ("CARREFOUR", "courses", -1),
    ("LECLERC", "courses", -1),
    ("AUCHAN", "courses", -1),
    ("INTERMARCHE", "courses", -1),
    ("SUPER U", "courses", -1),
    ("HYPER U", "courses", -1),
    ("MONOPRIX", "courses", -1),
    ("FRANPRIX", "courses", -1),
    ("LIDL", "courses", -1),
    ("ALDI", "courses", -1),
    ("CASINO", "courses", -1),
    ("PICARD", "courses", -1),
    ("NATURALIA", "courses", -1),
    ("BIOCOOP", "courses", -1),
    ("GRAND FRAIS", "courses", -1),
    ("NETTO", "courses", -1),
    ("COLRUYT", "courses", -1),
    ("MAXI BAZAR", "shopping", -1),
    ("BOULANGERIE", "courses", -1),
    ("PRIMEUR", "courses", -1),
    // Restaurants
    ("UBER EATS", "restaurants", -1),
    ("DELIVEROO", "restaurants", -1),
    ("JUST EAT", "restaurants", -1),
    ("MCDONALD", "restaurants", -1),
    ("BURGER KING", "restaurants", -1),
    ("KFC ", "restaurants", -1),
    ("STARBUCKS", "restaurants", -1),
    ("RESTAURANT", "restaurants", -1),
    ("BRASSERIE", "restaurants", -1),
    ("PIZZ", "restaurants", -1),
    ("SUSHI", "restaurants", -1),
    ("CAFE ", "restaurants", -1),
    ("PAUL ", "restaurants", -1),
    ("BAR ", "restaurants", -1),
    // Transport
    ("SNCF", "transport", -1),
    ("OUIGO", "transport", -1),
    ("RATP", "transport", -1),
    ("NAVIGO", "transport", -1),
    ("UBER", "transport", -1),
    ("BOLT ", "transport", -1),
    ("BLABLACAR", "transport", -1),
    ("TOTAL ", "transport", -1),
    ("ESSO ", "transport", -1),
    ("SHELL", "transport", -1),
    ("BP ", "transport", -1),
    ("AVIA ", "transport", -1),
    ("VINCI AUTOROUTE", "transport", -1),
    ("SANEF", "transport", -1),
    ("APRR", "transport", -1),
    ("AUTOROUTE", "transport", -1),
    ("PARKING", "transport", -1),
    ("INDIGO", "transport", -1),
    ("TESLA", "transport", -1),
    ("IONITY", "transport", -1),
    ("LIME ", "transport", -1),
    // Énergie / télécom
    ("EDF ", "energie", -1),
    ("ENGIE", "energie", -1),
    ("TOTALENERGIES", "energie", -1),
    ("VEOLIA", "energie", -1),
    ("SUEZ", "energie", -1),
    ("EKWATEUR", "energie", -1),
    ("FREE MOBILE", "telecom", -1),
    ("FREE TELECOM", "telecom", -1),
    ("ORANGE", "telecom", -1),
    ("SFR ", "telecom", -1),
    ("BOUYGUES TELECOM", "telecom", -1),
    ("SOSH", "telecom", -1),
    ("RED BY SFR", "telecom", -1),
    // Abonnements
    ("NETFLIX", "abonnements", -1),
    ("SPOTIFY", "abonnements", -1),
    ("DEEZER", "abonnements", -1),
    ("DISNEY", "abonnements", -1),
    ("CANAL ", "abonnements", -1),
    ("AMAZON PRIME", "abonnements", -1),
    ("APPLE.COM/BILL", "abonnements", -1),
    ("APPLE COM BILL", "abonnements", -1),
    ("GOOGLE PLAY", "abonnements", -1),
    ("GOOGLE ONE", "abonnements", -1),
    ("YOUTUBE", "abonnements", -1),
    ("OPENAI", "abonnements", -1),
    ("CHATGPT", "abonnements", -1),
    ("ANTHROPIC", "abonnements", -1),
    ("CLAUDE.AI", "abonnements", -1),
    ("MICROSOFT", "abonnements", -1),
    ("ADOBE", "abonnements", -1),
    ("DROPBOX", "abonnements", -1),
    ("ICLOUD", "abonnements", -1),
    ("PLAYSTATION", "loisirs", -1),
    ("BASIC FIT", "loisirs", -1),
    ("FITNESS PARK", "loisirs", -1),
    ("ON AIR", "loisirs", -1),
    // Shopping
    ("AMAZON", "shopping", -1),
    ("AMZN", "shopping", -1),
    ("FNAC", "shopping", -1),
    ("DARTY", "shopping", -1),
    ("BOULANGER", "shopping", -1),
    ("IKEA", "shopping", -1),
    ("LEROY MERLIN", "shopping", -1),
    ("CASTORAMA", "shopping", -1),
    ("DECATHLON", "shopping", -1),
    ("ZARA", "shopping", -1),
    ("H&M", "shopping", -1),
    ("H M ", "shopping", -1),
    ("UNIQLO", "shopping", -1),
    ("ACTION ", "shopping", -1),
    ("CDISCOUNT", "shopping", -1),
    ("VINTED", "shopping", -1),
    ("APPLE STORE", "shopping", -1),
    ("ALIEXPRESS", "shopping", -1),
    ("TEMU", "shopping", -1),
    ("SHEIN", "shopping", -1),
    ("LEBONCOIN", "shopping", -1),
    // Santé / beauté
    ("PHARMACIE", "sante", -1),
    ("PHIE ", "sante", -1),
    ("DOCTOLIB", "sante", -1),
    ("DOCTEUR", "sante", -1),
    ("DR ", "sante", -1),
    ("LABORATOIRE", "sante", -1),
    ("OPTIC", "sante", -1),
    ("DENTAIRE", "sante", -1),
    ("MUTUELLE", "assurances", -1),
    ("SEPHORA", "beaute", -1),
    ("NOCIBE", "beaute", -1),
    ("COIFF", "beaute", -1),
    // Loisirs / voyages
    ("CINEMA", "loisirs", -1),
    ("UGC ", "loisirs", -1),
    ("PATHE ", "loisirs", -1),
    ("FNAC SPECTACLES", "loisirs", -1),
    ("STEAM", "loisirs", -1),
    ("NINTENDO", "loisirs", -1),
    ("CULTURA", "loisirs", -1),
    ("AIRBNB", "voyages", -1),
    ("BOOKING", "voyages", -1),
    ("AIR FRANCE", "voyages", -1),
    ("EASYJET", "voyages", -1),
    ("RYANAIR", "voyages", -1),
    ("TRANSAVIA", "voyages", -1),
    ("HOTEL", "voyages", -1),
    ("CLUB MED", "voyages", -1),
    // Assurances / impôts / banque
    ("ASSURANCE", "assurances", -1),
    ("MAIF", "assurances", -1),
    ("MACIF", "assurances", -1),
    ("MAAF", "assurances", -1),
    ("MATMUT", "assurances", -1),
    ("AXA ", "assurances", -1),
    ("ALLIANZ", "assurances", -1),
    ("GMF ", "assurances", -1),
    ("GROUPAMA", "assurances", -1),
    ("ALAN ", "assurances", -1),
    ("DGFIP", "impots", -1),
    ("IMPOT", "impots", 0),
    ("TRESOR PUBLIC", "impots", -1),
    ("URSSAF", "impots", -1),
    ("AMENDE", "impots", -1),
    ("ANTAI", "impots", -1),
    ("COTISATION", "banque", -1),
    ("FRAIS", "banque", -1),
    ("COMMISSION", "banque", -1),
    ("AGIOS", "banque", -1),
    // Logement
    ("LOYER", "logement", -1),
    ("FONCIA", "logement", -1),
    ("NEXITY", "logement", -1),
    ("ECHEANCE PRET", "logement", -1),
    ("SYNDIC", "logement", -1),
    ("CREDIT IMMO", "logement", -1),
    // Enfants
    ("CRECHE", "enfants", -1),
    ("CANTINE", "enfants", -1),
    ("PAJEMPLOI", "enfants", -1),
    ("ECOLE", "enfants", -1),
    // Épargne
    ("LIVRET", "epargne", 0),
    ("PEA ", "epargne", 0),
    ("ASSURANCE VIE", "epargne", -1),
    ("TRADE REPUBLIC", "epargne", 0),
    ("BOURSE DIRECT", "epargne", 0),
    ("YOMONI", "epargne", 0),
    ("NALO", "epargne", 0),
    ("LINXEA", "epargne", 0),
    // Retraits
    ("RETRAIT", "retraits", -1),
    ("DAB ", "retraits", -1),
    // Revenus
    ("SALAIRE", "salaire", 1),
    ("PAIE ", "salaire", 1),
    ("CAF ", "revenus_autres", 1),
    ("CPAM", "revenus_autres", 1),
    ("AMELI", "revenus_autres", 1),
    ("POLE EMPLOI", "revenus_autres", 1),
    ("FRANCE TRAVAIL", "revenus_autres", 1),
    ("REMBOURSEMENT", "revenus_autres", 1),
    ("VIREMENT INTERNE", "virements_internes", 0),
    ("VIR INTERNE", "virements_internes", 0),
];

/// Map a Boursorama category (and its parent) to ours. Used only as a fallback.
pub fn map_bank_category(
    cat: Option<&str>,
    parent: Option<&str>,
    amount: Money,
) -> Option<&'static str> {
    let c = fold(cat.unwrap_or(""));
    let p = fold(parent.unwrap_or(""));
    let has = |s: &str, k: &str| s.contains(k);
    let any = |k: &str| has(&c, k) || has(&p, k);
    if c.is_empty() && p.is_empty() {
        return None;
    }
    if c.contains("NON CATEGORISE") || c.contains("A CATEGORISER") {
        return None;
    }
    Some(if any("VIREMENT INTERNE") || any("MOUVEMENTS INTERNES") {
        "virements_internes"
    } else if amount > 0 && (any("SALAIRE") || any("REVENUS D'ACTIVITE")) {
        "salaire"
    } else if amount > 0 {
        "revenus_autres"
    } else if any("EPARGNE") || any("PLACEMENT") {
        "epargne"
    } else if any("LOYER") || any("CREDIT IMMO") || any("LOGEMENT") || any("CHARGES") {
        "logement"
    } else if any("ELECTRICITE") || any("GAZ") || any("EAU") {
        "energie"
    } else if any("ALIMENTATION") || any("SUPERMARCHE") {
        "courses"
    } else if any("RESTAURANT") || any("BAR") || any("FAST FOOD") {
        "restaurants"
    } else if any("TELEPHON") || any("INTERNET") || any("TELECOM") {
        "telecom"
    } else if any("CARBURANT") || any("TRANSPORT") || any("PEAGE") || any("AUTO") || any("VEHICULE")
    {
        "transport"
    } else if any("SANTE") || any("MEDECIN") || any("PHARMACIE") {
        "sante"
    } else if any("ASSURANCE") || any("MUTUELLE") {
        "assurances"
    } else if any("IMPOT") || any("TAXE") {
        "impots"
    } else if any("FRAIS BANCAIRES") || any("BANQUE") {
        "banque"
    } else if any("ENFANT") || any("SCOLARITE") || any("GARDE") {
        "enfants"
    } else if any("VOYAGE") || any("VACANCES") || any("HOTEL") {
        "voyages"
    } else if any("ABONNEMENT") || any("MULTIMEDIA") {
        "abonnements"
    } else if any("LOISIR") || any("SORTIE") || any("SPORT") || any("CULTURE") {
        "loisirs"
    } else if any("RETRAIT") || any("ESPECES") {
        "retraits"
    } else if any("CADEAU") || any("DON") {
        "cadeaux"
    } else if any("SHOPPING")
        || any("HABILLEMENT")
        || any("ACHAT")
        || any("HIGH TECH")
        || any("MAISON")
    {
        "shopping"
    } else if any("BEAUTE") || any("COIFFEUR") || any("SOIN") {
        "beaute"
    } else {
        return None;
    })
}

fn sign_ok(sign: i8, amount: Money) -> bool {
    match sign {
        s if s < 0 => amount < 0,
        s if s > 0 => amount > 0,
        _ => true,
    }
}

fn haystack(t: &Transaction) -> String {
    format!(" {} | {} ", t.merchant, fold(&t.label))
}

pub fn match_user_rule<'a>(rules: &'a [Rule], t: &Transaction) -> Option<&'a Rule> {
    let h = haystack(t);
    // Rules are sorted longest pattern first: the most specific wins.
    rules
        .iter()
        .find(|r| sign_ok(r.sign, t.amount) && h.contains(&r.pattern))
}

/// `pattern` occurs in `h` at the start of a word.
fn has_word_prefix(h: &str, pattern: &str) -> bool {
    h.match_indices(pattern).any(|(i, _)| {
        i == 0
            || !h[..i]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric())
    })
}

pub fn match_builtin(t: &Transaction) -> Option<&'static str> {
    let h = haystack(t);
    // Longest matching pattern wins (UBER EATS over UBER, TOTALENERGIES over TOTAL).
    BUILTIN_RULES
        .iter()
        .filter(|(p, _, s)| sign_ok(*s, t.amount) && has_word_prefix(&h, p))
        .max_by_key(|(p, _, _)| p.len())
        .map(|(_, c, _)| *c)
}

/// Category the automatic pipeline proposes, with its source.
pub fn propose(rules: &[Rule], t: &Transaction) -> Option<(String, Source)> {
    if let Some(r) = match_user_rule(rules, t) {
        return Some((r.category.clone(), Source::User));
    }
    if let Some(c) = match_builtin(t) {
        return Some((c.to_string(), Source::Rule));
    }
    map_bank_category(
        t.bank_category.as_deref(),
        t.bank_category_parent.as_deref(),
        t.amount,
    )
    .map(|c| (c.to_string(), Source::Bank))
}

#[derive(Debug, Default, Serialize)]
pub struct AutoReport {
    pub by_user_rule: usize,
    pub by_builtin: usize,
    pub by_bank: usize,
    pub remaining: usize,
}

/// Run the automatic pipeline. User rules override anything that is not a manual
/// choice; other sources only fill transactions that have no category yet.
pub fn auto_classify(book: &mut Book) -> Result<AutoReport> {
    let rules = book.store().rules()?;
    let txs = book.store().all()?;
    let mut batches: BTreeMap<(String, &'static str), Vec<String>> = BTreeMap::new();
    let mut report = AutoReport::default();
    for t in &txs {
        let manual = t.source == Some(Source::User);
        let Some((cat, src)) = propose(&rules, t) else {
            if t.category.is_none() {
                report.remaining += 1;
            }
            continue;
        };
        let apply = match src {
            // A rule never overrides a transaction that was categorised by hand.
            Source::User => !manual && t.category.as_deref() != Some(cat.as_str()),
            _ => t.category.is_none(),
        };
        if !apply {
            continue;
        }
        match src {
            Source::User => report.by_user_rule += 1,
            Source::Rule => report.by_builtin += 1,
            _ => report.by_bank += 1,
        }
        batches
            .entry((cat, src.as_str()))
            .or_default()
            .push(t.id.clone());
    }
    for ((cat, src), ids) in batches {
        book.categorize(ids, Some(cat), Source::parse(src))?;
    }
    Ok(report)
}

/// Add a user rule and apply it to every matching transaction, including ones
/// categorised by hand before (adding a rule is an explicit decision).
pub fn add_rule_and_apply(
    book: &mut Book,
    pattern: &str,
    category: &str,
    sign: i8,
) -> Result<usize> {
    book.add_rule(pattern, category, sign)?;
    let pat = fold(pattern);
    let rule = Rule {
        id: 0,
        pattern: pat,
        category: category.to_string(),
        sign,
    };
    let ids: Vec<String> = book
        .store()
        .all()?
        .into_iter()
        .filter(|t| {
            t.category.as_deref() != Some(category)
                && match_user_rule(std::slice::from_ref(&rule), t).is_some()
        })
        .map(|t| t.id)
        .collect();
    book.categorize(ids, Some(category.to_string()), Some(Source::User))
}

/// Transactions sharing a merchant key.
#[derive(Debug, Clone, Serialize)]
pub struct MerchantGroup {
    pub merchant: String,
    pub sign: i8,
    pub count: usize,
    pub total: Money,
    pub average: Money,
    pub months: usize,
    pub recurring: bool,
    pub bank_category: Option<String>,
    pub examples: Vec<String>,
    #[serde(skip)]
    pub ids: Vec<String>,
}

pub fn group_by_merchant(txs: &[Transaction]) -> Vec<MerchantGroup> {
    let mut map: HashMap<(String, i8), Vec<&Transaction>> = HashMap::new();
    for t in txs {
        let sign = if t.amount < 0 { -1 } else { 1 };
        map.entry((t.merchant.clone(), sign)).or_default().push(t);
    }
    let mut groups: Vec<MerchantGroup> = map
        .into_iter()
        .map(|((merchant, sign), ts)| {
            let total: Money = ts.iter().map(|t| t.amount).sum();
            let months: BTreeSet<String> = ts
                .iter()
                .map(|t| t.date.format("%Y-%m").to_string())
                .collect();
            let mut examples: Vec<String> = ts.iter().map(|t| t.label.clone()).collect();
            examples.dedup();
            examples.truncate(3);
            MerchantGroup {
                merchant,
                sign,
                count: ts.len(),
                total,
                average: total / ts.len() as i64,
                months: months.len(),
                recurring: months.len() >= 2 && ts.len() >= 2,
                bank_category: ts.iter().find_map(|t| t.bank_category.clone()),
                examples,
                ids: ts.iter().map(|t| t.id.clone()).collect(),
            }
        })
        .collect();
    groups.sort_by(|a, b| {
        b.recurring
            .cmp(&a.recurring)
            .then(b.total.abs().cmp(&a.total.abs()))
    });
    groups
}

/// Classify a whole merchant group and remember the choice as a rule.
pub fn classify_group(
    book: &mut Book,
    group: &MerchantGroup,
    category: &str,
    remember: bool,
) -> Result<usize> {
    if remember && !group.merchant.is_empty() {
        book.add_rule(&group.merchant, category, group.sign)?;
    }
    book.categorize(
        group.ids.clone(),
        Some(category.to_string()),
        Some(Source::User),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn tx(label: &str, amount: Money) -> Transaction {
        Transaction {
            id: label.into(),
            date: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            value_date: None,
            label: label.into(),
            merchant: crate::normalize::merchant_key(label),
            amount,
            bank_category: None,
            bank_category_parent: None,
            account: None,
            category: None,
            source: None,
            note: None,
        }
    }

    #[test]
    fn builtin() {
        assert_eq!(
            match_builtin(&tx("CARTE 01/01/24 CARREFOUR MARKET CB*1234", -1000)),
            Some("courses")
        );
        assert_eq!(
            match_builtin(&tx("PRLV SEPA NETFLIX.COM", -1399)),
            Some("abonnements")
        );
        assert_eq!(
            match_builtin(&tx("VIR SEPA ACME SALAIRE JANVIER", 250000)),
            Some("salaire")
        );
        // TOTALENERGIES (energy contract) must not be read as fuel
        assert_eq!(
            match_builtin(&tx("PRLV SEPA TOTALENERGIES ELEC", -8000)),
            Some("energie")
        );
        assert_eq!(
            match_builtin(&tx("CARTE 01/01/24 UBER EATS", -2500)),
            Some("restaurants")
        );
        assert_eq!(
            match_builtin(&tx("CARTE 01/01/24 PEAGE APRR", -900)),
            Some("transport")
        );
    }

    #[test]
    fn bank_mapping() {
        assert_eq!(
            map_bank_category(Some("Alimentation"), Some("Vie quotidienne"), -100),
            Some("courses")
        );
        assert_eq!(map_bank_category(Some("Non catégorisé"), None, -100), None);
    }
}
