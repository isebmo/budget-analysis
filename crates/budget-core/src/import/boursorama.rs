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

    // Header names are compared folded (upper case, no accents): both the English
    // export (`dateOp;…;amount`) and the French one (`Date Opération;…;Solde`) work.
    let headers: Vec<String> = rdr.headers()?.iter().map(crate::normalize::fold).collect();
    let col = |names: &[&str]| {
        names
            .iter()
            .find_map(|n| headers.iter().position(|h| h == n))
    };

    // In the French export the amount column is called "Solde" and the account
    // balance comes later under the same name: the first "Solde" is the amount.
    let (Some(c_date), Some(c_label), Some(c_amount)) = (
        col(&["DATEOP", "DATE OPERATION", "DATE"]),
        col(&["LABEL", "LIBELLE"]),
        col(&["AMOUNT", "MONTANT", "SOLDE"]),
    ) else {
        bail!(
            "en-tête Boursorama non reconnu (attendu dateOp;…;label;…;amount). Trouvé : {}",
            headers.join(";")
        );
    };
    let c_val = col(&["DATEVAL", "DATE VALEUR"]);
    let c_cat = col(&["CATEGORY", "CATEGORIE"]);
    let c_parent = col(&["CATEGORYPARENT", "CATEGORIE PARENTE", "CATEGORIE PARENT"]);
    let c_supplier = col(&["SUPPLIERFOUND", "LIBELLE SUGGERE"]);
    let c_comment = col(&["COMMENT", "COMMENTAIRE"]);
    let c_account = col(&[
        "ACCOUNTLABEL",
        "LIBELLE COMPTE",
        "ACCOUNTNUM",
        "NUMERO COMPTE",
    ]);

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
        // The bank's suggested label is usually a clean merchant name, but for
        // transfers it repeats the raw label and for some wallets it is a
        // fragment such as "*paiement": normalise it, and fall back to the label.
        let merchant = supplier
            .as_deref()
            .filter(|s| s.trim().chars().next().is_some_and(|c| c.is_alphanumeric()))
            .map(merchant_key)
            .filter(|s| s.chars().count() >= 3)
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
    fn parses_french_export() {
        let text = "\u{feff}\"Date Opération\";\"Date Valeur\";Libellé;\"Libellé Suggéré\";Catégorie;\"Catégorie Parente\";Solde;Commentaire;\"Numéro Compte\";\"Libellé Compte\";Solde;Pointage
2026-11-30;2026-11-30;\"CARTE 28/11/26 INTERMARCHE\";Intermarché;Alimentation;\"Vie quotidienne\";-27,83;;4810********0000;ULTIM;-27.83;Non
2026-11-02;2026-11-02;\"Relevé différé Carte 4810********0000\";;\"Prélèvements cartes débit différé et cartes crédit conso\";\"Mouvements internes débiteurs\";-486,46;;00012345678;\"BoursoBank (joint)\";2711.85;Non
";
        let r = parse(&crate::import::decode(text.as_bytes())).unwrap();
        assert_eq!(r.transactions.len(), 2);
        let t = &r.transactions[0];
        assert_eq!(t.amount, -2783);
        assert_eq!(t.merchant, "INTERMARCHE");
        assert_eq!(t.account.as_deref(), Some("ULTIM"));
        let wallet = parse("dateOp;label;supplierFound;amount\n2026-01-01;CARTE 19/11/26 PAYPAL *PAIEMENT CB*5220;*paiement;-10,00\n2026-01-02;VIR SEPA DUPONT JEAN;VIR SEPA DUPONT Jean;-5,00\n").unwrap();
        assert_eq!(wallet.transactions[0].merchant, "PAYPAL PAIEMENT");
        assert_eq!(wallet.transactions[1].merchant, "DUPONT JEAN");
        assert_eq!(
            r.transactions[1].bank_category_parent.as_deref(),
            Some("Mouvements internes débiteurs")
        );
    }

    #[test]
    fn rejects_unknown_header() {
        assert!(parse("foo;bar\n1;2\n").is_err());
    }
}
