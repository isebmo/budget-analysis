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
    ("URSSAF", "emploi_domicile", -1),
    ("CESU", "emploi_domicile", -1),
    ("AXEO", "emploi_domicile", -1),
    ("O2 CARE", "emploi_domicile", -1),
    ("SHIVA", "emploi_domicile", -1),
    ("ADHAP", "emploi_domicile", -1),
    ("FAMILY SPHERE", "emploi_domicile", -1),
    ("YOOPIES", "emploi_domicile", -1),
    ("AMENDE", "impots", -1),
    ("ANTAI", "impots", -1),
    ("COTISATION", "banque", -1),
    ("FRAIS", "banque", -1),
    ("COMMISSION", "banque", -1),
    ("AGIOS", "banque", -1),
    // Crédits
    ("DIAC", "credit_auto", -1),
    ("RCI BANK", "credit_auto", -1),
    ("MOBILIZE FINANCIAL", "credit_auto", -1),
    ("CREDIPAR", "credit_auto", -1),
    ("PSA BANQUE", "credit_auto", -1),
    ("STELLANTIS FINANCE", "credit_auto", -1),
    ("VOLKSWAGEN BANK", "credit_auto", -1),
    ("VOLKSWAGEN FINANCIAL", "credit_auto", -1),
    ("TOYOTA FINANCIAL", "credit_auto", -1),
    ("BMW FINANCE", "credit_auto", -1),
    ("MERCEDES BENZ FINANCIAL", "credit_auto", -1),
    ("TESLA FINANCIAL", "credit_auto", -1),
    ("CREDIT AUTO", "credit_auto", -1),
    ("PRET AUTO", "credit_auto", -1),
    ("COFIDIS", "credit_conso", -1),
    ("CETELEM", "credit_conso", -1),
    ("SOFINCO", "credit_conso", -1),
    ("FRANFINANCE", "credit_conso", -1),
    ("YOUNITED", "credit_conso", -1),
    ("CA CONSUMER", "credit_conso", -1),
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
    ("PAJEMPLOI", "emploi_domicile", -1),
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

