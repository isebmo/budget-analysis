mod mcp;

use anyhow::{bail, Context, Result};
use budget_core::{
    advice, categories, classify,
    household::{self, Household},
    import::boursorama,
    llm::{self, Provider},
    model::fmt_eur,
    report, stats,
    store::Filter,
    Book, LocalConfig, Source,
};
use chrono::NaiveDate;
use clap::{Parser, Subcommand};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "budget",
    version,
    about = "Budget Analysis : analyse de budget personnel, locale et open source"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Importer un ou plusieurs exports CSV Boursorama, puis classer automatiquement
    Import { files: Vec<PathBuf> },
    /// Classement automatique (règles, mots-clés, catégories banque), avec --ai pour le reste
    Classify {
        #[arg(long)]
        ai: bool,
        #[command(flatten)]
        llm: LlmArgs,
    },
    /// Classement assisté : les dépenses récurrentes non classées d'abord, puis le reste
    Assist {
        /// Proposer une catégorie par IA pour chaque marchand
        #[arg(long)]
        ai: bool,
        /// Inclure directement les opérations ponctuelles
        #[arg(long)]
        all: bool,
        #[command(flatten)]
        llm: LlmArgs,
    },
    /// Lister les opérations
    List {
        #[arg(long)]
        from: Option<NaiveDate>,
        #[arg(long)]
        to: Option<NaiveDate>,
        #[arg(long)]
        category: Option<String>,
        #[arg(long)]
        unclassified: bool,
        #[arg(long, short)]
        search: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Classer une opération à la main
    Set { id: String, category: String },
    /// Règles de classement apprises
    Rules {
        #[command(subcommand)]
        cmd: Option<RulesCmd>,
    },
    /// Catégories : lister, ajouter, renommer, masquer, supprimer
    Categories {
        #[command(subcommand)]
        cmd: Option<CatCmd>,
    },
    /// Statistiques : revenus, dépenses, catégories, charges récurrentes
    Stats {
        /// Limiter aux N derniers mois
        #[arg(long, short)]
        months: Option<u32>,
        #[arg(long)]
        json: bool,
    },
    /// Recommandations personnalisées
    Advise {
        #[arg(long, short)]
        months: Option<u32>,
        /// Ajouter une analyse rédigée par IA (chiffres agrégés uniquement)
        #[arg(long)]
        ai: bool,
        #[command(flatten)]
        llm: LlmArgs,
    },
    /// Générer un rapport Markdown (dans le dossier partagé par défaut)
    Report {
        #[arg(long, short)]
        months: Option<u32>,
        #[arg(long)]
        ai: bool,
        /// Fichier de sortie (par défaut : <coffre>/reports/analyse-AAAA-MM-JJ.md)
        #[arg(long, short)]
        out: Option<PathBuf>,
        #[command(flatten)]
        llm: LlmArgs,
    },
    /// Profil du foyer (partagé) pour une analyse personnalisée
    Household {
        #[command(subcommand)]
        cmd: Option<HouseholdCmd>,
    },
    /// Coffre de données : dossier local ou partagé (Drive, iCloud, Dropbox, Syncthing…)
    Vault {
        #[command(subcommand)]
        cmd: Option<VaultCmd>,
    },
    /// Fournisseurs IA (Gemini, OpenRouter, Claude Code, Codex)
    Llm {
        #[command(subcommand)]
        cmd: Option<LlmCmd>,
    },
    /// Poser une question à l'assistant IA, qui peut aussi agir (classer, créer des règles…)
    Chat {
        /// La question ou la demande
        #[arg(required = true)]
        question: Vec<String>,
        #[command(flatten)]
        llm: LlmArgs,
    },
    /// Serveur MCP (stdio) pour brancher un agent IA
    Mcp,
}

#[derive(clap::Args, Clone)]
struct LlmArgs {
    /// gemini | openrouter | claude | codex
    #[arg(long)]
    provider: Option<String>,
    #[arg(long)]
    model: Option<String>,
}

