use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// Amount in cents (negative = expense, positive = income).
pub type Money = i64;

pub fn fmt_eur(cents: Money) -> String {
    let neg = cents < 0;
    let abs = cents.unsigned_abs();
    let euros = abs / 100;
    let c = abs % 100;
    let digits = euros.to_string();
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push('\u{202f}');
        }
        grouped.push(ch);
    }
    format!("{}{},{:02} €", if neg { "-" } else { "" }, grouped, c)
}

/// Who decided the category of a transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Set by hand, or by a rule the user confirmed.
    User,
    /// Built-in keyword rule.
    Rule,
    /// Mapped from the category exported by the bank.
    Bank,
    /// Suggested by an AI provider.
    Llm,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::User => "user",
            Source::Rule => "rule",
            Source::Bank => "bank",
            Source::Llm => "llm",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "user" => Source::User,
            "rule" => Source::Rule,
            "bank" => Source::Bank,
            "llm" => Source::Llm,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Transaction {
    /// Stable identifier, used to de-duplicate re-imports.
    pub id: String,
    pub date: NaiveDate,
    pub value_date: Option<NaiveDate>,
    pub label: String,
    /// Normalised merchant key (e.g. `CARREFOUR CITY`), used for grouping and rules.
    pub merchant: String,
    pub amount: Money,
    pub bank_category: Option<String>,
    pub bank_category_parent: Option<String>,
    pub account: Option<String>,
    pub category: Option<String>,
    pub source: Option<Source>,
    pub note: Option<String>,
}
