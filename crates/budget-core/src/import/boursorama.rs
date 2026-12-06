//! Boursorama "export des opérations" CSV.
//!
//! Semicolon-separated, header such as:
//! `dateOp;dateVal;label;category;categoryParent;supplierFound;amount;comment;accountNum;accountLabel;accountbalance`
//! Columns are matched by name, so older/newer variants with fewer columns work too.

use super::{decode, parse_amount, parse_date, stable_hash};
use crate::model::Transaction;
use crate::normalize::merchant_key;
use anyhow::{bail, Context, Result};
use std::collections::HashMap;

pub struct ImportReport {
    pub transactions: Vec<Transaction>,
    pub skipped: Vec<(usize, String)>,
}

pub fn parse_file(path: &std::path::Path) -> Result<ImportReport> {
    let bytes = std::fs::read(path).with_context(|| format!("lecture de {}", path.display()))?;
    parse(&decode(&bytes))
}

pub fn parse(text: &str) -> Result<ImportReport> {
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(b';')
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());

    let headers: Vec<String> = rdr
        .headers()?
        .iter()
        .map(|h| h.trim().to_lowercase())
        .collect();
    let col = |names: &[&str]| {
        names
            .iter()
            .find_map(|n| headers.iter().position(|h| h == n))
    };

    let (Some(c_date), Some(c_label), Some(c_amount)) = (
        col(&["dateop", "date operation", "date"]),
        col(&["label", "libelle"]),
        col(&["amount", "montant"]),
    ) else {
        bail!(
            "en-tête Boursorama non reconnu (attendu dateOp;…;label;…;amount). Trouvé : {}",
            headers.join(";")
        );
    };
    let c_val = col(&["dateval", "date valeur"]);
    let c_cat = col(&["category", "categorie"]);
    let c_parent = col(&["categoryparent", "categorie parent"]);
    let c_supplier = col(&["supplierfound"]);
    let c_comment = col(&["comment", "commentaire"]);
    let c_account = col(&["accountnum", "accountlabel"]);

    let mut seen: HashMap<String, u32> = HashMap::new();
    let mut transactions = Vec::new();
    let mut skipped = Vec::new();

    for (i, rec) in rdr.records().enumerate() {
        let line = i + 2;
        let rec = match rec {
            Ok(r) => r,
            Err(e) => {
                skipped.push((line, e.to_string()));
                continue;
            }
        };
        let get = |c: Option<usize>| {
            c.and_then(|c| rec.get(c))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let Some(date) = get(Some(c_date)).as_deref().and_then(parse_date) else {
            skipped.push((line, "date illisible".into()));
            continue;
        };
        let Some(amount) = get(Some(c_amount)).as_deref().and_then(parse_amount) else {
            skipped.push((line, "montant illisible".into()));
            continue;
        };
        let label = get(Some(c_label)).unwrap_or_default();
        let account = get(c_account);
        let supplier = get(c_supplier);
        let merchant = supplier
            .as_deref()
            .map(crate::normalize::fold)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| merchant_key(&label));

        let base = format!(
            "{date}|{amount}|{label}|{}",
            account.as_deref().unwrap_or("")
        );
        let n = seen.entry(base.clone()).or_insert(0);
        let id = stable_hash(&format!("{base}|{n}"));
        *n += 1;

        transactions.push(Transaction {
            id,
            date,
            value_date: get(c_val).as_deref().and_then(parse_date),
            label,
            merchant,
            amount,
            bank_category: get(c_cat),
            bank_category_parent: get(c_parent),
            account,
            category: None,
            source: None,
            note: get(c_comment),
        });
    }
    Ok(ImportReport {
        transactions,
        skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "dateOp;dateVal;label;category;categoryParent;supplierFound;amount;comment;accountNum;accountLabel;accountbalance
2024-03-12;2024-03-12;\"CARTE 10/03/24 CARREFOUR CITY CB*1234\";\"Alimentation\";\"Vie quotidienne\";\"carrefour city\";\"-23,45\";;00012345678;BoursoBank;1200,00
2024-03-12;2024-03-12;\"CARTE 10/03/24 CARREFOUR CITY CB*1234\";\"Alimentation\";\"Vie quotidienne\";\"carrefour city\";\"-23,45\";;00012345678;BoursoBank;1200,00
2024-03-01;2024-03-01;\"VIR SEPA ACME SAS\";\"Salaires et revenus d'activité\";\"Revenus\";;\"2 850,00\";;00012345678;BoursoBank;1223,45
";

    #[test]
    fn parses_sample() {
        let r = parse(SAMPLE).unwrap();
        assert_eq!(r.transactions.len(), 3);
        assert!(r.skipped.is_empty());
        let t = &r.transactions[0];
        assert_eq!(t.amount, -2345);
        assert_eq!(t.merchant, "CARREFOUR CITY");
        assert_eq!(t.bank_category.as_deref(), Some("Alimentation"));
        // identical rows get distinct, stable ids
        assert_ne!(r.transactions[0].id, r.transactions[1].id);
        assert_eq!(r.transactions[2].amount, 285000);
        assert_eq!(
            parse(SAMPLE).unwrap().transactions[1].id,
            r.transactions[1].id
        );
    }

    #[test]
    fn rejects_unknown_header() {
        assert!(parse("foo;bar\n1;2\n").is_err());
    }
}