/// Boursorama category keywords → our category. Matched on the category first,
/// then on its parent. `None` = too generic, ask the user.
const BANK_MAP: &[(&str, Option<&str>)] = &[
    ("MOUVEMENTS INTERNES", Some("virements_internes")),
    ("COMPTES A COMPTES", Some("virements_internes")),
    ("DEBIT DIFFERE", Some("virements_internes")),
    ("CREDIT CARTE", Some("virements_internes")),
    ("CREDIT AUTO", Some("credit_auto")),
    ("PRET AUTO", Some("credit_auto")),
    ("LOCATION LONGUE DUREE", Some("credit_auto")),
    ("CREDIT CONSO", Some("credit_conso")),
    ("PRET PERSONNEL", Some("credit_conso")),
    ("CREDIT RENOUVELABLE", Some("credit_conso")),
    ("NON CATEGORISE", None),
    ("A CATEGORISER", None),
    ("VIREMENTS EMIS", None),
    ("CHEQUES", None),
    ("AUTRES DEPENSES", None),
    ("VIE QUOTIDIENNE - AUTRES", None),
    ("SALAIRE", Some("salaire")),
    ("REVENUS D'ACTIVITE", Some("salaire")),
    ("ALLOCATION", Some("revenus_autres")),
    ("VIREMENTS RECUS", Some("revenus_autres")),
    ("OFFRES BOURSOBANK", Some("revenus_autres")),
    ("EPARGNE", Some("epargne")),
    ("PLACEMENT", Some("epargne")),
    ("EMPRUNT IMMOBILIER", Some("logement")),
    ("LOYER", Some("logement")),
    ("ASSURANCE", Some("assurances")),
    ("MUTUELLE", Some("assurances")),
    ("ENERGIE", Some("energie")),
    ("ELECTRICITE", Some("energie")),
    ("EAU", Some("energie")),
    ("ALIMENTATION", Some("courses")),
    ("SUPERMARCHE", Some("courses")),
    ("RESTAURANT", Some("restaurants")),
    ("TELEPHON", Some("telecom")),
    ("MULTIMEDIA", Some("telecom")),
    ("INTERNET", Some("telecom")),
    ("JOURNAUX", Some("abonnements")),
    ("ABONNEMENT", Some("abonnements")),
    ("CARBURANT", Some("transport")),
    ("PEAGE", Some("transport")),
    ("PARKING", Some("transport")),
    ("ENTRETIEN - REPARATION", Some("transport")),
    ("TAXI", Some("transport")),
    ("TRANSPORTS QUOTIDIENS", Some("transport")),
    ("AUTO & MOTO", Some("transport")),
    ("HEBERGEMENT", Some("voyages")),
    ("AGENCES DE VOYAGES", Some("voyages")),
    ("SANTE", Some("sante")),
    ("MEDECIN", Some("sante")),
    ("PHARMACIE", Some("sante")),
    ("IMPOT", Some("impots")),
    ("TAXE", Some("impots")),
    // For a household, Urssaf debits are the employer contributions of CESU /
    // Pajemploi: home employment, not taxes.
    ("URSSAF", Some("emploi_domicile")),
    ("CHARGES PATRONALES", Some("emploi_domicile")),
    ("EMPLOI A DOMICILE", Some("emploi_domicile")),
    ("SERVICES A LA PERSONNE", Some("emploi_domicile")),
    ("FRAIS BANCAIRES", Some("banque")),
    ("RETRAIT", Some("retraits")),
    ("DONS", Some("cadeaux")),
    ("CADEAU", Some("cadeaux")),
    ("SOLIDARITE", Some("cadeaux")),
    ("BIEN-ETRE", Some("beaute")),
    ("COIFFEUR", Some("beaute")),
    ("CLUB", Some("loisirs")),
    ("DIVERTISSEMENT", Some("loisirs")),
    ("LOISIRS", Some("loisirs")),
    ("ELECTRONIQUE", Some("shopping")),
    ("MOBILIER", Some("shopping")),
    ("VETEMENTS", Some("shopping")),
    ("BRICOLAGE", Some("shopping")),
    ("LIVRES", Some("shopping")),
    ("EQUIPEMENTS SPORTIFS", Some("shopping")),
    ("ENFANT", Some("enfants")),
    ("SCOLARITE", Some("enfants")),
    ("GARDE", Some("enfants")),
    ("VOYAGE", Some("voyages")),
    ("LOGEMENT", Some("logement")),
];

