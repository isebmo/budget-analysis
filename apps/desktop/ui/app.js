// Budget Analysis — UI (vanilla JS over Tauri commands).
const T = window.__TAURI__;
const invoke = (cmd, args) => T.core.invoke(cmd, args);
const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];

const state = {
  view: "dashboard",
  months: 12,
  categories: [],
  catById: {},
  txQuery: { search: "", category: "", unclassified: false, month: "" },
  suggestions: {},
  aiText: null,
};

// ---------- helpers ----------
const eurFmt = new Intl.NumberFormat("fr-FR", { style: "currency", currency: "EUR" });
const eur0Fmt = new Intl.NumberFormat("fr-FR", { style: "currency", currency: "EUR", maximumFractionDigits: 0 });
const eur = (c) => eurFmt.format((c || 0) / 100);
const eur0 = (c) => eur0Fmt.format(Math.round((c || 0) / 100));
const pct = (v) => `${Math.round(v)} %`;
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const MONTHS = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
const monthLabel = (ym) => { const [y, m] = ym.split("-"); return `${MONTHS[+m - 1]} ${y.slice(2)}`; };
const catLabel = (id) => (id ? state.catById[id]?.label ?? id : "Non classé");
const shortLabel = (id) => catLabel(id).replace(/\s*\(.*\)\s*/, "");
const css = (v) => getComputedStyle(document.documentElement).getPropertyValue(v).trim();

function toast(msg, err = false) {
  const t = $("#toast");
  t.textContent = msg;
  t.className = "toast" + (err ? " err" : "");
  t.hidden = false;
  clearTimeout(toast.t);
  toast.t = setTimeout(() => (t.hidden = true), err ? 6000 : 3200);
}
async function call(cmd, args) {
  try { return await invoke(cmd, args); }
  catch (e) { toast(String(e), true); throw e; }
}
function catOptions(selected, { empty = "— Choisir —" } = {}) {
  const groups = { needs: "Essentiel", wants: "Confort", savings: "Épargne", income: "Revenus", internal: "Interne" };
  let html = `<option value="">${empty}</option>`;
  for (const [b, name] of Object.entries(groups)) {
    html += `<optgroup label="${name}">`;
    for (const c of state.categories.filter((c) => c.bucket === b && (!c.hidden || c.id === selected)))
      html += `<option value="${c.id}" ${c.id === selected ? "selected" : ""}>${esc(shortLabel(c.id))}</option>`;
    html += `</optgroup>`;
  }
  return html;
}
function setActions(html) { $("#top-actions").innerHTML = html || ""; }
function periodControl() {
  const opts = [[3, "3 mois"], [6, "6 mois"], [12, "12 mois"], [0, "Tout"]];
  return `<div class="seg" id="period">${opts.map(([v, l]) => `<button data-m="${v}" class="${(state.months || 0) === v ? "on" : ""}">${l}</button>`).join("")}</div>`;
}
function bindPeriod() {
  $$("#period button").forEach((b) => b.addEventListener("click", () => { state.months = +b.dataset.m || 0; render(); }));
}
const monthsArg = () => (state.months ? state.months : null);

// ---------- popover menu ----------
function menu(anchor, title, items) {
  document.querySelector(".menu")?.remove();
  const m = document.createElement("div");
  m.className = "menu";
  m.innerHTML = `<div class="menu-title">${esc(title)}</div>` +
    items.map(([label, hint], i) => `<button data-i="${i}"><b>${esc(label)}</b><span>${esc(hint)}</span></button>`).join("");
  document.body.appendChild(m);
  const r = anchor.getBoundingClientRect(), mr = m.getBoundingClientRect();
  m.style.left = Math.max(8, Math.min(r.right - mr.width, innerWidth - mr.width - 8)) + "px";
  m.style.top = (r.bottom + mr.height + 6 > innerHeight ? r.top - mr.height - 6 : r.bottom + 6) + "px";
  const close = () => { m.remove(); document.removeEventListener("mousedown", outside, true); document.removeEventListener("keydown", esc_); };
  const outside = (e) => { if (!m.contains(e.target)) close(); };
  const esc_ = (e) => { if (e.key === "Escape") close(); };
  setTimeout(() => { document.addEventListener("mousedown", outside, true); document.addEventListener("keydown", esc_); });
  $$("button", m).forEach((b) => b.addEventListener("click", () => { close(); items[+b.dataset.i][2](); }));
  $("button", m).focus();
}

// ---------- tooltip ----------
const tip = $("#tooltip");
function showTip(html, ev) {
  tip.innerHTML = html;
  tip.hidden = false;
  const r = tip.getBoundingClientRect();
  let x = ev.clientX + 14, y = ev.clientY + 14;
  if (x + r.width > innerWidth - 8) x = ev.clientX - r.width - 14;
  if (y + r.height > innerHeight - 8) y = ev.clientY - r.height - 14;
  tip.style.left = x + "px"; tip.style.top = y + "px";
}
const hideTip = () => (tip.hidden = true);