#[derive(Subcommand)]
enum RulesCmd {
    List,
    /// Ajouter une règle : tout libellé contenant MOTIF → CATEGORIE
    Add {
        pattern: String,
        category: String,
        /// Ne s'applique qu'aux dépenses (-1), revenus (1) ou les deux (0)
        #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
        sign: i8,
        /// Seulement les opérations de ce montant exact (ex. -1479,06)
        #[arg(long, allow_hyphen_values = true)]
        amount: Option<String>,
    },
    Rm {
        pattern: String,
        #[arg(long, default_value_t = 0, allow_hyphen_values = true)]
        sign: i8,
        #[arg(long, allow_hyphen_values = true)]
        amount: Option<String>,
        /// Déclasser les opérations que la règle avait classées (puis reclasser automatiquement)
        #[arg(long)]
        revert: bool,
    },
}

#[derive(Subcommand)]
enum CatCmd {
    List,
    /// Ajouter une catégorie (type : needs | wants | savings | income | internal)
    Add {
        label: String,
        #[arg(long, default_value = "wants")]
        bucket: String,
    },
    /// Renommer et/ou changer le type d'une catégorie
    Edit {
        id: String,
        #[arg(long)]
        label: Option<String>,
        #[arg(long)]
        bucket: Option<String>,
    },
    /// Masquer une catégorie intégrée (elle n'est plus proposée)
    Hide {
        id: String,
    },
    Show {
        id: String,
    },
    /// Supprimer une catégorie perso ; ses opérations et règles vont dans --into
    Rm {
        id: String,
        #[arg(long)]
        into: String,
    },
}

fn parse_bucket(s: &str) -> Result<budget_core::categories::Bucket> {
    serde_json::from_value(serde_json::Value::String(s.to_lowercase()))
        .context("type inconnu (needs, wants, savings, income, internal)")
}

#[derive(Subcommand)]
enum HouseholdCmd {
    Show,
    Set {
        #[arg(long)]
        adults: Option<u8>,
        /// Âges des enfants, séparés par des virgules (ex. 4,9,15)
        #[arg(long, value_delimiter = ',')]
        children: Option<Vec<u8>>,
        /// Revenu net mensuel du foyer (€)
        #[arg(long)]
        income: Option<f64>,
        /// proprietaire | accedant | locataire | heberge
        #[arg(long)]
        housing: Option<String>,
        /// Loyer ou mensualité de crédit (€)
        #[arg(long)]
        housing_cost: Option<f64>,
        #[arg(long)]
        city: Option<String>,
        /// Objectif d'épargne, en % des revenus
        #[arg(long)]
        savings_target: Option<f64>,
        #[arg(long)]
        goals: Option<String>,
    },
}

#[derive(Subcommand)]
enum VaultCmd {
    Status,
    /// Utiliser ce dossier (partagé) comme coffre ; --migrate y copie les données actuelles
    Use {
        dir: PathBuf,
        #[arg(long)]
        migrate: bool,
    },
    /// Reconstruire le cache local depuis les journaux du coffre
    Sync,
}

#[derive(Subcommand)]
enum LlmCmd {
    Status,
    /// Fournisseur par défaut sur cette machine
    Use {
        provider: String,
        #[arg(long)]
        model: Option<String>,
    },
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("Erreur : {e:#}");
        std::process::exit(1);
    }
}

fn provider(book: &Book, a: &LlmArgs) -> Result<Provider> {
    let pref = a
        .provider
        .clone()
        .or_else(|| book.config.llm_provider.clone());
    let model = a.model.clone().or_else(|| book.config.llm_model.clone());
    Provider::select(pref.as_deref(), model)
}

fn household_of(book: &Book) -> Result<Option<Household>> {
    book.store()
        .get_setting::<Household>(household::SETTING_KEY)
}

fn overview(book: &Book, months: Option<u32>) -> Result<stats::Overview> {
    let txs = stats::window(&book.store().all()?, months);
    stats::overview(&txs).context("aucune opération : commencez par `budget import fichier.csv`")
}

