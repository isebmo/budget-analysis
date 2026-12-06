# Budget Analysis

Workspace Rust : `crates/budget-core` (lib) + `crates/budget-cli` (binaire `budget`, CLI + MCP stdio).

- Vérifier : `cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test`
- Essayer sans toucher à ses données : `BUDGET_HOME=/tmp/x cargo run -- import examples/boursorama-exemple.csv`
- Stockage : toute mutation passe par `Book` (`book.rs`) qui écrit un événement dans `<coffre>/events/<appareil>.jsonl` puis met à jour le cache SQLite. Ne jamais écrire dans `Store` directement depuis la CLI/MCP, sinon la modification ne se propage pas aux autres machines.
- Montants en centimes (`i64`), dépenses négatives.
- Textes utilisateur en français.
- Rien de personnel dans le dépôt (vrais relevés, clés API) : `examples/` ne contient que des données fictives.
