# Budget Analysis

Workspace Rust : `crates/budget-core` (lib) + `crates/budget-cli` (binaire `budget`, CLI + MCP stdio) + `apps/desktop` (app Tauri 2, UI en HTML/JS sans framework dans `apps/desktop/ui`).

- App : `cargo run -p budget-desktop` (dev) ; bundle : `cd apps/desktop && bunx @tauri-apps/cli@2 build --bundles app`
- `tauri-plugin-dialog` est épinglé (2.4.x) tant que le Rust local est en 1.93.

- Vérifier : `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test`
- Essayer sans toucher à ses données : `BUDGET_HOME=/tmp/x cargo run -- import examples/boursorama-exemple.csv`
- Stockage : toute mutation passe par `Book` (`book.rs`) qui écrit un événement dans `<coffre>/events/<appareil>.jsonl` puis met à jour le cache SQLite. Ne jamais écrire dans `Store` directement depuis la CLI/MCP, sinon la modification ne se propage pas aux autres machines.
- Montants en centimes (`i64`), dépenses négatives.
- Textes utilisateur en français.
- Rien de personnel dans le dépôt (vrais relevés, clés API) : `examples/` ne contient que des données fictives.
- Outils IA : définis une seule fois dans `budget-core/src/tools.rs`, servis par le MCP (`budget-cli/src/mcp.rs`) et par le chat (`chat.rs`, boucle JSON outil/réponse compatible avec tous les fournisseurs, y compris les CLI). Un nouvel outil y est disponible partout.
