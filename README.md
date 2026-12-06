# Budget Analysis

Analyse de budget personnel **locale, open source et pilotable par agent IA**, écrite en Rust.

Importez l'export de vos opérations Boursorama, laissez l'app classer automatiquement vos dépenses,
classez avec elle les dépenses récurrentes qu'elle ne reconnaît pas, puis obtenez statistiques,
analyse de votre train de vie et recommandations personnalisées selon votre foyer.
Les données peuvent être partagées entre plusieurs ordinateurs via un simple dossier synchronisé
(Google Drive, iCloud Drive, Dropbox, OneDrive, Syncthing…).

> Statut : v0.1, CLI + serveur MCP. Interface graphique multiplateforme prévue (voir la feuille de route).

## Fonctionnalités

- **Import Boursorama** : export CSV des opérations (`;`, UTF-8 ou Windows-1252, colonnes repérées par nom). Ré-importer un fichier ne crée pas de doublons.
- **Classement automatique**, dans cet ordre : vos règles → ~200 mots-clés français (enseignes, opérateurs, impôts…) → catégorie fournie par la banque.
- **Classement assisté** (`budget assist`) : les marchands **récurrents** non classés d'abord, une question par marchand (pas par opération), la réponse devient une règle ; puis, si vous le voulez, le reste.
- **IA optionnelle** : Gemini, OpenRouter, Claude Code CLI ou Codex CLI, détectés automatiquement. Suggestions de catégories et analyse rédigée.
- **Serveur MCP** (`budget mcp`) : un agent (Claude Code, Codex, Claude Desktop…) peut lire les chiffres, classer, renseigner le foyer et écrire le rapport.
- **Statistiques** : revenus / dépenses / épargne par mois, par catégorie, charges récurrentes (loyer, abonnements…), principaux marchands.
- **Train de vie** : part essentiel / confort / épargne (lecture « 50/30/20 »), taux d'effort logement, dépense par unité de consommation (échelle OCDE/INSEE).
- **Profil du foyer** : adultes, âges des enfants, revenus, logement, objectif d'épargne, projets → recommandations personnalisées.
- **Partage multi-ordinateurs** par dossier synchronisé, sans serveur et sans conflit de synchronisation.
- **Rapport Markdown** déposé dans le dossier partagé, lisible sans l'app.

## Installation

```sh
cargo install --git https://github.com/isebmo/budget-analysis budget-analysis
```

Fonctionne sur macOS, Linux et Windows (Rust 1.87+). La commande installée s'appelle `budget`.

## Démarrage rapide

```sh
# 1. Exporter les opérations depuis Boursorama (Mes comptes → Opérations → Exporter, format CSV)
budget import ~/Downloads/export-operations.csv

# 2. Classer ce qui reste, avec vous
budget assist            # --ai pour des suggestions par IA

# 3. Décrire le foyer
budget household set --adults 2 --children 4,9 --income 5200 \
  --housing locataire --housing-cost 1250 --savings-target 15 --city Lyon \
  --goals "apport immobilier dans 3 ans"

# 4. Analyser
budget stats --months 12
budget advise            # --ai pour une analyse rédigée
budget report            # rapport Markdown dans <coffre>/reports/
```

Un relevé fictif est fourni pour essayer : `budget import examples/boursorama-exemple.csv`.

### Toutes les commandes

| Commande | Rôle |
|---|---|
| `import <csv…>` | Importer des exports Boursorama puis classer automatiquement |
| `classify [--ai]` | Relancer le classement automatique (et par IA pour le reste) |
| `assist [--ai] [--all]` | Classement assisté, marchands récurrents d'abord |
| `list [--unclassified] [-s texte] [--category c] [--from/--to]` | Lister les opérations |
| `set <id> <catégorie>` | Classer une opération à la main |
| `rules [list\|add\|rm]` | Règles apprises (`rules add "BOULANGERIE DUPONT" courses --sign -1`) |
| `categories` | Catégories et leur type (essentiel / confort / épargne / revenu / interne) |
| `stats [-m N] [--json]` | Statistiques |
| `advise [-m N] [--ai]` | Recommandations |
| `report [-m N] [--ai] [-o fichier]` | Rapport Markdown |
| `household [show\|set …]` | Profil du foyer |
| `vault [status\|use <dossier> [--migrate]\|sync]` | Dossier de données (local ou partagé) |
| `llm [status\|use <fournisseur>]` | Fournisseur IA par défaut sur cette machine |
| `mcp` | Serveur MCP sur stdio |

## Partager entre plusieurs ordinateurs