fn run(cli: Cli) -> Result<()> {
    if let Cmd::Mcp = cli.cmd {
        return mcp::serve();
    }
    let mut book = Book::open()?;
    match cli.cmd {
        Cmd::Import { files } => {
            if files.is_empty() {
                bail!("indiquez au moins un fichier CSV");
            }
            for f in files {
                let r = boursorama::parse_file(&f)?;
                let total = r.transactions.len();
                let added = book.import(r.transactions)?;
                println!("{} : {} opérations lues, {} nouvelles, {} déjà connues", f.display(), total, added, total - added);
                for (line, why) in r.skipped.iter().take(10) {
                    println!("  ligne {line} ignorée : {why}");
                }
            }
            auto(&mut book)?;
        }
        Cmd::Classify { ai, llm } => {
            auto(&mut book)?;
            if ai {
                ai_classify(&mut book, &llm)?;
            }
        }
        Cmd::Assist { ai, all, llm } => assist(&mut book, ai, all, &llm)?,
        Cmd::List { from, to, category, unclassified, search, limit, json } => {
            let txs = book.store().list(&Filter {
                from,
                to,
                category,
                unclassified_only: unclassified,
                search,
                limit: Some(limit),
            })?;
            if json {
                println!("{}", serde_json::to_string_pretty(&txs)?);
            } else {
                for t in txs {
                    println!(
                        "{}  {}  {:>13}  {:<18} {}",
                        &t.id[..8],
                        t.date,
                        fmt_eur(t.amount),
                        t.category.as_deref().unwrap_or("—"),
                        t.label
                    );
                }
            }
        }
        Cmd::Set { id, category } => {
            check_category(&category)?;
            let ids: Vec<String> = book.store().all()?.into_iter().filter(|t| t.id.starts_with(&id)).map(|t| t.id).collect();
            match ids.len() {
                0 => bail!("aucune opération ne commence par {id}"),
                1 => {
                    book.categorize(ids, Some(category), Some(Source::User))?;
                    println!("Classée.");
                }
                n => bail!("{n} opérations commencent par {id} : précisez l'identifiant"),
            }
        }
        Cmd::Rules { cmd } => match cmd.unwrap_or(RulesCmd::List) {
            RulesCmd::List => {
                for r in book.store().rules()? {
                    let s = match r.sign { -1 => "dépenses", 1 => "revenus", _ => "tout" };
                    let amt = if r.amount != 0 { format!(", montant {}", fmt_eur(r.amount)) } else { String::new() };
                    println!("{:<30} → {:<18} ({s}{amt})", r.pattern, r.category);
                }
            }
            RulesCmd::Add { pattern, category, sign, amount } => {
                check_category(&category)?;
                let amount = parse_amount_arg(amount.as_deref())?;
                let n = classify::add_rule_and_apply(&mut book, &pattern, &category, sign, amount)?;
                println!("Règle ajoutée, {n} opération(s) reclassée(s).");
            }
            RulesCmd::Rm { pattern, sign, amount, revert } => {
                let amount = parse_amount_arg(amount.as_deref())?;
                let sign = if amount != 0 { amount.signum() as i8 } else { sign };
                let n = classify::delete_rule(&mut book, &pattern, sign, amount, revert)?;
                println!("Règle supprimée{}.", if revert { format!(", {n} opération(s) déclassée(s) puis reclassées automatiquement") } else { String::new() });
            }
        },
        Cmd::Categories { cmd } => match cmd.unwrap_or(CatCmd::List) {
            CatCmd::List => {
                for c in categories::all() {
                    let tag = if c.hidden { " (masquée)" } else if !c.builtin { " (perso)" } else { "" };
                    println!("{:<22} {:<10} {}{tag}", c.id, format!("{:?}", c.bucket).to_lowercase(), c.label);
                }
            }
            CatCmd::Add { label, bucket } => {
                let id = book.add_category(&label, parse_bucket(&bucket)?)?;
                println!("Catégorie ajoutée : {id}");
            }
            CatCmd::Edit { id, label, bucket } => {
                let bucket = bucket.as_deref().map(parse_bucket).transpose()?;
                book.update_category(&id, label.as_deref(), bucket, None)?;
                println!("Catégorie modifiée.");
            }
            CatCmd::Hide { id } => book.update_category(&id, None, None, Some(true))?,
            CatCmd::Show { id } => book.update_category(&id, None, None, Some(false))?,
            CatCmd::Rm { id, into } => {
                let n = book.delete_category(&id, &into)?;
                println!("Catégorie supprimée, {n} opération(s) déplacée(s) vers {into}.");
            }
        },
        Cmd::Stats { months, json } => {
            let o = overview(&book, months)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&o)?);
            } else {
                print_stats(&o);
            }
        }
        Cmd::Chat { question, llm } => {
            let p = provider(&book, &llm)?;
            eprintln!("Assistant : {}…", p.name);
            let history = [budget_core::chat::Message {
                role: "user".into(),
                content: question.join(" "),
            }];
            let r = budget_core::chat::run(
                |prompt| p.complete(prompt),
                &history,
                |name, args| {
                    eprintln!("  → {name} {args}");
                    budget_core::tools::call(&mut book, name, args)
                },
            )?;
            println!("{}", r.reply);
        }
        Cmd::Advise { months, ai, llm } => {
            let o = overview(&book, months)?;
            let h = household_of(&book)?;
            for a in advice::recommendations(&o, h.as_ref()) {
                println!("[{:?}] {}\n    {}\n", a.level, a.title, a.detail);
            }
            if ai {
                let p = provider(&book, &llm)?;
                eprintln!("Analyse rédigée par {}…", p.name);
                println!("{}", llm::narrative_report(&p, &serde_json::to_value(&o)?, &serde_json::to_value(&h)?)?);
            }
        }
        Cmd::Report { months, ai, out, llm } => {
            let o = overview(&book, months)?;
            let h = household_of(&book)?;
            let adv = advice::recommendations(&o, h.as_ref());
            let ai_text = if ai {
                let p = provider(&book, &llm)?;
                Some(llm::narrative_report(&p, &serde_json::to_value(&o)?, &serde_json::to_value(&h)?)?)
            } else {
                None
            };
            let md = report::markdown(&o, h.as_ref(), &adv, ai_text.as_deref());
            let path = match out {
                Some(p) => {
                    std::fs::write(&p, &md)?;
                    p
                }
                None => book.write_report(&format!("analyse-{}.md", chrono::Local::now().format("%Y-%m-%d")), &md)?,
            };
            println!("Rapport écrit : {}", path.display());
        }
        Cmd::Household { cmd } => match cmd.unwrap_or(HouseholdCmd::Show) {
            HouseholdCmd::Show => match household_of(&book)? {
                Some(h) => println!("{}\nUnités de consommation : {:.1}", serde_json::to_string_pretty(&h)?, h.consumption_units()),
                None => println!("Foyer non renseigné : `budget household set --adults 2 --children 4,9 --income 4800 …`"),
            },
            HouseholdCmd::Set { adults, children, income, housing, housing_cost, city, savings_target, goals } => {
                let mut h = household_of(&book)?.unwrap_or_default();
                if let Some(v) = adults { h.adults = v }
                if let Some(v) = children { h.children_ages = v }
                if let Some(v) = income { h.monthly_income = Some(v) }
                if let Some(v) = housing { h.housing = Some(v) }
                if let Some(v) = housing_cost { h.housing_cost = Some(v) }
                if let Some(v) = city { h.city = Some(v) }
                if let Some(v) = savings_target { h.savings_target_pct = Some(v) }
                if let Some(v) = goals { h.goals = Some(v) }
                book.set_setting(household::SETTING_KEY, &h)?;
                println!("Foyer enregistré ({:.1} UC).", h.consumption_units());
            }
        },
        Cmd::Vault { cmd } => match cmd.unwrap_or(VaultCmd::Status) {
            VaultCmd::Status => {
                let (n, c) = book.store().count()?;
                println!("Coffre : {}", book.vault().display());
                println!("Cet appareil : {} ({})", book.config.device_name, book.config.device_id);
                println!("Opérations : {n} dont {c} classées");
                println!("Journaux :");
                for (id, size) in book.devices()? {
                    let me = if id == book.config.device_id { "  ← cet appareil" } else { "" };
                    println!("  {id}  {} Ko{me}", size / 1024);
                }
            }
            VaultCmd::Use { dir, migrate } => {
                let dir = if dir.is_absolute() { dir } else { std::env::current_dir()?.join(dir) };
                let cfg = Book::switch_vault(book.config.clone(), &dir, migrate)?;
                let book = Book::open_with(cfg)?;
                let (n, _) = book.store().count()?;
                println!("Coffre : {} ({} opérations, {} appareil(s))", dir.display(), n, book.devices()?.len());
            }
            VaultCmd::Sync => {
                let s = book.rebuild()?;
                println!("{} événements de {} appareil(s) rejoués{}", s.events, s.devices,
                    if s.unreadable > 0 { format!(", {} ligne(s) en cours de synchronisation ignorée(s)", s.unreadable) } else { String::new() });
            }
        },
        Cmd::Llm { cmd } => match cmd.unwrap_or(LlmCmd::Status) {
            LlmCmd::Status => {
                let avail = llm::available();
                for p in llm::PROVIDERS {
                    println!("{:<11} {}", p, if avail.contains(p) { "disponible" } else { "—" });
                }
                println!("Par défaut : {}", book.config.llm_provider.as_deref().unwrap_or("premier disponible"));
            }
            LlmCmd::Use { provider, model } => {
                if !llm::PROVIDERS.contains(&provider.as_str()) {
                    bail!("choix : {}", llm::PROVIDERS.join(", "));
                }
                let mut cfg: LocalConfig = book.config.clone();
                cfg.llm_provider = Some(provider);
                cfg.llm_model = model;
                cfg.save()?;
                println!("Enregistré pour cette machine.");
            }
        },
        Cmd::Mcp => unreachable!(),
    }
    Ok(())
}

