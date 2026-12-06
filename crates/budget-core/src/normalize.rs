//! Turn raw bank labels into a stable merchant key.
//!
//! `CARTE 12/03/24 CARREFOUR CITY CB*1234` → `CARREFOUR CITY`
//! `PRLV SEPA FREE MOBILE ECH/150324 ...`  → `FREE MOBILE`

use regex::Regex;
use std::sync::OnceLock;

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("valid regex"))
}

/// Upper-case, strip accents of common Latin letters, collapse spaces.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let c = match ch {
            'à' | 'â' | 'ä' | 'À' | 'Â' | 'Ä' => 'A',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'î' | 'ï' | 'Î' | 'Ï' => 'I',
            'ô' | 'ö' | 'Ô' | 'Ö' => 'O',
            'ù' | 'û' | 'ü' | 'Ù' | 'Û' | 'Ü' => 'U',
            'ç' | 'Ç' => 'C',
            _ => ch,
        };
        out.extend(c.to_uppercase());
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn merchant_key(label: &str) -> String {
    static PREFIX: OnceLock<Regex> = OnceLock::new();
    static CARD: OnceLock<Regex> = OnceLock::new();
    static DATES: OnceLock<Regex> = OnceLock::new();
    static REFS: OnceLock<Regex> = OnceLock::new();
    static NUMS: OnceLock<Regex> = OnceLock::new();
    static NOISE: OnceLock<Regex> = OnceLock::new();

    let mut s = fold(label);
    s = re(
        &PREFIX,
        r"^(PAIEMENT PAR CARTE|PAIEMENT CARTE|CARTE|PRLV SEPA|PRELEVEMENT|PRLV|VIR(EMENT)? (SEPA )?(INST(ANTANE)? )?(RECU |EMIS )?|VIR|AVOIR|RETRAIT DAB|RETRAIT|CHQ\.?|CHEQUE)\b\s*",
    )
    .replace(&s, "")
    .into_owned();
    s = re(&CARD, r"\bCB\*?\s?\d{4}\b")
        .replace_all(&s, " ")
        .into_owned();
    s = re(&DATES, r"\b\d{1,2}[/.-]\d{1,2}([/.-]\d{2,4})?\b")
        .replace_all(&s, " ")
        .into_owned();
    s = re(&REFS, r"\b(ECH|REF|MDT|RUM|ID|NNE|DE|FRAIS)[/: ]\S*")
        .replace_all(&s, " ")
        .into_owned();
    s = re(&NUMS, r"\b\S*\d{3,}\S*\b")
        .replace_all(&s, " ")
        .into_owned();
    s = re(&NOISE, r"[*/\\_.,:;#()\[\]'\x22-]+")
        .replace_all(&s, " ")
        .into_owned();
    let words: Vec<&str> = s.split_whitespace().take(3).collect();
    let key = words.join(" ");
    if key.is_empty() {
        fold(label)
    } else {
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_payment() {
        assert_eq!(
            merchant_key("CARTE 12/03/24 CARREFOUR CITY CB*1234"),
            "CARREFOUR CITY"
        );
    }

    #[test]
    fn direct_debit() {
        assert_eq!(
            merchant_key("PRLV SEPA FREE MOBILE ECH/150324 ID EMETTEUR/FR12ZZZ"),
            "FREE MOBILE"
        );
    }

    #[test]
    fn transfer() {
        assert_eq!(
            merchant_key("VIR SEPA ACME SAS SALAIRE MARS"),
            "ACME SAS SALAIRE"
        );
    }

    #[test]
    fn accents() {
        assert_eq!(fold("Prélèvement  café"), "PRELEVEMENT CAFE");
    }
}
