//! Figures: monthly cash flow, category breakdown, recurring charges, lifestyle buckets.

use crate::categories::{self, Bucket};
use crate::model::{Money, Transaction};
use chrono::{Datelike, Months, NaiveDate};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Default, Serialize)]
pub struct MonthFigures {
    pub month: String,
    pub income: Money,
    /// Consumption (needs + wants), positive number.
    pub spending: Money,
    /// Net amount put aside on savings / investments, positive number.
    pub savings: Money,
    /// income - spending - savings
    pub balance: Money,
}

#[derive(Debug, Clone, Serialize)]
pub struct CategoryFigures {
    pub category: String,
    pub label: String,
    pub bucket: Bucket,
    /// Positive for spending.
    pub total: Money,
    pub monthly_average: Money,
    /// Share of spending, percent.
    pub share_pct: f64,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecurringCharge {
    pub merchant: String,
    pub category: Option<String>,
    pub monthly_amount: Money,
    pub months_seen: usize,
    pub last_date: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub months_count: usize,
    pub transactions: usize,
    pub unclassified: usize,
    pub unclassified_amount: Money,
    pub months: Vec<MonthFigures>,
    pub categories: Vec<CategoryFigures>,
    pub recurring: Vec<RecurringCharge>,
    pub top_merchants: Vec<(String, Money)>,
    pub avg_income: Money,
    pub avg_spending: Money,
    pub avg_savings: Money,
    /// Percent of income.
    pub savings_rate_pct: f64,
    pub needs_pct: f64,
    pub wants_pct: f64,
    /// Unclassified spending, percent of income (neither needs nor wants yet).
    pub unclassified_pct: f64,
}

/// Keep only the last `months` months of data (ending with the most recent transaction).
pub fn window(txs: &[Transaction], months: Option<u32>) -> Vec<Transaction> {
    let Some(m) = months else { return txs.to_vec() };
    let Some(last) = txs.iter().map(|t| t.date).max() else {
        return vec![];
    };
    let start = NaiveDate::from_ymd_opt(last.year(), last.month(), 1)
        .unwrap()
        .checked_sub_months(Months::new(m.saturating_sub(1)))
        .unwrap();
    txs.iter().filter(|t| t.date >= start).cloned().collect()
}

fn pct(part: Money, whole: Money) -> f64 {
    if whole <= 0 {
        0.0
    } else {
        part as f64 * 100.0 / whole as f64
    }
}

pub fn overview(txs: &[Transaction]) -> Option<Overview> {
    let from = txs.iter().map(|t| t.date).min()?;
    let to = txs.iter().map(|t| t.date).max()?;

    let mut months: BTreeMap<String, MonthFigures> = BTreeMap::new();
    let mut cats: HashMap<String, (Money, usize)> = HashMap::new();
    let mut merchants: HashMap<String, Money> = HashMap::new();
    let (mut needs, mut wants, mut unclassified_spend) = (0, 0, 0);
    let mut unclassified = 0;
    let mut unclassified_amount = 0;

    for t in txs {
        let key = t.date.format("%Y-%m").to_string();
        let m = months.entry(key.clone()).or_insert_with(|| MonthFigures {
            month: key,
            ..Default::default()
        });
        let is_unclassified = t.category.is_none();
        let bucket = match t.category.as_deref() {
            Some(c) => categories::bucket_of(c),
            None => {
                unclassified += 1;
                unclassified_amount += t.amount;
                if t.amount > 0 {
                    Bucket::Income
                } else {
                    Bucket::Wants
                }
            }
        };
        match bucket {
            Bucket::Internal => continue,
            Bucket::Income => m.income += t.amount,
            Bucket::Savings => m.savings -= t.amount,
            Bucket::Needs | Bucket::Wants => {
                // Refunds (positive amounts in a spending category) reduce spending.
                m.spending -= t.amount;
                if is_unclassified {
                    unclassified_spend -= t.amount
                } else if bucket == Bucket::Needs {
                    needs -= t.amount
                } else {
                    wants -= t.amount
                }
                if t.amount < 0 {
                    *merchants.entry(t.merchant.clone()).or_default() -= t.amount;
                }
            }
        }
        if bucket != Bucket::Income {
            let e = cats
                .entry(t.category.clone().unwrap_or_else(|| "non_classe".into()))
                .or_default();
            e.0 -= t.amount;
            e.1 += 1;
        }
    }
    for m in months.values_mut() {
        m.balance = m.income - m.spending - m.savings;
    }

    let n = months.len().max(1) as i64;
    let total_income: Money = months.values().map(|m| m.income).sum();
    let total_spending: Money = months.values().map(|m| m.spending).sum();
    let total_savings: Money = months.values().map(|m| m.savings).sum();

    let mut categories: Vec<CategoryFigures> = cats
        .into_iter()
        .map(|(id, (total, count))| {
            let (label, bucket) = match categories::get(&id) {
                Some(c) => (c.label.to_string(), c.bucket),
                None => ("Non classé".to_string(), Bucket::Wants),
            };
            CategoryFigures {
                share_pct: if bucket == Bucket::Savings {
                    0.0
                } else {
                    pct(total, total_spending)
                },
                monthly_average: total / n,
                category: id,
                label,
                bucket,
                total,
                count,
            }
        })
        .collect();
    categories.sort_by_key(|c| std::cmp::Reverse(c.total));

    let mut top_merchants: Vec<(String, Money)> = merchants.into_iter().collect();
    top_merchants.sort_by_key(|m| std::cmp::Reverse(m.1));
    top_merchants.truncate(15);

    Some(Overview {
        from,
        to,
        months_count: months.len(),
        transactions: txs.len(),
        unclassified,
        unclassified_amount,
        recurring: recurring_charges(txs),
        months: months.into_values().collect(),
        categories,
        top_merchants,
        avg_income: total_income / n,
        avg_spending: total_spending / n,
        avg_savings: total_savings / n,
        savings_rate_pct: pct(total_income - total_spending, total_income),
        needs_pct: pct(needs, total_income),
        wants_pct: pct(wants, total_income),
        unclassified_pct: pct(unclassified_spend, total_income),
    })
}

/// Expenses paid about once a month, in at least 3 distinct months, with a stable
/// amount (±25 % of the median): rent, subscriptions, insurance, energy…
pub fn recurring_charges(txs: &[Transaction]) -> Vec<RecurringCharge> {
    let mut by_merchant: HashMap<&str, Vec<&Transaction>> = HashMap::new();
    for t in txs.iter().filter(|t| t.amount < 0) {
        if t.category.as_deref().map(categories::bucket_of) == Some(Bucket::Internal) {
            continue;
        }
        by_merchant.entry(t.merchant.as_str()).or_default().push(t);
    }
    let mut out = Vec::new();
    for (merchant, ts) in by_merchant {
        let mut per_month: BTreeMap<String, Money> = BTreeMap::new();
        for t in &ts {
            *per_month
                .entry(t.date.format("%Y-%m").to_string())
                .or_default() -= t.amount;
        }
        // At least 3 months, and about one payment per month (a subscription,
        // not a shop visited every week).
        if per_month.len() < 3 || ts.len() * 2 > per_month.len() * 3 {
            continue;
        }
        let mut amounts: Vec<Money> = per_month.values().copied().collect();
        amounts.sort();
        let median = amounts[amounts.len() / 2];
        let stable = amounts
            .iter()
            .filter(|a| (**a - median).abs() * 4 <= median)
            .count();
        if stable * 4 < amounts.len() * 3 {
            continue;
        }
        let last = ts.iter().max_by_key(|t| t.date).unwrap();
        out.push(RecurringCharge {
            merchant: merchant.to_string(),
            category: last.category.clone(),
            monthly_amount: median,
            months_seen: per_month.len(),
            last_date: last.date,
        });
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.monthly_amount));
    out
}
