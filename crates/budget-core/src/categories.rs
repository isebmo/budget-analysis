//! Category taxonomy. Each category belongs to a lifestyle bucket used for the
//! needs / wants / savings analysis (the "50/30/20" reading of a budget).
//!
//! Built-in categories can be renamed, moved to another bucket or hidden, and
//! the household can add its own. These settings are shared through the vault
//! (setting [`SETTING_KEY`]); [`configure`] loads them into the process-wide
//! registry that every lookup below reads.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::RwLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bucket {
    /// Essential spending: housing, food at home, energy, health, transport to work…
    Needs,
    /// Discretionary spending: restaurants, leisure, shopping, travel…
    Wants,
    /// Money set aside: savings accounts, investments, loan principal repayments.
    Savings,
    /// Money coming in.
    Income,
    /// Transfers between the household's own accounts: excluded from the analysis.
    Internal,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Category {
    pub id: &'static str,
    pub label: &'static str,
    pub bucket: Bucket,
}

macro_rules! cat {
    ($id:literal, $label:literal, $b:ident) => {
        Category {
            id: $id,
            label: $label,
            bucket: Bucket::$b,
        }
    };
}

pub const CATEGORIES: &[Category] = &[
    cat!("logement", "Logement (loyer, crédit immo, charges)", Needs),
    cat!("energie", "Énergie & eau", Needs),
    cat!("courses", "Courses alimentaires", Needs),
    cat!(
        "transport",
        "Transport (carburant, transports, péages)",
        Needs
    ),
    cat!("credit_auto", "Crédit auto / moto (prêt, LOA, LLD)", Needs),
    cat!("credit_conso", "Crédits à la consommation", Needs),
    cat!("sante", "Santé", Needs),
    cat!("assurances", "Assurances", Needs),
    cat!("telecom", "Téléphone & internet", Needs),
    cat!("enfants", "Enfants (garde, école, activités)", Needs),
    cat!("impots", "Impôts & taxes", Needs),
    cat!(
        "emploi_domicile",
        "Emploi à domicile (CESU, Pajemploi, ménage, garde)",
        Needs
    ),
    cat!("banque", "Frais bancaires", Needs),
    cat!("restaurants", "Restaurants, cafés, livraison", Wants),
    cat!("loisirs", "Loisirs & culture", Wants),
    cat!(
        "abonnements",
        "Abonnements (streaming, apps, presse)",
        Wants
    ),
    cat!(
        "shopping",
        "Shopping (habillement, high-tech, maison)",
        Wants
    ),
    cat!("voyages", "Voyages & vacances", Wants),
    cat!("beaute", "Beauté & bien-être", Wants),
    cat!("cadeaux", "Cadeaux & dons", Wants),
    cat!("retraits", "Retraits d'espèces", Wants),
    cat!("divers", "Divers", Wants),
    cat!("epargne", "Épargne & investissement", Savings),
    cat!(
        "epargne_enfants",
        "Épargne des enfants (livrets, assurance vie…)",
        Savings
    ),
    cat!("salaire", "Salaires", Income),
    cat!(
        "revenus_autres",
        "Autres revenus (remboursements, allocations…)",
        Income
    ),
    cat!("virements_internes", "Virements internes", Internal),
];

pub const SETTING_KEY: &str = "categories";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomCategory {
    pub id: String,
    pub label: String,
    pub bucket: Bucket,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Override {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bucket: Option<Bucket>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

/// Household customisation of the taxonomy.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CategorySettings {
    #[serde(default)]
    pub custom: Vec<CustomCategory>,
    /// Changes to built-in categories, by id.
    #[serde(default)]
    pub overrides: BTreeMap<String, Override>,
}

/// A category as the household sees it.
#[derive(Debug, Clone, Serialize)]
pub struct CategoryInfo {
    pub id: String,
    pub label: String,
    pub bucket: Bucket,
    pub builtin: bool,
    /// Not offered in pickers any more; transactions keep it.
    pub hidden: bool,
}

static SETTINGS: RwLock<Option<CategorySettings>> = RwLock::new(None);

/// Load the household's settings into the registry.
pub fn configure(settings: CategorySettings) {
    *SETTINGS.write().unwrap_or_else(|p| p.into_inner()) = Some(settings);
}

pub fn settings() -> CategorySettings {
    SETTINGS
        .read()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .unwrap_or_default()
}

/// Every category: built-in ones (with the household's changes), then custom ones.
pub fn all() -> Vec<CategoryInfo> {
    let s = settings();
    let mut out: Vec<CategoryInfo> = CATEGORIES
        .iter()
        .map(|c| {
            let o = s.overrides.get(c.id).cloned().unwrap_or_default();
            CategoryInfo {
                id: c.id.to_string(),
                label: o.label.unwrap_or_else(|| c.label.to_string()),
                bucket: o.bucket.unwrap_or(c.bucket),
                builtin: true,
                hidden: o.hidden,
            }
        })
        .collect();
    out.extend(s.custom.into_iter().map(|c| CategoryInfo {
        id: c.id,
        label: c.label,
        bucket: c.bucket,
        builtin: false,
        hidden: false,
    }));
    out
}

/// Categories offered in pickers and to the AI.
pub fn visible() -> Vec<CategoryInfo> {
    all().into_iter().filter(|c| !c.hidden).collect()
}

pub fn get(id: &str) -> Option<CategoryInfo> {
    all().into_iter().find(|c| c.id == id)
}

pub fn is_valid(id: &str) -> bool {
    get(id).is_some()
}

pub fn bucket_of(id: &str) -> Bucket {
    get(id).map(|c| c.bucket).unwrap_or(Bucket::Wants)
}

/// Compact list for prompts: `id: label` per line.
pub fn prompt_list() -> String {
    visible()
        .iter()
        .map(|c| format!("- {}: {}", c.id, c.label))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A new, unused id derived from a label (`Animaux de compagnie` → `animaux_de_compagnie`).
pub fn new_id(label: &str) -> String {
    let base: String = crate::normalize::fold(label)
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .split('_')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    let base = if base.is_empty() {
        "categorie".to_string()
    } else {
        base
    };
    let mut id = base.clone();
    let mut n = 2;
    while is_valid(&id) {
        id = format!("{base}_{n}");
        n += 1;
    }
    id
}