fn parse_amount_arg(a: Option<&str>) -> Result<i64> {
    match a {
        None => Ok(0),
        Some(s) => budget_core::import::parse_amount(s).context("montant illisible (ex. -1479,06)"),
    }
}

fn check_category(c: &str) -> Result<()> {
    if !categories::is_valid(c) {
        bail!("catégorie inconnue « {c} » (voir `budget categories`)");
    }
    Ok(())
}

fn auto(book: &mut Book) -> Result<()> {
    let r = classify::auto_classify(book)?;
    println!(
        "Classement auto : {} par vos règles, {} par mots-clés, {} par catégorie banque. Restent {} non classées.",
        r.by_user_rule, r.by_builtin, r.by_bank, r.remaining
    );
    if r.remaining > 0 {
        println!("→ `budget assist` pour les classer avec vous (ou `budget classify --ai`).");
    }
    Ok(())
}

fn ai_classify(book: &mut Book, a: &LlmArgs) -> Result<()> {
    let txs = book.store().list(&Filter {
        unclassified_only: true,
        ..Default::default()
    })?;
    let groups = classify::group_by_merchant(&txs);
    if groups.is_empty() {
        return Ok(());
    }
    let p = provider(book, a)?;
    eprintln!("{} marchands envoyés à {}…", groups.len(), p.name);
    let suggestions = llm::suggest_categories(&p, &groups)?;
    let mut n = 0;
    for g in &groups {
        if let Some(c) = suggestions.get(&g.merchant) {
            n += book.categorize(g.ids.clone(), Some(c.clone()), Some(Source::Llm))?;
        }
    }
    println!("IA : {n} opérations classées (source « llm », modifiables via `budget assist` ou `budget set`).");
    Ok(())
}