// ---------- charts ----------
function niceMax(v) {
  if (v <= 0) return 1;
  const p = Math.pow(10, Math.floor(Math.log10(v)));
  for (const m of [1, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10]) if (m * p >= v) return m * p;
  return 10 * p;
}
function monthlyChart(months) {
  const W = 760, H = 250, L = 56, B = 26, T = 8, R = 6;
  const max = niceMax(Math.max(...months.map((m) => Math.max(m.income, m.spending)), 1));
  const pw = W - L - R, ph = H - T - B;
  const gw = pw / months.length;
  const bw = Math.max(3, Math.min(18, (gw - 10) / 2));
  const y = (v) => T + ph - (Math.max(0, v) / max) * ph;
  let s = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="Revenus et dépenses par mois">`;
  for (let i = 0; i <= 4; i++) {
    const v = (max / 4) * i, yy = y(v);
    s += `<line class="${i ? "gridline" : "baseline"}" x1="${L}" x2="${W - R}" y1="${yy}" y2="${yy}"/>`;
    s += `<text x="${L - 8}" y="${yy + 4}" text-anchor="end">${eur0(v)}</text>`;
  }
  const c1 = css("--series-1"), c2 = css("--series-2");
  const bar = (x, v, c) => {
    const top = y(v), h = T + ph - top;
    if (h <= 0) return "";
    const r = Math.min(4, bw / 2, h);
    return `<path d="M${x},${T + ph} V${top + r} q0,-${r} ${r},-${r} h${bw - 2 * r} q${r},0 ${r},${r} V${T + ph} Z" fill="${c}"/>`;
  };
  months.forEach((m, i) => {
    const cx = L + gw * i + gw / 2;
    s += bar(cx - bw - 1, m.income, c1);
    s += bar(cx + 1, m.spending, c2);
    const every = months.length > 12 ? 2 : 1;
    if (i % every === 0) s += `<text x="${cx}" y="${H - 8}" text-anchor="middle">${monthLabel(m.month)}</text>`;
    s += `<rect class="hit" data-i="${i}" x="${L + gw * i}" y="${T}" width="${gw}" height="${ph}" rx="4"/>`;
  });
  s += `</svg>`;
  return s;
}
function bindMonthlyTips(el, months) {
  const c1 = css("--series-1"), c2 = css("--series-2");
  $$(".hit", el).forEach((r) => {
    const m = months[+r.dataset.i];
    r.addEventListener("mousemove", (ev) => showTip(
      `<b>${monthLabel(m.month)}</b>
       <div class="row"><span><i style="background:${c1}"></i>Revenus</span><span>${eur(m.income)}</span></div>
       <div class="row"><span><i style="background:${c2}"></i>Dépenses</span><span>${eur(m.spending)}</span></div>
       <div class="row"><span>Épargne placée</span><span>${eur(m.savings)}</span></div>
       <div class="row"><span><b style="margin:0">Solde</b></span><b style="margin:0">${eur(m.balance)}</b></div>`, ev));
    r.addEventListener("mouseleave", hideTip);
    r.addEventListener("click", () => { state.txQuery = { ...state.txQuery, month: m.month, category: "", unclassified: false }; go("transactions"); });
  });
}

// ---------- views ----------
const views = {};

views.dashboard = async () => {
  setActions(periodControl());
  bindPeriod();
  const d = await call("dashboard", { months: monthsArg() });
  updateBadge(d.count - d.classified);
  const o = d.overview;
  if (!o) return emptyState();
  const fixed = o.recurring.reduce((a, r) => a + r.monthly_amount, 0);
  const saved = o.avg_income - o.avg_spending;
  const spendCats = o.categories.filter((c) => c.bucket === "needs" || c.bucket === "wants");
  const maxCat = Math.max(...spendCats.map((c) => c.total), 1);
  const savingsPct = Math.max(0, 100 - o.needs_pct - o.wants_pct - o.unclassified_pct);
  $("#view").innerHTML = `
    <div class="stack">
      <div class="grid kpis">
        <div class="card kpi"><div class="label">Revenus / mois</div><div class="value">${eur0(o.avg_income)}</div><div class="hint">moyenne sur ${o.months_count} mois</div></div>
        <div class="card kpi"><div class="label">Dépenses / mois</div><div class="value">${eur0(o.avg_spending)}</div><div class="hint">hors épargne et virements internes</div></div>
        <div class="card kpi"><div class="label">Capacité d'épargne</div><div class="value ${saved >= 0 ? "pos" : ""}">${pct(o.savings_rate_pct)}</div><div class="hint">${eur0(saved)} / mois</div></div>
        <div class="card kpi"><div class="label">Charges fixes</div><div class="value">${eur0(fixed)}</div><div class="hint">${o.recurring.length} prélèvements récurrents / mois</div></div>
        <div class="card kpi"><div class="label">Non classé</div><div class="value">${o.unclassified}</div><div class="hint">${o.unclassified ? `<a href="#classify">classer maintenant →</a>` : "tout est classé"}</div></div>
      </div>
      <div class="grid two">
        <div class="card chart" id="monthly">
          <h2>Revenus et dépenses par mois <button class="btn small ghost" id="tbl-toggle">Voir le tableau</button></h2>
          <div class="legend"><span><i style="background:var(--series-1)"></i>Revenus</span><span><i style="background:var(--series-2)"></i>Dépenses</span></div>
          <div id="monthly-plot">${monthlyChart(o.months)}</div>
          <div id="monthly-table" hidden>${monthlyTable(o.months)}</div>
        </div>
        <div class="card">
          <h2>Train de vie <span class="sub">en % des revenus</span></h2>
          <div class="legend"><span><i style="background:var(--series-1)"></i>Essentiel</span><span><i style="background:var(--series-2)"></i>Confort</span><span><i style="background:var(--series-3)"></i>Reste / épargne</span>${o.unclassified_pct >= 0.5 ? `<span><i style="background:var(--neutral)"></i>Non classé</span>` : ""}</div>
          <div class="stackbar">
            <div style="flex:${Math.max(o.needs_pct, 0.1)};background:var(--series-1)">${pct(o.needs_pct)}</div>
            <div style="flex:${Math.max(o.wants_pct, 0.1)};background:var(--series-2)">${pct(o.wants_pct)}</div>
            ${o.unclassified_pct >= 0.5 ? `<div style="flex:${o.unclassified_pct};background:var(--neutral)">${pct(o.unclassified_pct)}</div>` : ""}
            <div style="flex:${Math.max(savingsPct, 0.1)};background:var(--series-3)">${pct(savingsPct)}</div>
          </div>
          <div class="faint" style="margin-bottom:14px">Repère courant : 50 % essentiel · 30 % confort · 20 % épargne.</div>
          <h2>À retenir</h2>
          ${d.advice.slice(0, 3).map(adviceHtml).join("") || `<div class="muted">Rien à signaler.</div>`}
          <button class="btn small ghost" data-go="analysis" style="padding-left:0">Toute l'analyse →</button>
        </div>
      </div>
      <div class="card">
        <h2>Dépenses par catégorie <span class="sub">${o.from} → ${o.to} · cliquez pour voir les opérations</span></h2>
        <div class="hbars">${spendCats.map((c) => `
          <div class="hbar ${c.category === "non_classe" ? "unc" : ""}" data-cat="${c.category === "non_classe" ? "" : c.category}" data-unc="${c.category === "non_classe"}">
            <div class="name">${esc(shortLabel(c.category === "non_classe" ? null : c.category))}</div>
            <div class="track"><div class="fill" style="width:${(Math.max(c.total, 0) / maxCat) * 100}%"></div></div>
            <div class="amt">${eur0(c.monthly_average)}<span class="faint" style="font-weight:400"> /m</span></div>
            <div class="pct">${c.share_pct.toFixed(1)} %</div>
          </div>`).join("")}
        </div>
      </div>
    </div>`;
  bindMonthlyTips($("#monthly"), o.months);
  $("#tbl-toggle").addEventListener("click", (e) => {
    const t = $("#monthly-table"), p = $("#monthly-plot");
    t.hidden = !t.hidden; p.hidden = !t.hidden ? true : false;
    e.target.textContent = t.hidden ? "Voir le tableau" : "Voir le graphique";
  });
  $$(".hbar").forEach((el) => el.addEventListener("click", () => {
    state.txQuery = { search: "", month: "", category: el.dataset.cat, unclassified: el.dataset.unc === "true" };
    go("transactions");
  }));
  $$("[data-go]").forEach((b) => b.addEventListener("click", () => go(b.dataset.go)));
};

function monthlyTable(months) {
  return `<table><thead><tr><th>Mois</th><th class="num">Revenus</th><th class="num">Dépenses</th><th class="num">Épargne</th><th class="num">Solde</th></tr></thead><tbody>
    ${months.map((m) => `<tr><td>${monthLabel(m.month)}</td><td class="num">${eur(m.income)}</td><td class="num">${eur(m.spending)}</td><td class="num">${eur(m.savings)}</td><td class="num"><b>${eur(m.balance)}</b></td></tr>`).join("")}
  </tbody></table>`;
}
const LVL = { alert: ["!", "Alerte"], warning: ["!", "À surveiller"], tip: ["i", "Conseil"], good: ["✓", "Bien"] };
function adviceHtml(a) {
  const [sym, name] = LVL[a.level];
  return `<div class="advice"><div class="dot lvl-${a.level}" title="${name}">${sym}</div><div><div class="t">${esc(a.title)} <span class="chip">${name}</span></div><div class="d">${esc(a.detail)}</div></div></div>`;
}
function emptyState() {
  setActions("");
  $("#view").innerHTML = `<div class="empty"><h2>Bienvenue 👋</h2>
    <p>Exportez vos opérations depuis Boursorama (Mes comptes → Opérations → Exporter, format CSV),<br/>puis importez le fichier ici ou glissez-le dans la fenêtre.</p>
    <button class="btn primary" id="empty-import">Importer un relevé…</button>
    <p class="faint" style="margin-top:28px">Vos données restent sur cet ordinateur (ou dans le dossier partagé que vous choisissez dans Réglages).</p></div>`;
  $("#empty-import").addEventListener("click", pickAndImport);
}

views.transactions = async () => {
  const q = state.txQuery;
  setActions(`<button class="btn" id="tx-reset">Réinitialiser les filtres</button>`);
  $("#tx-reset").addEventListener("click", () => { state.txQuery = { search: "", category: "", unclassified: false, month: "" }; render(); });
  let from = null, to = null;
  if (q.month) { const [y, m] = q.month.split("-").map(Number); from = `${q.month}-01`; to = `${q.month}-${String(new Date(y, m, 0).getDate()).padStart(2, "0")}`; }
  const txs = await call("transactions", { query: { search: q.search, category: q.category, unclassified: q.unclassified, from, to } });
  const total = txs.reduce((a, t) => a + t.amount, 0);
  $("#view").innerHTML = `
    <div class="filters">
      <input type="search" id="f-search" placeholder="Rechercher un libellé…" value="${esc(q.search)}"/>
      <select id="f-cat">${catOptions(q.category, { empty: "Toutes les catégories" })}</select>
      <input type="month" id="f-month" value="${q.month}"/>
      <label class="check"><input type="checkbox" id="f-unc" ${q.unclassified ? "checked" : ""}/> Non classées</label>
      <span class="faint" style="margin-left:auto">${txs.length} opérations · ${eur(total)}</span>
    </div>
    <div class="card" style="padding:0">
      <div class="table-wrap"><table>
        <thead><tr><th>Date</th><th>Libellé</th><th>Compte</th><th class="num">Montant</th><th>Catégorie</th><th></th></tr></thead>
        <tbody>${txs.map((t) => `
          <tr data-id="${t.id}" data-merchant="${esc(t.merchant)}" data-sign="${t.amount < 0 ? -1 : 1}" data-amount="${t.amount}">
            <td class="date">${t.date}</td>
            <td><div class="lbl selectable" title="${esc(t.label)}">${esc(t.label)}</div><div class="merchant">${esc(t.merchant)}${t.bank_category ? ` · banque : ${esc(t.bank_category)}` : ""}</div></td>
            <td class="faint">${esc(t.account || "")}</td>
            <td class="num ${t.amount > 0 ? "pos" : ""}">${eur(t.amount)}</td>
            <td><select class="${t.category ? "" : "none"}">${catOptions(t.category)}</select>${t.source ? `<span class="src" title="Classée par : ${{ user: "vous", rule: "mot-clé", bank: "catégorie banque", llm: "IA" }[t.source]}">${{ user: "vous", rule: "auto", bank: "banque", llm: "IA" }[t.source]}</span>` : ""}</td>
            <td><button class="btn small ghost always" title="Créer une règle : toujours classer ce marchand ainsi">Toujours</button></td>
          </tr>`).join("") || `<tr><td colspan="6" class="empty">Aucune opération.</td></tr>`}
        </tbody></table></div>
    </div>`;
  let deb;
  $("#f-search").addEventListener("input", (e) => { clearTimeout(deb); deb = setTimeout(() => { state.txQuery.search = e.target.value; render(true); }, 250); });
  $("#f-cat").addEventListener("change", (e) => { state.txQuery.category = e.target.value; render(); });
  $("#f-month").addEventListener("change", (e) => { state.txQuery.month = e.target.value; render(); });
  $("#f-unc").addEventListener("change", (e) => { state.txQuery.unclassified = e.target.checked; render(); });
  $$("tbody tr[data-id]").forEach((tr) => {
    const sel = $("select", tr);
    sel.addEventListener("change", async () => {
      await call("set_category", { ids: [tr.dataset.id], category: sel.value || null });
      sel.classList.toggle("none", !sel.value);
      toast(sel.value ? `Classée en « ${shortLabel(sel.value)} »` : "Classement retiré");
      refreshBadge();
    });
    $(".always", tr).addEventListener("click", (ev) => {
      if (!sel.value) return toast("Choisissez d'abord une catégorie.", true);
      const amount = +tr.dataset.amount, cat = sel.value, m = tr.dataset.merchant;
      const addRule = async (withAmount) => {
        const n = await call("add_rule", { pattern: m, category: cat, sign: +tr.dataset.sign, amount: withAmount ? amount : null });
        toast(`Règle « ${m}${withAmount ? ` · ${eur(amount)}` : ""} » → ${shortLabel(cat)} : ${n} opération(s) reclassée(s)`);
        render(true);
      };
      menu(ev.currentTarget, `Toujours classer en « ${shortLabel(cat)} »…`, [
        [`${m} de ${eur(amount)} uniquement`, "Même libellé et même montant", () => addRule(true)],
        [`Tout ${m}`, "Même libellé, quel que soit le montant", () => addRule(false)],
      ]);
    });
  });
  if (state.focusSearch) { const f = $("#f-search"); f.focus(); f.setSelectionRange(f.value.length, f.value.length); state.focusSearch = false; }
};

views.classify = async () => {
  setActions(`<button class="btn" id="ai-suggest">Suggestions IA</button><button class="btn primary" id="ai-accept" ${Object.keys(state.suggestions).length ? "" : "disabled"}>Accepter les suggestions</button>`);
  const [groups, d] = await Promise.all([call("unclassified_groups"), call("dashboard", { months: null })]);
  updateBadge(d.count - d.classified);
  const rec = groups.filter((g) => g.recurring), one = groups.filter((g) => !g.recurring);
  const ratio = d.count ? (d.classified / d.count) * 100 : 100;
  const card = (g) => {
    const sug = state.suggestions[g.merchant];
    return `<div class="group" data-m="${esc(g.merchant)}" data-s="${g.sign}">
      <div>
        <div class="m">${esc(g.merchant || "(sans libellé)")}${g.recurring ? `<span class="chip rec">récurrent</span>` : ""}${sug ? `<span class="chip ai">IA : ${esc(shortLabel(sug))}</span>` : ""}</div>
        <div class="meta">${g.count} opération(s) · ${g.months} mois · total <b class="${g.sign > 0 ? "pos" : ""}">${eur(g.total)}</b> · moy. ${eur(g.average)}${g.bank_category ? ` · banque : ${esc(g.bank_category)}` : ""}${g.accounts.length ? ` · ${esc(g.accounts.join(", "))}` : ""}</div>
        ${g.examples.map((e) => `<div class="ex">${esc(e)}</div>`).join("")}
      </div>
      <div class="act">
        <select>${catOptions(sug)}</select>
        <button class="btn primary small ok">Classer</button>
      </div></div>`;
  };
  $("#view").innerHTML = groups.length ? `
    <div class="stack">
      <div class="card"><div class="row" style="justify-content:space-between"><div><b>${d.classified}</b> / ${d.count} opérations classées · <span class="muted">${groups.length} marchands restants</span></div>
        <span class="faint">Chaque choix devient une règle : les prochains imports seront classés tout seuls.</span></div>
        <div class="progress"><div style="width:${ratio}%"></div></div></div>
      ${rec.length ? `<div class="card"><h2>Dépenses et revenus récurrents <span class="sub">${rec.length} marchands, vus sur plusieurs mois</span></h2>${rec.map(card).join("")}</div>` : ""}
      ${one.length ? `<div class="card"><h2>Opérations ponctuelles <span class="sub">${one.length} marchands</span></h2>${one.map(card).join("")}</div>` : ""}
    </div>` : `<div class="empty"><h2>Tout est classé 🎉</h2><p>Les prochains imports seront classés automatiquement grâce à vos règles.</p></div>`;

  $$(".group").forEach((el) => {
    const go = async () => {
      const cat = $("select", el).value;
      if (!cat) return toast("Choisissez une catégorie.", true);
      const n = await call("classify_merchant", { merchant: el.dataset.m, sign: +el.dataset.s, category: cat, remember: true });
      delete state.suggestions[el.dataset.m];
      el.classList.add("done");
      setTimeout(() => el.remove(), 260);
      toast(`${n} opération(s) → ${shortLabel(cat)}`);
      refreshBadge();
    };
    $(".ok", el).addEventListener("click", go);
    $("select", el).addEventListener("keydown", (e) => { if (e.key === "Enter") go(); });
  });
  $("#ai-suggest").addEventListener("click", async (e) => {
    const b = e.target; b.disabled = true; b.innerHTML = `<span class="spinner"></span>L'IA réfléchit…`;
    try { state.suggestions = await call("ai_suggest"); toast(`${Object.keys(state.suggestions).length} suggestions reçues`); render(true); }
    catch { b.disabled = false; b.textContent = "Suggestions IA"; }
  });
  $("#ai-accept").addEventListener("click", async () => {
    let n = 0;
    for (const el of $$(".group")) {
      const cat = state.suggestions[el.dataset.m];
      if (cat && $("select", el).value === cat) n += await call("classify_merchant", { merchant: el.dataset.m, sign: +el.dataset.s, category: cat, remember: true });
    }
    state.suggestions = {};
    toast(`${n} opération(s) classées selon les suggestions`);
    render();
  });
};

