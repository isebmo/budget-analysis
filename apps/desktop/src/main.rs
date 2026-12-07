// Budget Analysis — desktop app. Thin Tauri layer over `budget-core`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use budget_core::{
    advice, categories, classify,
    household::{self, Household},
    import::boursorama,
    llm::{self, Provider},
    report, stats,
    store::Filter,
    Book, Source,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Manager, State};

struct App {
    book: Mutex<Book>,
}

type R<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

fn lock(app: &App) -> std::sync::MutexGuard<'_, Book> {
    app.book.lock().unwrap_or_else(|p| p.into_inner())
}

fn hh(book: &Book) -> Option<Household> {
    book.store()
        .get_setting::<Household>(household::SETTING_KEY)
        .ok()
        .flatten()
}

fn provider_for(book: &Book) -> anyhow::Result<Provider> {
    Provider::select(
        book.config.llm_provider.as_deref(),
        book.config.llm_model.clone(),
    )
}

// ---- chat --------------------------------------------------------------------

#[tauri::command]
async fn chat(
    handle: tauri::AppHandle,
    app: State<'_, App>,
    messages: Vec<budget_core::chat::Message>,
) -> R<budget_core::chat::Reply> {
    let p = provider_for(&lock(&app)).map_err(err)?;
    tauri::async_runtime::spawn_blocking(move || {
        budget_core::chat::run(
            |prompt| p.complete(prompt),
            &messages,
            |name, args| {
                // Lock per tool call only: the app stays usable while the model thinks.
                let app = handle.state::<App>();
                let mut book = lock(&app);
                budget_core::tools::call(&mut book, name, args)
            },
        )
    })
    .await
    .map_err(err)?
    .map_err(err)
}

// ---- overview ----------------------------------------------------------------

#[tauri::command]
fn dashboard(app: State<App>, months: Option<u32>) -> R<Value> {
    let book = lock(&app);
    let all = book.store().all().map_err(err)?;
    let (n, classified) = book.store().count().map_err(err)?;
    let txs = stats::window(&all, months);
    let o = stats::overview(&txs);
    let h = hh(&book);
    let adv = o
        .as_ref()
        .map(|o| advice::recommendations(o, h.as_ref()))
        .unwrap_or_default();
    Ok(json!({
        "overview": o,
        "advice": adv,
        "household": h,
        "consumption_units": h.as_ref().map(|h| h.consumption_units()),
        "count": n,
        "classified": classified,
    }))
}

#[tauri::command]
fn categories_list(app: State<App>) -> Value {
    let _book = lock(&app); // the registry follows the open book
    serde_json::to_value(categories::all()).unwrap_or_default()
}

#[tauri::command]
fn categories_usage(app: State<App>) -> R<HashMap<String, usize>> {
    let mut usage = HashMap::new();
    for t in lock(&app).store().all().map_err(err)? {
        if let Some(c) = t.category {
            *usage.entry(c).or_insert(0) += 1;
        }
    }
    Ok(usage)
}

#[tauri::command]
fn category_add(app: State<App>, label: String, bucket: categories::Bucket) -> R<String> {
    lock(&app).add_category(&label, bucket).map_err(err)
}

#[tauri::command]
fn category_update(
    app: State<App>,
    id: String,
    label: Option<String>,
    bucket: Option<categories::Bucket>,
    hidden: Option<bool>,
) -> R<()> {
    lock(&app)
        .update_category(&id, label.as_deref(), bucket, hidden)
        .map_err(err)
}

#[tauri::command]
fn category_delete(app: State<App>, id: String, target: String) -> R<usize> {
    lock(&app).delete_category(&id, &target).map_err(err)
}

// ---- transactions ------------------------------------------------------------

#[derive(Deserialize, Default)]
struct TxQuery {
    from: Option<String>,
    to: Option<String>,
    category: Option<String>,
    unclassified: Option<bool>,
    search: Option<String>,
    limit: Option<usize>,
}

#[tauri::command]
fn transactions(app: State<App>, query: TxQuery) -> R<Value> {
    let book = lock(&app);
    let txs = book
        .store()
        .list(&Filter {
            from: query.from.and_then(|s| s.parse().ok()),
            to: query.to.and_then(|s| s.parse().ok()),
            category: query.category.filter(|c| !c.is_empty()),
            unclassified_only: query.unclassified.unwrap_or(false),
            search: query.search.filter(|s| !s.is_empty()),
            limit: Some(query.limit.unwrap_or(3000)),
        })
        .map_err(err)?;
    serde_json::to_value(txs).map_err(err)
}

#[tauri::command]
fn set_category(app: State<App>, ids: Vec<String>, category: Option<String>) -> R<usize> {
    if let Some(c) = &category {
        if !categories::is_valid(c) {
            return Err(format!("catégorie inconnue {c}"));
        }
    }
    let src = category.as_ref().map(|_| Source::User);
    lock(&app).categorize(ids, category, src).map_err(err)
}