/// Map a Boursorama category (and its parent) to ours.
pub fn map_bank_category(
    cat: Option<&str>,
    parent: Option<&str>,
    amount: Money,
) -> Option<&'static str> {
    let lookup = |s: &str| -> Option<Option<&'static str>> {
        if s.is_empty() {
            return None;
        }
        BANK_MAP
            .iter()
            .find(|(k, _)| s.contains(k))
            .map(|(_, v)| *v)
    };
    let c = fold(cat.unwrap_or(""));
    let p = fold(parent.unwrap_or(""));
    let found = match lookup(&c) {
        Some(v) => v,
        None => lookup(&p).flatten(),
    };
    match found {
        // A positive amount in a spending category is a refund: it stays in that
        // category and reduces its total.
        Some(c) => Some(c),
        None if amount > 0
            && !c.is_empty()
            && !c.contains("NON CATEGORISE")
            && !c.contains("VIREMENTS") =>
        {
            Some("revenus_autres")
        }
        None => None,
    }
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
    rules.iter().find(|r| {
        sign_ok(r.sign, t.amount)
            && (r.amount == 0 || r.amount == t.amount)
            && h.contains(&r.pattern)
    })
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
    // The bank's category comes from the card network's merchant code: more
    // reliable than our keywords when present (e.g. fuel bought at a supermarket).
    if let Some(c) = map_bank_category(
        t.bank_category.as_deref(),
        t.bank_category_parent.as_deref(),
        t.amount,
    ) {
        return Some((c.to_string(), Source::Bank));
    }
    match_builtin(t).map(|c| (c.to_string(), Source::Rule))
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
            // Automatic choices follow the current mappings; manual and AI
            // choices are left alone.
            _ => match t.source {
                None => t.category.is_none(),
                Some(Source::Bank) | Some(Source::Rule) => {
                    t.category.as_deref() != Some(cat.as_str())
                }
                _ => false,
            },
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
/// `amount`: exact amount in cents (0 = any amount).
pub fn add_rule_and_apply(
    book: &mut Book,
    pattern: &str,
    category: &str,
    sign: i8,
    amount: Money,
) -> Result<usize> {
    let sign = if amount != 0 {
        amount.signum() as i8
    } else {
        sign
    };
    book.add_rule(pattern, category, sign, amount)?;
    let rule = Rule {
        id: 0,
        pattern: fold(pattern),
        category: category.to_string(),
        sign,
        amount,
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

/// Delete a rule. With `revert`, the transactions it put in its category are
/// unclassified, then the automatic pipeline (bank category, keywords, other
/// rules) runs again on them. Returns how many were unclassified.
pub fn delete_rule(
    book: &mut Book,
    pattern: &str,
    sign: i8,
    amount: Money,
    revert: bool,
) -> Result<usize> {
    let pat = fold(pattern);
    let rule = book
        .store()
        .rules()?
        .into_iter()
        .find(|r| r.pattern == pat && r.sign == sign && r.amount == amount);
    book.delete_rule(&pat, sign, amount)?;
    let Some(rule) = rule.filter(|_| revert) else {
        return Ok(0);
    };
    let ids: Vec<String> = book
        .store()
        .all()?
        .into_iter()
        .filter(|t| {
            t.source == Some(Source::User)
                && t.category.as_deref() == Some(rule.category.as_str())
                && match_user_rule(std::slice::from_ref(&rule), t).is_some()
        })
        .map(|t| t.id)
        .collect();
    let n = book.categorize(ids, None, None)?;
    auto_classify(book)?;
    Ok(n)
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
        book.add_rule(&group.merchant, category, group.sign, 0)?;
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
    fn bank_category_wins_over_keywords() {
        let mut t = tx("CARTE 28/11/26 INTERMARCHE AGENT", -4084);
        t.bank_category = Some("Carburant".into());
        t.bank_category_parent = Some("Auto & Moto".into());
        assert_eq!(
            propose(&[], &t),
            Some(("transport".to_string(), Source::Bank))
        );
        t.bank_category = None;
        t.bank_category_parent = None;
        assert_eq!(
            propose(&[], &t),
            Some(("courses".to_string(), Source::Rule))
        );
    }

    #[test]
    fn rule_with_amount() {
        let rules = vec![
            Rule {
                id: 1,
                pattern: "DUPONT JEAN".into(),
                category: "logement".into(),
                sign: -1,
                amount: -147906,
            },
            Rule {
                id: 2,
                pattern: "DUPONT JEAN".into(),
                category: "virements_internes".into(),
                sign: -1,
                amount: 0,
            },
        ];
        let t = tx("VIR SEPA DUPONT JEAN", -147906);
        assert_eq!(match_user_rule(&rules, &t).unwrap().category, "logement");
        let t = tx("VIR SEPA DUPONT JEAN", -98900);
        assert_eq!(
            match_user_rule(&rules, &t).unwrap().category,
            "virements_internes"
        );
        assert!(match_user_rule(&rules[..1], &t).is_none());
    }

    #[test]
    fn bank_mapping() {
        assert_eq!(
            map_bank_category(Some("Alimentation"), Some("Vie quotidienne"), -100),
            Some("courses")
        );
        assert_eq!(
            map_bank_category(Some("Non catégorisé"), Some("Non catégorisé"), -100),
            None
        );
        assert_eq!(
            map_bank_category(
                Some("Prélèvements cartes débit différé et cartes crédit conso"),
                Some("Mouvements internes débiteurs"),
                -48646
            ),
            Some("virements_internes")
        );
        assert_eq!(
            map_bank_category(Some("Carburant"), Some("Auto & Moto"), -4084),
            Some("transport")
        );
        assert_eq!(
            map_bank_category(Some("Remboursements frais de santé"), Some("Santé"), 2300),
            Some("sante")
        );
        assert_eq!(
            map_bank_category(Some("Virements émis"), Some("Virements émis"), -100),
            None
        );
    }
}
