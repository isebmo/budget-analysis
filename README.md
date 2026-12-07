# Budget Analysis

Analyse de budget personnel **locale, open source et pilotable par agent IA**, écrite en Rust.

Importez l'export de vos opérations Boursorama, laissez l'app classer automatiquement vos dépenses,
classez avec elle les dépenses récurrentes qu'elle ne reconnaît pas, puis obtenez statistiques,
analyse de votre train de vie et recommandations personnalisées selon votre foyer.
Les données peuvent être partagées entre plusieurs ordinateurs via un simple dossier synchronisé
(Google Drive, iCloud Drive, Dropbox, OneDrive, Syncthing…).

> Statut : v0.1 : application macOS (Tauri), CLI et serveur MCP. Windows et Linux compilent le cœur et la CLI ; l'app de bureau y est à tester.

## Fonctionnalités

- **Import Boursorama** : export CSV des opérations, ancien format (`dateOp;…;amount`) comme nouveau (`Date Opération;…;Solde`), plusieurs comptes et cartes dans un même fichier. Les relevés mensuels de carte à débit différé sont neutralisés (sinon les achats compteraient deux fois). Ré-importer un fichier ne crée pas de doublons.
- **Classement automatique**, dans cet ordre : vos règles → catégorie fournie par la banque (issue du code commerçant de la carte) → ~200 mots-clés français (enseignes, opérateurs, impôts…).
- **Classement assisté** (`budget assist`) : les marchands **récurrents** non classés d'abord, une question par marchand (pas par opération), la réponse devient une règle ; puis, si vous le voulez, le reste.
- **IA optionnelle** : Gemini, OpenRouter, Claude Code CLI ou Codex CLI, détectés automatiquement. Suggestions de catégories et analyse rédigée.
- **Assistant intégré** : une barre de chat en bas de l'app (⌘K) ou `budget chat "…"`. On lui pose des questions (« combien je dépense en restaurants par mois ? ») ou on lui demande d'agir (classer, créer une règle ou une catégorie, mettre à jour le foyer, ouvrir les opérations concernées).
- **Serveur MCP** (`budget mcp`) : un agent (Claude Code, Codex, Claude Desktop…) peut lire les chiffres, classer, renseigner le foyer et écrire le rapport.
- **Statistiques** : revenus / dépenses / épargne par mois, par catégorie, charges récurrentes (loyer, abonnements…), principaux marchands.
- **Train de vie** : part essentiel / confort / épargne (lecture « 50/30/20 »), taux d'effort logement, dépense par unité de consommation (échelle OCDE/INSEE).
- **Catégories personnalisables** (Réglages ou `budget categories`), partagées entre les appareils.
- **Profil du foyer** : adultes, âges des enfants, revenus, logement, objectif d'épargne, projets → recommandations personnalisées.
- **Partage multi-ordinateurs** par dossier synchronisé, sans serveur et sans conflit de synchronisation.
- **Rapport Markdown** déposé dans le dossier partagé, lisible sans l'app.

## Installation

### Application de bureau (macOS)

```sh
git clone https://github.com/isebmo/budget-analysis && cd budget-analysis/apps/desktop
bunx @tauri-apps/cli@2 build --bundles app   # ou npx
cp -R "../../target/release/bundle/macos/Budget Analysis.app" /Applications/
```

Tableau de bord (revenus/dépenses par mois, train de vie, dépenses par catégorie), opérations avec
reclassement en un clic, page « À classer » (récurrents d'abord, suggestions IA), analyse et conseils,
profil du foyer, réglages du dossier partagé et de l'IA. Glissez-déposez vos CSV dans la fenêtre.
Raccourcis : ⌘O importer, ⌘1…⌘6 pages.

L'app reprend le `PATH` et les variables `*_API_KEY` de votre shell de connexion : Claude Code, Codex
et les clés Gemini/OpenRouter sont trouvés même quand elle est lancée depuis le Finder.

### Ligne de commande

```sh
cargo install --git https://github.com/isebmo/budget-analysis budget-analysis
```

Fonctionne sur macOS, Linux et Windows (Rust 1.87+). La commande installée s'appelle `budget`.
L'app et la CLI partagent les mêmes données.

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
| `rules [list\|add\|rm]` | Règles apprises (`rules add "BOULANGERIE DUPONT" courses --sign -1`, `--amount=-1479,06` pour un montant exact, `rm … --revert` pour annuler son classement) |
| `categories [list\|add\|edit\|hide\|show\|rm]` | Catégories : ajouter, renommer, changer de type (essentiel / confort / épargne / revenu / interne), masquer, supprimer en déplaçant les opérations |
| `stats [-m N] [--json]` | Statistiques |
| `advise [-m N] [--ai]` | Recommandations |
| `report [-m N] [--ai] [-o fichier]` | Rapport Markdown |
| `household [show\|set …]` | Profil du foyer |
| `vault [status\|use <dossier> [--migrate]\|sync]` | Dossier de données (local ou partagé) |
| `llm [status\|use <fournisseur>]` | Fournisseur IA par défaut sur cette machine |
| `chat "question"` | Question ou demande à l'assistant IA (il peut classer, créer des règles…) |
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
`budget llm use claude` fixe le choix sur la machine. En mode automatique, si un fournisseur échoue (connexion expirée, quota), le suivant est essayé.

**Ce qui est envoyé** : pour le classement, la clé marchand (ex. `CARREFOUR MARKET`), le sens, le nombre
d'opérations, le montant moyen et la catégorie banque ; pour l'analyse, uniquement des chiffres agrégés et le
profil du foyer. Jamais de numéro de compte ni de libellé brut. Sans IA, tout fonctionne.

**Assistant (chat)** : il consulte vos données avec les mêmes outils que le serveur MCP, et le fournisseur choisi
reçoit ce que ces outils renvoient. Pour une recherche d'opérations, cela inclut les libellés bruts (date, montant,
libellé, catégorie), jamais les numéros de compte. Choisissez le fournisseur en conséquence.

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
apps/
└── desktop       application Tauri 2 (Rust + HTML/JS sans framework) sur budget-core
crates/
├── budget-core   bibliothèque : import, normalisation des libellés, règles, coffre (journaux + cache SQLite),
│                 statistiques, recommandations, fournisseurs IA, outils agent (MCP + chat), rapport
└── budget-cli    binaire `budget` : CLI + serveur MCP
```

Le cœur est une bibliothèque sans interface : l'app de bureau, la CLI, le serveur MCP (et demain d'autres banques)
s'y branchent sans rien dupliquer.

## Feuille de route

- [x] Application de bureau Tauri 2 (macOS)
- [ ] Paquets Windows / Linux signés, puis iOS / Android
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