views.analysis = async () => {
  setActions(periodControl() + `<button class="btn" id="save-report">Enregistrer le rapport</button>`);
  bindPeriod();
  const [d, llm] = await Promise.all([call("dashboard", { months: monthsArg() }), call("llm_status")]);
  const o = d.overview;
  if (!o) return emptyState();
  const prov = llm.selected || llm.available[0];
  const fixed = o.recurring.reduce((a, r) => a + r.monthly_amount, 0);
  $("#view").innerHTML = `
    <div class="grid two">
      <div class="stack">
        <div class="card"><h2>Recommandations</h2>${d.advice.map(adviceHtml).join("")}</div>
        <div class="card"><h2>Analyse rédigée par l'IA <span class="sub">${prov ? `via ${esc(prov)} · seuls des totaux sont envoyés` : "aucun fournisseur configuré"}</span></h2>
          <div id="ai-out">${state.aiText ? `<div class="md">${markdown(state.aiText)}</div>` : `<p class="muted">Une lecture personnalisée de votre train de vie, à partir des chiffres agrégés et du profil du foyer.</p>`}</div>
          <button class="btn primary" id="ai-run" ${prov ? "" : "disabled"}>${state.aiText ? "Régénérer" : "Rédiger l'analyse"}</button>
          ${prov ? "" : `<button class="btn ghost" data-go="settings">Configurer l'IA →</button>`}
        </div>
      </div>
      <div class="stack">
        <div class="card"><h2>Charges récurrentes <span class="sub">${eur0(fixed)} / mois · ${eur0(fixed * 12)} / an</span></h2>
          <table><thead><tr><th>Marchand</th><th>Catégorie</th><th class="num">/ mois</th></tr></thead><tbody>
          ${o.recurring.map((r) => `<tr><td>${esc(r.merchant)}</td><td class="faint">${esc(shortLabel(r.category))}</td><td class="num">${eur(r.monthly_amount)}</td></tr>`).join("") || `<tr><td colspan="3" class="faint">Aucune charge récurrente détectée.</td></tr>`}
          </tbody></table></div>
        <div class="card"><h2>Principaux marchands <span class="sub">dépenses cumulées</span></h2>
          <table><tbody>${o.top_merchants.map(([m, v]) => `<tr><td>${esc(m)}</td><td class="num">${eur0(v)}</td></tr>`).join("")}</tbody></table></div>
        ${d.household ? `<div class="card"><h2>Foyer</h2><div class="muted">${d.household.adults} adulte(s), ${d.household.children_ages.length} enfant(s) · ${d.consumption_units.toFixed(1)} unités de consommation<br/>Dépense par unité : <b>${eur0(o.avg_spending / d.consumption_units)}</b> / mois</div></div>` : ""}
      </div>
    </div>`;
  $$("[data-go]").forEach((b) => b.addEventListener("click", () => go(b.dataset.go)));
  $("#ai-run")?.addEventListener("click", async (e) => {
    const b = e.target; b.disabled = true; b.innerHTML = `<span class="spinner"></span>Rédaction en cours…`;
    try { state.aiText = await call("ai_report", { months: monthsArg() }); render(true); }
    catch { b.disabled = false; b.textContent = "Rédiger l'analyse"; }
  });
  $("#save-report").addEventListener("click", async () => {
    const p = await call("write_report", { months: monthsArg(), aiText: state.aiText });
    toast("Rapport enregistré dans le dossier de données");
    T.opener.revealItemInDir(p).catch(() => {});
  });
};

views.household = async () => {
  setActions("");
  const d = await call("dashboard", { months: null });
  const h = d.household || { adults: 2, children_ages: [] };
  const v = (x) => (x === null || x === undefined ? "" : esc(x));
  $("#view").innerHTML = `
    <div class="card"><h2>Profil du foyer <span class="sub">partagé avec les autres appareils du dossier de données</span></h2>
    <form class="form" id="hh">
      <label>Adultes (14 ans et +)</label><input type="number" min="1" max="9" name="adults" value="${v(h.adults)}"/>
      <label>Âges des enfants</label><input type="text" name="children" placeholder="ex. 4, 9, 15" value="${v(h.children_ages.join(", "))}"/>
      <div class="help">Sert au calcul des unités de consommation (échelle OCDE / INSEE) pour comparer des foyers de tailles différentes.</div>
      <label>Revenu net mensuel du foyer</label><input type="number" step="10" name="monthly_income" placeholder="€ / mois, toutes sources" value="${v(h.monthly_income)}"/>
      <div class="help">Utile si tous les revenus n'arrivent pas sur les comptes importés.</div>
      <label>Logement</label><select name="housing">${[["", "—"], ["locataire", "Locataire"], ["accedant", "Propriétaire avec crédit"], ["proprietaire", "Propriétaire sans crédit"], ["heberge", "Hébergé"]].map(([k, l]) => `<option value="${k}" ${h.housing === k ? "selected" : ""}>${l}</option>`).join("")}</select>
      <label>Loyer ou mensualité</label><input type="number" step="10" name="housing_cost" placeholder="€ / mois" value="${v(h.housing_cost)}"/>
      <label>Ville</label><input type="text" name="city" value="${v(h.city)}"/>
      <label>Objectif d'épargne</label><input type="number" step="1" name="savings_target_pct" placeholder="% des revenus (15 par défaut)" value="${v(h.savings_target_pct)}"/>
      <label>Projets et priorités</label><textarea name="goals" placeholder="ex. apport pour un achat immobilier dans 3 ans, voyage l'été prochain…">${v(h.goals)}</textarea>
      <span></span><div class="row"><button class="btn primary" type="submit">Enregistrer</button><span class="faint" id="uc">${d.consumption_units ? `${d.consumption_units.toFixed(1)} unités de consommation` : ""}</span></div>
    </form></div>`;
  $("#hh").addEventListener("submit", async (e) => {
    e.preventDefault();
    const f = new FormData(e.target);
    const num = (k) => (f.get(k) === "" ? null : Number(f.get(k)));
    const str = (k) => (String(f.get(k) || "").trim() || null);
    const household = {
      adults: num("adults") || 1,
      children_ages: String(f.get("children") || "").split(/[,; ]+/).filter(Boolean).map(Number).filter((n) => !isNaN(n)),
      monthly_income: num("monthly_income"), housing: str("housing"), housing_cost: num("housing_cost"),
      city: str("city"), savings_target_pct: num("savings_target_pct"), goals: str("goals"),
    };
    const uc = await call("household_set", { household });
    $("#uc").textContent = `${uc.toFixed(1)} unités de consommation`;
    toast("Foyer enregistré");
  });
};

views.settings = async () => {
  setActions("");
  await loadCategories();
  const [v, llm, rules, usage] = await Promise.all([call("vault_status"), call("llm_status"), call("rules"), call("categories_usage")]);
  const BUCKETS = [["needs", "Essentiel"], ["wants", "Confort"], ["savings", "Épargne"], ["income", "Revenus"], ["internal", "Interne (exclu)"]];
  const bucketSel = (cur, attr = 'class="cat-bucket"') => `<select ${attr}>${BUCKETS.map(([k, l]) => `<option value="${k}" ${k === cur ? "selected" : ""}>${l}</option>`).join("")}</select>`;
  const names = { gemini: ["Google Gemini", "variable GEMINI_API_KEY"], openrouter: ["OpenRouter", "variable OPENROUTER_API_KEY"], claude: ["Claude Code", "CLI « claude » installée"], codex: ["Codex", "CLI « codex » installée"] };
  $("#view").innerHTML = `
    <div class="stack">
      <div class="card"><h2>Dossier de données</h2>
        <p class="muted" style="margin-top:0">Pour retrouver les mêmes données sur plusieurs ordinateurs, placez ce dossier dans un espace synchronisé (iCloud Drive, Google Drive, Dropbox, Syncthing…) et choisissez le même dossier sur chaque machine. Chaque ordinateur écrit dans son propre journal : pas de conflit de synchronisation.</p>
        <div class="path">${esc(v.vault)}</div>
        <div class="row" style="margin-top:10px">
          <button class="btn primary" id="vault-pick">Choisir un dossier…</button>
          <label class="check"><input type="checkbox" id="vault-migrate" checked/> y copier les données de cet ordinateur</label>
          <button class="btn ghost" id="vault-open">Ouvrir dans le Finder</button>
        </div>
        <table style="margin-top:12px"><thead><tr><th>Appareil</th><th class="num">Journal</th></tr></thead><tbody>
          ${v.devices.map(([id, size]) => `<tr><td>${esc(id)}${id === v.device_id ? ` <span class="chip ai">cet ordinateur · ${esc(v.device_name)}</span>` : ""}</td><td class="num faint">${(size / 1024).toFixed(0)} Ko</td></tr>`).join("")}
        </tbody></table>
        <p class="faint">Le dossier contient vos opérations en clair : ne le partagez qu'avec des personnes de confiance.</p>
      </div>
      <div class="card"><h2>Intelligence artificielle <span class="sub">optionnelle</span></h2>
        ${llm.providers.map((p) => `<label class="prov"><input type="radio" name="prov" value="${p}" ${llm.selected === p ? "checked" : ""} ${llm.available.includes(p) ? "" : "disabled"}/><b>${names[p][0]}</b><span class="faint">${names[p][1]}</span><span class="state ${llm.available.includes(p) ? "pos" : "faint"}">${llm.available.includes(p) ? "disponible" : "non disponible"}</span></label>`).join("")}
        <label class="prov"><input type="radio" name="prov" value="" ${llm.selected ? "" : "checked"}/><b>Automatique</b><span class="faint">le premier disponible</span></label>
        <div class="row" style="margin-top:10px"><input type="text" id="llm-model" placeholder="Modèle (optionnel, ex. gemini-2.5-pro)" value="${esc(llm.model || "")}" style="width:320px"/><button class="btn primary" id="llm-save">Enregistrer</button></div>
        <p class="faint">Ce qui est envoyé : nom du marchand, montants moyens, nombre d'opérations ; pour l'analyse, uniquement des totaux et le profil du foyer. Jamais de numéro de compte ni de libellé complet. Les clés API restent sur cet ordinateur.</p>
      </div>
      <div class="card"><h2>Catégories <span class="sub">partagées avec les autres appareils du dossier de données</span></h2>
        <p class="muted" style="margin-top:0">Le type décide où la catégorie compte dans l'analyse du train de vie : essentiel, confort, épargne, revenus, ou interne (ignorée, pour les virements entre vos comptes).</p>
        <table class="cats"><thead><tr><th>Nom</th><th>Type</th><th class="num">Opérations</th><th></th></tr></thead><tbody>
          ${state.categories.map((c) => `<tr data-id="${c.id}" class="${c.hidden ? "faint" : ""}">
            <td><div class="row" style="flex-wrap:nowrap"><input type="text" class="cat-label" value="${esc(c.label)}"/>${c.builtin ? "" : `<span class="chip ai">perso</span>`}${c.hidden ? `<span class="chip">masquée</span>` : ""}</div></td>
            <td>${bucketSel(c.bucket)}</td>
            <td class="num faint">${usage[c.id] || 0}</td>
            <td class="num cat-act">${c.builtin
              ? `<button class="btn small ghost cat-hide">${c.hidden ? "Afficher" : "Masquer"}</button>`
              : `<button class="btn small ghost cat-del">Supprimer…</button>`}</td>
          </tr>`).join("")}
        </tbody></table>
        <form class="row" id="cat-add" style="margin-top:12px">
          <input type="text" name="label" placeholder="Nouvelle catégorie, ex. Animaux" style="width:280px" required/>
          ${bucketSel("wants", 'name="bucket"')}
          <button class="btn primary" type="submit">Ajouter</button>
        </form>
      </div>
      <div class="card"><h2>Règles de classement <span class="sub">${rules.length} règle(s) apprises</span></h2>
        ${rules.length ? `<table><thead><tr><th>Le libellé contient</th><th>Montant</th><th>Catégorie</th><th>S'applique aux</th><th></th></tr></thead><tbody>
          ${rules.map((r) => `<tr><td>${esc(r.pattern)}</td><td class="${r.amount ? "" : "faint"}">${r.amount ? eur(r.amount) : "tous"}</td><td>${esc(shortLabel(r.category))}</td><td class="faint">${{ "-1": "dépenses", "1": "revenus", "0": "tout" }[r.sign]}</td><td class="num"><button class="btn small ghost del" data-p="${esc(r.pattern)}" data-s="${r.sign}" data-a="${r.amount}">Supprimer…</button></td></tr>`).join("")}
        </tbody></table>` : `<p class="muted">Les règles se créent quand vous classez un marchand dans « À classer » ou avec « Toujours » dans Opérations.</p>`}
      </div>
    </div>`;
  const catChanged = async (msg) => { await loadCategories(); toast(msg); };
  $$("table.cats tr[data-id]").forEach((tr) => {
    const id = tr.dataset.id, c = state.catById[id];
    const label = $(".cat-label", tr);
    label.addEventListener("blur", async () => {
      const v = label.value.trim();
      if (v && v !== c.label) { await call("category_update", { id, label: v }); catChanged("Catégorie renommée"); }
    });
    label.addEventListener("keydown", (e) => { if (e.key === "Enter") label.blur(); });
    $(".cat-bucket", tr).addEventListener("change", async (e) => { await call("category_update", { id, bucket: e.target.value }); catChanged("Type modifié : l'analyse en tient compte"); });
    const hideBtn = $(".cat-hide", tr);
    if (hideBtn) hideBtn.addEventListener("click", async () => { await call("category_update", { id, hidden: !c.hidden }); await loadCategories(); render(true); });
    const delBtn = $(".cat-del", tr);
    if (delBtn) delBtn.addEventListener("click", () => {
      const cell = $(".cat-act", tr);
      cell.innerHTML = `<div class="row" style="justify-content:flex-end"><span class="faint">Déplacer ses opérations vers</span><select class="cat-target">${catOptions("", { empty: "— Choisir —" })}</select><button class="btn small primary cat-ok">Supprimer</button><button class="btn small ghost cat-cancel">Annuler</button></div>`;
      const self = $(`.cat-target option[value="${id}"]`, cell);
      if (self) self.disabled = true;
      $(".cat-cancel", cell).addEventListener("click", () => render(true));
      $(".cat-ok", cell).addEventListener("click", async () => {
        const target = $(".cat-target", cell).value;
        if (!target) return toast("Choisissez où déplacer ses opérations.", true);
        const n = await call("category_delete", { id, target });
        await loadCategories();
        toast(`Catégorie supprimée · ${n} opération(s) déplacée(s) vers « ${shortLabel(target)} »`);
        render(true);
      });
    });
  });
  $("#cat-add").addEventListener("submit", async (e) => {
    e.preventDefault();
    const f = new FormData(e.target);
    await call("category_add", { label: String(f.get("label")).trim(), bucket: f.get("bucket") });
    await loadCategories();
    toast("Catégorie ajoutée");
    render(true);
  });
  $("#vault-pick").addEventListener("click", async () => {
    const dir = await T.dialog.open({ directory: true, title: "Dossier de données partagé" });
    if (!dir) return;
    await call("vault_use", { dir, migrate: $("#vault-migrate").checked });
    toast("Dossier de données changé");
    render();
  });
  $("#vault-open").addEventListener("click", () => T.opener.openPath(v.vault).catch((e) => toast(String(e), true)));
  $("#llm-save").addEventListener("click", async () => {
    const provider = $("input[name=prov]:checked")?.value || null;
    await call("llm_use", { provider, model: $("#llm-model").value.trim() || null });
    toast("Préférences IA enregistrées");
  });
  $$(".del").forEach((b) => b.addEventListener("click", (ev) => {
    const del = async (revert) => {
      const n = await call("delete_rule", { pattern: b.dataset.p, sign: +b.dataset.s, amount: +b.dataset.a || null, revert });
      toast(revert ? `Règle supprimée · ${n} opération(s) déclassée(s) puis reclassée(s) automatiquement` : "Règle supprimée (les opérations déjà classées le restent)");
      refreshBadge();
      render(true);
    };
    menu(ev.currentTarget, "Supprimer la règle", [
      ["Supprimer et annuler son classement", "Les opérations qu'elle a classées repassent en automatique ou « À classer »", () => del(true)],
      ["Supprimer seulement", "Les opérations déjà classées le restent", () => del(false)],
    ]);
  }));
};

// ---------- markdown (subset) ----------
function markdown(src) {
  const lines = esc(src).split("\n");
  let html = "", list = null, table = [];
  const inline = (s) => s.replace(/\*\*(.+?)\*\*/g, "<b>$1</b>").replace(/\*(.+?)\*/g, "<i>$1</i>").replace(/`(.+?)`/g, "<code>$1</code>");
  const flushList = () => { if (list) { html += `</${list}>`; list = null; } };
  const flushTable = () => {
    if (!table.length) return;
    const rows = table.filter((r) => !/^\|?\s*:?-{2,}/.test(r)).map((r) => r.replace(/^\||\|$/g, "").split("|").map((c) => inline(c.trim())));
    html += `<table><thead><tr>${rows[0].map((c) => `<th>${c}</th>`).join("")}</tr></thead><tbody>${rows.slice(1).map((r) => `<tr>${r.map((c) => `<td>${c}</td>`).join("")}</tr>`).join("")}</tbody></table>`;
    table = [];
  };
  for (const raw of lines) {
    const l = raw.trimEnd();
    if (/^\s*\|/.test(l)) { flushList(); table.push(l.trim()); continue; } else flushTable();
    let m;
    if ((m = l.match(/^(#{1,4})\s+(.*)/))) { flushList(); html += `<h3>${inline(m[2])}</h3>`; }
    else if ((m = l.match(/^\s*[-*]\s+(.*)/))) { if (list !== "ul") { flushList(); html += "<ul>"; list = "ul"; } html += `<li>${inline(m[1])}</li>`; }
    else if ((m = l.match(/^\s*\d+[.)]\s+(.*)/))) { if (list !== "ol") { flushList(); html += "<ol>"; list = "ol"; } html += `<li>${inline(m[1])}</li>`; }
    else if (!l.trim()) flushList();
    else { flushList(); html += `<p>${inline(l)}</p>`; }
  }
  flushList(); flushTable();
  return html;
}

// ---------- import ----------
async function importPaths(paths) {
  const csv = paths.filter((p) => /\.csv$/i.test(p));
  if (!csv.length) return toast("Seuls les fichiers CSV sont acceptés.", true);
  const r = await call("import_files", { paths: csv });
  const added = r.files.reduce((a, f) => a + f.added, 0), read = r.files.reduce((a, f) => a + f.read, 0);
  toast(`${read} opérations lues, ${added} nouvelles · ${r.auto.remaining} à classer`);
  await refreshBadge();
  if (r.auto.remaining > 0 && added > 0) go("classify"); else render();
}
async function pickAndImport() {
  const sel = await T.dialog.open({ multiple: true, title: "Exports CSV Boursorama", filters: [{ name: "CSV", extensions: ["csv"] }] });
  if (!sel) return;
  importPaths(Array.isArray(sel) ? sel : [sel]);
}

// ---------- chat ----------
const STEP_LABELS = {
  budget_summary: "lecture du budget", spending_by_month: "calcul par mois", recommendations: "recommandations",
  list_transactions: "recherche d'opérations", list_categories: "catégories", add_category: "création de catégorie",
  unclassified_merchants: "opérations à classer", classify_merchant: "classement", set_transaction_category: "classement",
  add_rule: "nouvelle règle", delete_rule: "suppression de règle", list_rules: "règles", auto_classify: "classement automatique",
  import_boursorama: "import", get_household: "profil du foyer", set_household: "mise à jour du foyer",
  write_report: "rapport", show: "affichage",
};
const SUGGESTIONS = [
  "Où part mon argent ?",
  "Combien je dépense en restaurants par mois ?",
  "Classe les dépenses récurrentes qui restent",
  "Comment épargner 200 € de plus par mois ?",
];
const chat = { messages: [], pending: false };
function chatOpen(open = true) {
  const wasOpen = !$("#chat-panel").hidden;
  $("#chat-panel").hidden = !open;
  if (open) { renderChat(); if (!wasOpen) updateChatProvider(); }
}
function renderChat() {
  const box = $("#chat-msgs");
  if (!chat.messages.length && !chat.pending) {
    box.innerHTML = `<div class="faint">Posez une question sur vos dépenses, ou demandez une action : classer, créer une règle ou une catégorie, mettre à jour le foyer… L'assistant utilise le fournisseur IA choisi dans les réglages et ne voit que ce que ses outils lui renvoient.</div>
      <div class="chat-sugg">${SUGGESTIONS.map((q) => `<button type="button">${esc(q)}</button>`).join("")}</div>`;
    $$(".chat-sugg button", box).forEach((b) => b.addEventListener("click", () => sendChat(b.textContent)));
    return;
  }
  box.innerHTML = chat.messages.map((m) => {
    if (m.role === "user") return `<div class="msg user">${esc(m.content)}</div>`;
    const steps = m.steps?.length
      ? `<div class="steps">${m.steps.map((s) => `<span class="${s.ok ? "" : "ko"}">${s.ok ? "✓" : "✕"} ${esc(STEP_LABELS[s.tool] || s.tool)}</span>`).join("")}</div>` : "";
    return `<div class="msg bot ${m.error ? "err" : ""}">${steps}${m.error ? esc(m.content) : markdown(m.content)}</div>`;
  }).join("") + (chat.pending ? `<div class="msg bot pending">Réflexion</div>` : "");
  box.scrollTop = box.scrollHeight;
}
async function sendChat(text) {
  text = text.trim();
  if (!text || chat.pending) return;
  chat.messages.push({ role: "user", content: text });
  chat.pending = true;
  $("#chat-input").value = "";
  autosize();
  $("#chat-send").disabled = true;
  chatOpen();
  try {
    const history = chat.messages.filter((m) => !m.error).map(({ role, content }) => ({ role, content }));
    const r = await invoke("chat", { messages: history });
    chat.messages.push({ role: "assistant", content: r.reply || "(pas de réponse)", steps: r.steps });
    if (r.changed) { await loadCategories(); refreshBadge(); }
    if (r.show?.view && views[r.show.view]) {
      if (r.show.view === "transactions")
        state.txQuery = { search: r.show.search || "", category: r.show.category || "", unclassified: !!r.show.unclassified, month: r.show.month || "" };
      go(r.show.view);
    } else if (r.changed) render(true);
  } catch (e) {
    chat.messages.push({ role: "assistant", content: String(e), error: true });
  } finally {
    chat.pending = false;
    $("#chat-send").disabled = false;
    renderChat();
    $("#chat-input").focus();
  }
}
function autosize() {
  const t = $("#chat-input");
  t.style.height = "auto";
  t.style.height = Math.min(t.scrollHeight, 140) + "px";
}
function initChat() {
  const input = $("#chat-input");
  $("#chat-form").addEventListener("submit", (e) => { e.preventDefault(); sendChat(input.value); });
  input.addEventListener("input", autosize);
  input.addEventListener("focus", () => chatOpen());
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); sendChat(input.value); }
    if (e.key === "Escape") { chatOpen(false); input.blur(); }
  });
  $("#chat-close").addEventListener("click", () => chatOpen(false));
  $("#chat-clear").addEventListener("click", () => { if (!chat.pending) { chat.messages = []; renderChat(); input.focus(); } });
  document.addEventListener("keydown", (e) => {
    if (e.metaKey && e.key === "k") { e.preventDefault(); input.focus(); }
    if (e.key === "Escape" && !$("#chat-panel").hidden && !document.querySelector(".menu")) chatOpen(false);
  });
  // Close when clicking in the page, outside the chat.
  $("#view").addEventListener("mousedown", () => { if (!chat.pending) chatOpen(false); });
}
async function updateChatProvider() {
  const l = await invoke("llm_status").catch(() => null);
  const name = l?.selected || l?.available?.[0];
  $("#chat-provider").textContent = name ? `· ${name}${l.selected ? "" : " (auto)"}` : "· aucun fournisseur IA : voir Réglages";
}

// ---------- shell ----------
const TITLES = { dashboard: "Tableau de bord", transactions: "Opérations", classify: "À classer", analysis: "Analyse & conseils", household: "Foyer", settings: "Réglages" };
function updateBadge(n) { const b = $("#badge-classify"); b.hidden = !n; b.textContent = n; }
async function refreshBadge() { const d = await invoke("dashboard", { months: null }).catch(() => null); if (d) updateBadge(d.count - d.classified); }
function go(view) { if (location.hash !== "#" + view) location.hash = view; else render(); }
let renderSeq = 0;
async function render(keepFocus = false) {
  const seq = ++renderSeq;
  state.view = (location.hash || "#dashboard").slice(1);
  if (!views[state.view]) state.view = "dashboard";
  $$("nav a").forEach((a) => a.classList.toggle("active", a.dataset.view === state.view));
  $("#view-title").textContent = TITLES[state.view];
  if (keepFocus && state.view === "transactions" && document.activeElement?.id === "f-search") state.focusSearch = true;
  hideTip();
  try { await views[state.view](); } catch (e) { if (seq === renderSeq) console.error(e); }
}
async function updateSync() {
  const v = await invoke("vault_status").catch(() => null);
  if (v) $("#sync-status").innerHTML = `${v.devices.length > 1 ? `Partagé · ${v.devices.length} appareils` : "Données locales"}<br/>${esc(v.vault.replace(/^\/Users\/[^/]+/, "~"))}`;
}

async function loadCategories() {
  state.categories = await invoke("categories_list");
  state.catById = Object.fromEntries(state.categories.map((c) => [c.id, c]));
}

async function init() {
  await loadCategories();
  window.addEventListener("hashchange", () => render());
  $("#btn-import").addEventListener("click", pickAndImport);
  const dz = $("#dropzone");
  T.event.listen("tauri://drag-enter", () => (dz.hidden = false));
  T.event.listen("tauri://drag-leave", () => (dz.hidden = true));
  T.event.listen("tauri://drag-drop", (e) => { dz.hidden = true; importPaths(e.payload.paths || []); });
  document.addEventListener("keydown", (e) => {
    if (e.metaKey && e.key === "o") { e.preventDefault(); pickAndImport(); }
    if (e.metaKey && /^[1-6]$/.test(e.key)) { e.preventDefault(); go(Object.keys(TITLES)[+e.key - 1]); }
  });
  // Pick up changes made on other computers through the shared folder.
  setInterval(async () => {
    const changed = await invoke("sync").catch(() => false);
    if (changed) { await loadCategories(); toast("Mis à jour depuis un autre appareil"); render(true); refreshBadge(); updateSync(); }
  }, 15000);
  initChat();
  updateSync();
  render();
}
init();