#[tauri::command]
fn set_note(app: State<App>, id: String, note: Option<String>) -> R<()> {
    lock(&app)
        .set_note(&id, note.filter(|n| !n.trim().is_empty()))
        .map_err(err)
}

// ---- classification ----------------------------------------------------------

#[derive(Serialize)]
struct GroupDto {
    merchant: String,
    sign: i8,
    count: usize,
    total: i64,
    average: i64,
    months: usize,
    recurring: bool,
    bank_category: Option<String>,
    examples: Vec<String>,
    accounts: Vec<String>,
}

fn unclassified(book: &Book) -> anyhow::Result<Vec<classify::MerchantGroup>> {
    let txs = book.store().list(&Filter {
        unclassified_only: true,
        ..Default::default()
    })?;
    Ok(classify::group_by_merchant(&txs))
}

#[tauri::command]
fn unclassified_groups(app: State<App>) -> R<Vec<GroupDto>> {
    let book = lock(&app);
    let txs = book
        .store()
        .list(&Filter {
            unclassified_only: true,
            ..Default::default()
        })
        .map_err(err)?;
    let accounts: HashMap<String, String> = txs
        .iter()
        .map(|t| (t.id.clone(), t.account.clone().unwrap_or_default()))
        .collect();
    Ok(classify::group_by_merchant(&txs)
        .into_iter()
        .map(|g| {
            let mut acc: Vec<String> = g
                .ids
                .iter()
                .filter_map(|i| accounts.get(i).cloned())
                .filter(|a| !a.is_empty())
                .collect();
            acc.sort();
            acc.dedup();
            GroupDto {
                merchant: g.merchant,
                sign: g.sign,
                count: g.count,
                total: g.total,
                average: g.average,
                months: g.months,
                recurring: g.recurring,
                bank_category: g.bank_category,
                examples: g.examples,
                accounts: acc,
            }
        })
        .collect())
}

#[tauri::command]
fn classify_merchant(
    app: State<App>,
    merchant: String,
    sign: i8,
    category: String,
    remember: bool,
) -> R<usize> {
    if !categories::is_valid(&category) {
        return Err(format!("catégorie inconnue {category}"));
    }
    let mut book = lock(&app);
    let groups = unclassified(&book).map_err(err)?;
    let Some(g) = groups
        .into_iter()
        .find(|g| g.merchant == merchant && g.sign == sign)
    else {
        return Ok(0);
    };
    classify::classify_group(&mut book, &g, &category, remember).map_err(err)
}

#[tauri::command]
fn auto_classify(app: State<App>) -> R<Value> {
    let r = classify::auto_classify(&mut lock(&app)).map_err(err)?;
    serde_json::to_value(r).map_err(err)
}

#[tauri::command]
fn rules(app: State<App>) -> R<Value> {
    serde_json::to_value(lock(&app).store().rules().map_err(err)?).map_err(err)
}

#[tauri::command]
fn add_rule(
    app: State<App>,
    pattern: String,
    category: String,
    sign: i8,
    amount: Option<i64>,
) -> R<usize> {
    if !categories::is_valid(&category) {
        return Err(format!("catégorie inconnue {category}"));
    }
    classify::add_rule_and_apply(
        &mut lock(&app),
        &pattern,
        &category,
        sign,
        amount.unwrap_or(0),
    )
    .map_err(err)
}

#[tauri::command]
fn delete_rule(
    app: State<App>,
    pattern: String,
    sign: i8,
    amount: Option<i64>,
    revert: bool,
) -> R<usize> {
    classify::delete_rule(&mut lock(&app), &pattern, sign, amount.unwrap_or(0), revert).map_err(err)
}

// ---- import ------------------------------------------------------------------

#[tauri::command]
fn import_files(app: State<App>, paths: Vec<String>) -> R<Value> {
    let mut book = lock(&app);
    let mut files = Vec::new();
    for p in paths {
        let path = PathBuf::from(&p);
        let r = boursorama::parse_file(&path).map_err(err)?;
        let read = r.transactions.len();
        let added = book.import(r.transactions).map_err(err)?;
        files.push(json!({
            "file": path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or(p),
            "read": read,
            "added": added,
            "skipped": r.skipped.len(),
        }));
    }
    let auto = classify::auto_classify(&mut book).map_err(err)?;
    Ok(json!({ "files": files, "auto": auto }))
}

// ---- household ---------------------------------------------------------------

#[tauri::command]
fn household_set(app: State<App>, household: Household) -> R<f64> {
    let uc = household.consumption_units();
    lock(&app)
        .set_setting(household::SETTING_KEY, &household)
        .map_err(err)?;
    Ok(uc)
}

// ---- vault & sync ------------------------------------------------------------