```sh
# Sur l'ordinateur qui a déjà les données : déplacer le coffre dans un dossier synchronisé
budget vault use ~/Library/Mobile\ Documents/com~apple~CloudDocs/Budget --migrate

# Sur chaque autre ordinateur (ou celui de la personne avec qui vous partagez)
budget vault use "/chemin/vers/le/dossier/partagé/Budget"
```

Le coffre contient :

```
Budget/
├── events/<appareil>.jsonl   journal des modifications, un fichier par ordinateur
└── reports/analyse-AAAA-MM-JJ.md
```

Chaque ordinateur n'écrit **que dans son propre journal** : deux machines n'écrivent jamais le même
fichier, donc aucun conflit de synchronisation, même hors ligne. La base SQLite n'est qu'un cache
local, reconstruit en rejouant tous les journaux (dans l'ordre chronologique, la dernière décision
l'emporte) dès qu'un autre ordinateur a écrit. Les clés API et préférences IA restent sur chaque
machine et ne sont jamais copiées dans le coffre.

- **iCloud Drive** : gardez le dossier téléchargé (« Toujours conserver sur cet appareil »), sinon les journaux peuvent être remplacés par des fichiers `.icloud`.
- Le coffre contient vos opérations **en clair** : ne le partagez qu'avec des personnes de confiance. Le chiffrement du coffre est sur la feuille de route.

## IA

| Fournisseur | Activation | Modèle par défaut |
|---|---|---|
| `gemini` | `GEMINI_API_KEY` | `gemini-flash-latest` |
| `openrouter` | `OPENROUTER_API_KEY` | `openrouter/auto` |
| `claude` | Claude Code installé (`claude`) | celui de votre compte |
| `codex` | Codex CLI installé (`codex`) | celui de votre compte |

`budget llm status` montre ce qui est disponible ; `--provider` et `--model` choisissent pour une commande,
`budget llm use claude` fixe le choix sur la machine.

**Ce qui est envoyé** : pour le classement, la clé marchand (ex. `CARREFOUR MARKET`), le sens, le nombre
d'opérations, le montant moyen et la catégorie banque ; pour l'analyse, uniquement des chiffres agrégés et le
profil du foyer. Jamais de numéro de compte ni de libellé brut. Sans IA, tout fonctionne.

## Brancher un agent (MCP)

Claude Code :

```sh
claude mcp add budget -- budget mcp
```

Codex (`~/.codex/config.toml`) :

```toml
[mcp_servers.budget]
command = "budget"
args = ["mcp"]
```

Claude Desktop (`claude_desktop_config.json`) :

```json
{ "mcpServers": { "budget": { "command": "budget", "args": ["mcp"] } } }
```

Outils exposés : `budget_summary`, `recommendations`, `list_transactions`, `list_categories`,
`unclassified_merchants`, `classify_merchant`, `set_transaction_category`, `add_rule`, `auto_classify`,
`import_boursorama`, `get_household`, `set_household`, `write_report`.

Exemple de demande à l'agent : « Classe mes dépenses récurrentes non classées en me demandant quand tu hésites,
puis écris un rapport sur notre train de vie avec ton analyse. »

## Architecture

```
crates/
├── budget-core   bibliothèque : import, normalisation des libellés, règles, coffre (journaux + cache SQLite),
│                 statistiques, recommandations, fournisseurs IA, rapport
└── budget-cli    binaire `budget` : CLI + serveur MCP
```

Le cœur est une bibliothèque sans interface : la future application graphique (et d'autres banques)
s'y branchent sans rien dupliquer.

## Feuille de route

- [ ] Application graphique multiplateforme (Tauri 2 : macOS, Windows, Linux, puis iOS / Android) sur `budget-core`
- [ ] Autres banques : CSV génériques avec correspondance de colonnes, OFX/QIF, puis Crédit Agricole, BNP, Société Générale, Fortuneo…
- [ ] Chiffrement du coffre partagé (phrase de passe, `age`)
- [ ] Budgets par catégorie et alertes de dépassement
- [ ] Sous-catégories et étiquettes (vacances 2026, travaux…)
- [ ] Détection des virements internes entre comptes du foyer
- [ ] Projection de fin de mois et de fin d'année

## Contribuer

Issues et pull requests bienvenues. `cargo fmt && cargo clippy --all-targets && cargo test` doit passer.
Les mots-clés de classement sont dans `crates/budget-core/src/classify.rs` (`BUILTIN_RULES`) : c'est le moyen
le plus simple de contribuer.

## Avertissement

Budget Analysis est un outil d'aide à la lecture de son budget, pas un conseil financier ou en investissement.
Projet indépendant, sans lien avec Boursorama / BoursoBank.

## Licence

Au choix : [MIT](LICENSE-MIT) ou [Apache 2.0](LICENSE-APACHE).
