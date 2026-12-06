//! Household profile, shared through the vault, used to personalise the analysis.

use serde::{Deserialize, Serialize};

pub const SETTING_KEY: &str = "household";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Household {
    /// Number of adults (14 years old and over).
    pub adults: u8,
    /// Ages of the children (used for consumption units).
    #[serde(default)]
    pub children_ages: Vec<u8>,
    /// Declared net monthly income of the household, in euros (all sources).
    pub monthly_income: Option<f64>,
    /// "proprietaire", "accedant" (repaying a mortgage), "locataire", "heberge".
    pub housing: Option<String>,
    /// Monthly rent or mortgage payment, in euros.
    pub housing_cost: Option<f64>,
    pub city: Option<String>,
    /// Target savings rate, in percent of income.
    pub savings_target_pct: Option<f64>,
    /// Free text: projects, constraints, priorities.
    pub goals: Option<String>,
}

impl Household {
    /// OECD-modified scale used by INSEE: 1 for the first adult, 0.5 per other
    /// person aged 14+, 0.3 per child under 14.
    pub fn consumption_units(&self) -> f64 {
        let adults = self.adults.max(1) as f64;
        let mut uc = 1.0 + (adults - 1.0) * 0.5;
        for &age in &self.children_ages {
            uc += if age >= 14 { 0.5 } else { 0.3 };
        }
        uc
    }

    pub fn is_empty(&self) -> bool {
        self.adults == 0 && self.monthly_income.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units() {
        let h = Household {
            adults: 2,
            children_ages: vec![4, 15],
            ..Default::default()
        };
        assert!((h.consumption_units() - 2.3).abs() < 1e-9);
    }
}