#[tauri::command]
fn vault_status(app: State<App>) -> R<Value> {
    let book = lock(&app);
    Ok(json!({
        "vault": book.vault(),
        "device_id": book.config.device_id,
        "device_name": book.config.device_name,
        "devices": book.devices().map_err(err)?,
    }))
}

#[tauri::command]
fn vault_use(app: State<App>, dir: String, migrate: bool) -> R<()> {
    let mut book = lock(&app);
    let cfg = Book::switch_vault(book.config.clone(), &PathBuf::from(dir), migrate).map_err(err)?;
    *book = Book::open_with(cfg).map_err(err)?;
    Ok(())
}

/// Called periodically: true if another device changed the shared folder.
#[tauri::command]
fn sync(app: State<App>) -> R<bool> {
    lock(&app).refresh().map_err(err)
}

// ---- AI ----------------------------------------------------------------------

#[tauri::command]
fn llm_status(app: State<App>) -> Value {
    let book = lock(&app);
    json!({
        "providers": llm::PROVIDERS,
        "available": llm::available(),
        "selected": book.config.llm_provider,
        "model": book.config.llm_model,
    })
}

#[tauri::command]
fn llm_use(app: State<App>, provider: Option<String>, model: Option<String>) -> R<()> {
    let mut book = lock(&app);
    book.config.llm_provider = provider.filter(|p| !p.is_empty());
    book.config.llm_model = model.filter(|m| !m.is_empty());
    book.config.save().map_err(err)
}

/// Ask the AI a category for every unclassified merchant. Does not apply anything.
#[tauri::command]
async fn ai_suggest(app: State<'_, App>) -> R<HashMap<String, String>> {
    let (p, groups) = {
        let book = lock(&app);
        (
            provider_for(&book).map_err(err)?,
            unclassified(&book).map_err(err)?,
        )
    };
    tauri::async_runtime::spawn_blocking(move || llm::suggest_categories(&p, &groups))
        .await
        .map_err(err)?
        .map_err(err)
}

#[tauri::command]
async fn ai_report(app: State<'_, App>, months: Option<u32>) -> R<String> {
    let (p, o, h) = {
        let book = lock(&app);
        let txs = stats::window(&book.store().all().map_err(err)?, months);
        let o = stats::overview(&txs).ok_or("aucune opération")?;
        (
            provider_for(&book).map_err(err)?,
            serde_json::to_value(o).map_err(err)?,
            serde_json::to_value(hh(&book)).map_err(err)?,
        )
    };
    tauri::async_runtime::spawn_blocking(move || llm::narrative_report(&p, &o, &h))
        .await
        .map_err(err)?
        .map_err(err)
}

#[tauri::command]
fn write_report(app: State<App>, months: Option<u32>, ai_text: Option<String>) -> R<String> {
    let book = lock(&app);
    let txs = stats::window(&book.store().all().map_err(err)?, months);
    let o = stats::overview(&txs).ok_or("aucune opération")?;
    let h = hh(&book);
    let adv = advice::recommendations(&o, h.as_ref());
    let md = report::markdown(&o, h.as_ref(), &adv, ai_text.as_deref());
    let name = format!("analyse-{}.md", chrono::Local::now().format("%Y-%m-%d"));
    let p = book.write_report(&name, &md).map_err(err)?;
    Ok(p.to_string_lossy().to_string())
}

/// Apps launched from the Finder get a minimal environment: no PATH to
/// `claude` / `codex`, no API keys. Import them from the user's login shell.
fn import_shell_env() {
    if !cfg!(target_os = "macos") && !cfg!(target_os = "linux") {
        return;
    }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let marker = "__BUDGET_ENV__";
    let Ok(out) = std::process::Command::new(&shell)
        .args(["-ilc", &format!("printf '{marker}'; env")])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let Some((_, env)) = text.split_once(marker) else {
        return;
    };
    for line in env.lines() {
        if let Some((k, v)) = line.split_once('=') {
            let wanted = k == "PATH" || k.ends_with("_API_KEY") || k.starts_with("BUDGET_");
            if wanted && std::env::var(k).ok().as_deref() != Some(v) {
                std::env::set_var(k, v);
            }
        }
    }
}

fn main() {
    import_shell_env();
    let book = match Book::open() {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Impossible d'ouvrir les données : {e:#}");
            std::process::exit(1);
        }
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(App {
            book: Mutex::new(book),
        })
        .invoke_handler(tauri::generate_handler![
            dashboard,
            categories_list,
            categories_usage,
            category_add,
            category_update,
            category_delete,
            transactions,
            set_category,
            set_note,
            unclassified_groups,
            classify_merchant,
            auto_classify,
            rules,
            add_rule,
            delete_rule,
            import_files,
            household_set,
            vault_status,
            vault_use,
            sync,
            llm_status,
            llm_use,
            ai_suggest,
            ai_report,
            write_report,
            chat,
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Budget Analysis");
}