fn prompt(msg: &str) -> Result<Option<String>> {
    print!("{msg}");
    io::stdout().flush()?;
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line)? == 0 {
        return Ok(None);
    }
    Ok(Some(line.trim().to_string()))
}

fn print_categories() {
    for (i, c) in categories::visible().iter().enumerate() {
        print!("{:>2}. {:<20}", i + 1, c.id);
        if i % 3 == 2 {
            println!();
        }
    }
    println!();
}

fn assist(book: &mut Book, ai: bool, all: bool, a: &LlmArgs) -> Result<()> {
    auto(book)?;
    let txs = book.store().list(&Filter {
        unclassified_only: true,
        ..Default::default()
    })?;
    let groups = classify::group_by_merchant(&txs);
    let (recurring, others): (Vec<_>, Vec<_>) = groups.into_iter().partition(|g| g.recurring);
    if recurring.is_empty() && others.is_empty() {
        println!("Tout est classé. 🎉");
        return Ok(());
    }
    let suggestions = if ai {
        let p = provider(book, a)?;
        eprintln!("Suggestions demandées à {}…", p.name);
        let mut both = recurring.clone();
        both.extend(others.iter().cloned());
        llm::suggest_categories(&p, &both).unwrap_or_else(|e| {
            eprintln!("IA indisponible ({e}), on continue sans.");
            Default::default()
        })
    } else {
        Default::default()
    };

    println!(
        "\n{} marchands récurrents et {} ponctuels non classés.",
        recurring.len(),
        others.len()
    );
    println!("Répondez par le numéro ou l'identifiant de catégorie. Entrée = suggestion, s = passer, ? = liste, q = quitter.\n");
    print_categories();

    let mut queue: Vec<_> = recurring;
    let mut asked_rest = all;
    if all {
        queue.extend(others.iter().cloned());
    }
    let mut i = 0;
    loop {
        if i >= queue.len() {
            if asked_rest || others.is_empty() {
                break;
            }
            asked_rest = true;
            match prompt(&format!(
                "\nClasser aussi les {} marchands ponctuels ? [o/N] ",
                others.len()
            ))? {
                Some(r) if r.eq_ignore_ascii_case("o") || r.eq_ignore_ascii_case("y") => {
                    queue.extend(others.iter().cloned());
                    continue;
                }
                _ => break,
            }
        }
        let g = &queue[i];
        i += 1;
        let suggestion = suggestions.get(&g.merchant).cloned();
        println!(
            "\n[{}/{}] {}  —  {} opération(s), {} mois, total {} (moy. {}){}",
            i,
            queue.len(),
            g.merchant,
            g.count,
            g.months,
            fmt_eur(g.total),
            fmt_eur(g.average),
            g.bank_category
                .as_deref()
                .map(|c| format!(", banque : {c}"))
                .unwrap_or_default()
        );
        for ex in &g.examples {
            println!("    {ex}");
        }
        let hint = suggestion
            .as_deref()
            .map(|s| format!(" [{s}]"))
            .unwrap_or_default();
        loop {
            let Some(ans) = prompt(&format!("  Catégorie{hint} : "))? else {
                return Ok(());
            };
            let choice = match ans.as_str() {
                "q" => return Ok(()),
                "s" => break,
                "?" => {
                    print_categories();
                    continue;
                }
                "" => match &suggestion {
                    Some(s) => s.clone(),
                    None => continue,
                },
                s => match s.parse::<usize>() {
                    Ok(n) if n >= 1 && n <= categories::visible().len() => {
                        categories::visible()[n - 1].id.clone()
                    }
                    _ if categories::is_valid(s) => s.to_string(),
                    _ => {
                        println!("  Catégorie inconnue.");
                        continue;
                    }
                },
            };
            let n = classify::classify_group(book, g, &choice, true)?;
            println!(
                "  ✓ {n} opération(s) → {choice} (règle « {} » mémorisée)",
                g.merchant
            );
            break;
        }
    }
    let (n, c) = book.store().count()?;
    println!("\n{c}/{n} opérations classées.");
    Ok(())
}

