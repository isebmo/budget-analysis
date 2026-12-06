//! Category taxonomy. Each category belongs to a lifestyle bucket used for the
//! needs / wants / savings analysis (the "50/30/20" reading of a budget).

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
    cat!("epargne_enfants", "Épargne des enfants (livrets, assurance vie…)", Savings),
    cat!("salaire", "Salaires", Income),
    cat!(
        "revenus_autres",
        "Autres revenus (remboursements, allocations…)",
        Income
    ),
    cat!("virements_internes", "Virements internes", Internal),
];

pub fn get(id: &str) -> Option<&'static Category> {
    CATEGORIES.iter().find(|c| c.id == id)
}

pub fn is_valid(id: &str) -> bool {
    get(id).is_some()
}

pub fn bucket_of(id: &str) -> Bucket {
    get(id).map(|c| c.bucket).unwrap_or(Bucket::Wants)
}

/// Compact list for prompts: `id: label` per line.
pub fn prompt_list() -> String {
    CATEGORIES
        .iter()
        .map(|c| format!("- {}: {}", c.id, c.label))
        .collect::<Vec<_>>()
        .join("\n")
}