fn print_stats(o: &stats::Overview) {
    println!(
        "Période {} → {} ({} mois, {} opérations)\n",
        o.from, o.to, o.months_count, o.transactions
    );
    println!(
        "{:<8} {:>14} {:>14} {:>14} {:>14}",
        "Mois", "Revenus", "Dépenses", "Épargne", "Solde"
    );
    for m in &o.months {
        println!(
            "{:<8} {:>14} {:>14} {:>14} {:>14}",
            m.month,
            fmt_eur(m.income),
            fmt_eur(m.spending),
            fmt_eur(m.savings),
            fmt_eur(m.balance)
        );
    }
    println!(
        "\nMoyenne / mois : revenus {}, dépenses {}, capacité d'épargne {:.0} %",
        fmt_eur(o.avg_income),
        fmt_eur(o.avg_spending),
        o.savings_rate_pct
    );
    println!(
        "Essentiel {:.0} % · Confort {:.0} % des revenus\n",
        o.needs_pct, o.wants_pct
    );
    println!(
        "{:<44} {:>14} {:>12} {:>7}",
        "Catégorie", "Total", "/ mois", "Part"
    );
    for c in &o.categories {
        println!(
            "{:<44} {:>14} {:>12} {:>6.1}%",
            c.label,
            fmt_eur(c.total),
            fmt_eur(c.monthly_average),
            c.share_pct
        );
    }
    if !o.recurring.is_empty() {
        let total: i64 = o.recurring.iter().map(|r| r.monthly_amount).sum();
        println!("\nCharges récurrentes : {} / mois", fmt_eur(total));
        for r in o.recurring.iter().take(20) {
            println!(
                "  {:<30} {:>12}  {}",
                r.merchant,
                fmt_eur(r.monthly_amount),
                r.category.as_deref().unwrap_or("—")
            );
        }
    }
    if o.unclassified > 0 {
        println!(
            "\n⚠ {} opérations non classées ({}).",
            o.unclassified,
            fmt_eur(o.unclassified_amount)
        );
    }
}
