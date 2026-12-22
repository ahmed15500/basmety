//! بصمتي (Basmety) — Rust rebuild, Phase 4 (final): portal sync +
//! requests (الطلبات) + salary (المرتب) + Excel export + charts
//! + Kotlin data migration.
//! Arabic RTL Dioxus UI (WebView); all logic in `basmety::{core,erp,store}`.
//! The Kotlin shell (shell/BasmetyShell.kt) only hosts the portal WebView,
//! alarms/notifications, permissions and HTTP fetch/download, exchanging
//! JSON files in files/bridge/ with this UI (see README bridge design).

#[cfg(target_os = "android")]
use basmety::core::*;
#[cfg(target_os = "android")]
use basmety::erp::*;
#[cfg(target_os = "android")]
use basmety::json::Value;
#[cfg(target_os = "android")]
use basmety::charts::*;
#[cfg(target_os = "android")]
use basmety::migrate::{run_migration_once, MigrationReport};
#[cfg(target_os = "android")]
use basmety::requests::*;
#[cfg(target_os = "android")]
use basmety::salary::*;
#[cfg(target_os = "android")]
#[cfg(target_os = "android")]
use basmety::features::{
    monthly_summary, next_monthly_summary_epoch, permission_counter, plan_forgotten_checkout,
    previous_period, widget_payload,
};
#[cfg(target_os = "android")]
use basmety::pdf::{build_month_pdf, pdf_filename};
#[cfg(target_os = "android")]
use basmety::xlsx::{build_export, export_filename};
#[cfg(target_os = "android")]
use basmety::store::{parse_holiday_page, AppState, DiagEntry, Holiday, Store as AppStore};
#[cfg(target_os = "android")]
use dioxus::prelude::*;
#[cfg(target_os = "android")]
use std::collections::{BTreeMap, BTreeSet};
#[cfg(target_os = "android")]
use std::sync::atomic::{AtomicI64, Ordering};

// Logo embedded as base64 (no asset! macro: it embeds the absolute
// build-machine source path in the binary).
#[cfg(target_os = "android")]
const LOGO_B64: &str = include_str!("../assets/logo.b64.txt");

// IBM Plex Sans Arabic (arabic+latin subsets, 400/500/600/700) embedded
// as base64 woff2 @font-face rules — offline, no network fetch.
#[cfg(target_os = "android")]
const FONT_CSS: &str = include_str!("../assets/font.css.txt");

#[cfg(target_os = "android")]
const CSS: &str = r#"/* Basmety design system v2.5 — ChatGPT critique round (20 Dec 2026).
   Calm institutional modern: ~75% neutral / 20% primary / 5% semantic.
   Gradient only in logo + home hero. Shadow: 0 2px 8px rgba(23,21,43,.04)
   + 1px border. Spacing 4/8/12/16/20/24/32. Radii card 20 / small 14 /
   button 12. Type: IBM Plex Sans Arabic (embedded), tabular numbers. */
* { box-sizing: border-box; margin: 0; padding: 0; -webkit-tap-highlight-color: transparent; }
html, body { height: 100%; }
body {
  font-family: "IBM Plex Sans Arabic", system-ui, "Segoe UI", Tahoma, Arial, sans-serif;
  direction: rtl; font-size: 16px; line-height: 1.55;
  font-variant-numeric: tabular-nums;
}
.num, .ltr { direction: ltr; unicode-bidi: isolate; font-variant-numeric: tabular-nums; }

/* ---------- themes: primary/dark/light per theme, neutrals shared ---------- */
.app {
  --primary: #6D28D9; --primary-dark: #4C1D95; --primary-light: #F1EBFC;
  --bg: #F7F8FC; --card: #FFFFFF; --border: #E5E7EF;
  --text: #17152B; --muted: #5B6B82; --faint: #475569;
  --shadow: 0 2px 8px rgba(23,21,43,.04);
  --accent: var(--primary); --accent-soft: var(--primary-light);
  --btn: var(--primary); --on-btn: #fff;
  --hero: linear-gradient(150deg, var(--primary-dark) 0%, var(--primary) 100%);
  --hero-text: #ffffff; --hero-muted: rgba(255,255,255,.78);
  --ring: #FFFFFF; --ring-track: rgba(255,255,255,.28);
  --nav-bg: #FFFFFF; --nav-sel: var(--primary); --nav-unsel: #475569;
  --input-bg: #FFFFFF; --input-border: #64748B;
  --ok: #166534; --ok-bg: #E7F6EC;
  --warn: #92400E; --warn-bg: #FBF0DC;
  --bad: #B91C1C; --bad-bg: #FDECEC;
  --info: #1D4ED8; --info-bg: #E8EFFD;
  --dim-bg: #EEF0F5; --dim-text: #475569;
  background: var(--bg); color: var(--text);
}
.app.t-green {
  --primary: #166534; --primary-dark: #14532D; --primary-light: #E7F6EC;
}
.app.t-night {
  --primary: #A78BFA; --primary-dark: #2E1065; --primary-light: #2A2350;
  --btn: #7C3AED; --hero: linear-gradient(150deg, #2E1065 0%, #6D28D9 100%);
  --bg: #0F172A; --card: #1B2740; --border: #2C3C5E;
  --text: #E8EDF7; --muted: #A5B4CF; --faint: #94A3B8;
  --shadow: 0 2px 8px rgba(0,0,0,.35);
  --nav-bg: #101A30; --nav-unsel: #7C8CAB;
  --input-bg: #131E35; --input-border: #5B729E;
  --ok: #6EE7B7; --ok-bg: rgba(52,211,153,.16);
  --warn: #FCD34D; --warn-bg: rgba(251,191,36,.16);
  --bad: #FDA4AF; --bad-bg: rgba(244,63,94,.18);
  --info: #93C5FD; --info-bg: rgba(96,165,250,.18);
  --dim-bg: rgba(255,255,255,.09); --dim-text: #A5B4CF;
}
.app.t-gold {
  --primary: #0B2A4A; --primary-dark: #071F38; --primary-light: #EAF0F7;
  --accent: #7C620E; --accent-soft: #FAF2D7; --nav-sel: #0B2A4A;
}
.app.t-copper {
  --primary: #92400E; --primary-dark: #7C2D12; --primary-light: #FDEED3;
}
/* v2.7 auto dark: when the phone is in dark mode, t-auto overrides
   only the neutrals (night-theme values); the chosen theme's primary
   stays. A few primary-coloured texts on dark neutrals switch to the
   neutral text colour so they stay readable. */
@media (prefers-color-scheme: dark) {
  .app.t-auto {
    --bg: #0F172A; --card: #1B2740; --border: #2C3C5E;
    --text: #E8EDF7; --muted: #A5B4CF; --faint: #94A3B8;
    --shadow: 0 2px 8px rgba(0,0,0,.35);
    --nav-bg: #101A30; --nav-sel: #E8EDF7; --nav-unsel: #7C8CAB;
    --input-bg: #131E35; --input-border: #5B729E;
    --ok: #6EE7B7; --ok-bg: rgba(52,211,153,.16);
    --warn: #FCD34D; --warn-bg: rgba(251,191,36,.16);
    --bad: #FDA4AF; --bad-bg: rgba(244,63,94,.18);
    --info: #93C5FD; --info-bg: rgba(96,165,250,.18);
    --dim-bg: rgba(255,255,255,.09); --dim-text: #A5B4CF;
  }
  .app.t-auto .btn.ghost, .app.t-auto .icon-btn,
  .app.t-auto .seg button.sel, .app.t-auto .more-item svg,
  .app.t-auto .more-item.sel, .app.t-auto .greet .who { color: var(--text); }
  .app.t-auto nav button.sel .nav-ic,
  .app.t-auto .theme-opt.sel,
  .app.t-auto .more-item.sel { background: var(--dim-bg); }
}
/* v2.7 app lock screen */
.lock-wrap { text-align: center; padding: 40px 20px; }
.lock-wrap img { width: 72px; height: 72px; border-radius: 18px; margin-bottom: 16px; }
.lock-wrap h2 { font-size: 22px; margin-bottom: 8px; }
.app { display: flex; flex-direction: column; height: 100vh; height: 100dvh; }

/* ---------- header: 64px, logo 40 ---------- */
header {
  min-height: 64px; flex: none;
  padding: calc(12px + env(safe-area-inset-top, 0px)) 16px 12px;
  display: flex; align-items: center; gap: 12px;
  background: var(--card); border-bottom: 1px solid var(--border);
}
header .logo-tile {
  width: 40px; height: 40px; border-radius: 12px; flex: none;
  display: flex; align-items: center; justify-content: center;
  background: var(--primary-light);
}
header img { width: 32px; height: 32px; border-radius: 8px; }
header h1 { font-size: 22px; font-weight: 700; line-height: 1.2; }
header .sub { font-size: 12px; color: var(--muted); font-weight: 500; }

/* bottom padding: nav never covers content */
main { flex: 1; overflow-y: auto; padding: 16px 16px 32px; -webkit-overflow-scrolling: touch; }
main::-webkit-scrollbar { width: 0; }

/* ---------- page head (per-screen title + actions) ---------- */
.page-head {
  display: flex; align-items: center; justify-content: space-between;
  gap: 12px; margin: 4px 0 16px;
}
.page-head h1 { font-size: 24px; font-weight: 700; line-height: 1.3; }
.page-head .sub { font-size: 13px; color: var(--muted); margin-top: 2px; }
.head-actions { display: flex; align-items: center; gap: 8px; flex: none; }
.icon-btn {
  width: 48px; height: 48px; border-radius: 12px; cursor: pointer; flex: none;
  background: var(--card); border: 1px solid var(--border); color: var(--primary);
  display: flex; align-items: center; justify-content: center; font-family: inherit;
}
.icon-btn svg { width: 24px; height: 24px; }
.icon-btn:disabled { opacity: .65; }
.head-btn {
  min-height: 48px; padding: 0 16px; border-radius: 12px; cursor: pointer;
  background: var(--primary); color: #fff; border: none;
  font-family: inherit; font-size: 15px; font-weight: 600;
  display: flex; align-items: center; gap: 8px;
}
.head-btn svg { width: 20px; height: 20px; }
.head-btn:disabled { opacity: .65; }

/* ---------- cards ---------- */
.card {
  background: var(--card); border: 1px solid var(--border);
  border-radius: 20px; padding: 20px; margin-bottom: 16px;
  box-shadow: var(--shadow);
}
.card.warn { background: var(--warn-bg); border-color: transparent; box-shadow: none; }
.card.bad { background: var(--bad-bg); border-color: transparent; box-shadow: none; }
.card.good { background: var(--ok-bg); border-color: transparent; box-shadow: none; }
.card h2 { font-size: 18px; font-weight: 600; margin-bottom: 8px; }
.card h3 { font-size: 16px; font-weight: 600; margin: 20px 0 8px; }
.card p { font-size: 16px; line-height: 1.7; color: var(--muted); }
.card p strong, .card p b { color: var(--text); }
.small { font-size: 13px; color: var(--muted); line-height: 1.7; }
.pill {
  display: inline-block; background: var(--accent-soft); color: var(--accent);
  border-radius: 999px; padding: 4px 12px; font-size: 12px; font-weight: 600;
  margin-bottom: 12px;
}

/* ---------- home hero (the one gradient) ---------- */
.greet { display: flex; align-items: center; gap: 14px; margin: 4px 0 16px; min-width: 0; }
.greet .fp { flex: none; width: clamp(48px, 14vw, 60px); height: clamp(48px, 14vw, 60px);
  border-radius: 18px; background: var(--hero); display: flex; align-items: center;
  justify-content: center; box-shadow: var(--shadow); }
.greet .fp svg { width: 72%; height: 72%; }
.greet .greet-txt { flex: 1; min-width: 0; }
.greet h1 { font-size: clamp(19px, 5.6vw, 24px); font-weight: 700; line-height: 1.45;
  overflow-wrap: break-word; }
.greet .sub { font-size: 13px; color: var(--muted); margin-top: 2px; line-height: 1.6; }
.greet .who { font-size: 13px; color: var(--accent); font-weight: 600; }
.card.hero {
  background: var(--hero); color: var(--hero-text); border: none;
  border-radius: 20px; padding: 16px; box-shadow: none;
}
.card.hero h2 { color: #fff; }
.card.hero p { color: var(--hero-muted); }
.card.hero .pill { background: rgba(255,255,255,.18); color: #fff; margin-bottom: 0; }
.hero-row { display: flex; align-items: center; gap: clamp(12px, 4vw, 20px); flex-wrap: wrap; }
.ring { position: relative; width: clamp(96px, 30vw, 128px); height: clamp(96px, 30vw, 128px); flex: none; margin-inline: auto; }
.ring svg { width: 100%; height: 100%; }
.ring svg { transform: rotate(-90deg); display: block; }
.ring .ring-center {
  position: absolute; inset: 0; display: flex; flex-direction: column;
  align-items: center; justify-content: center; text-align: center;
}
.ring .pct { font-size: clamp(26px, 8vw, 34px); font-weight: 700; color: #fff; line-height: 1.1; }
.ring .pct-sub { font-size: 12px; color: var(--hero-muted); font-weight: 500; margin-top: 2px; }
.hero-side { flex: 1 1 150px; min-width: 0; }
.hero-side .remain { font-size: 16px; font-weight: 600; color: #fff; line-height: 1.6; }
.hero-side .checkout { font-size: 13px; color: var(--hero-muted); margin-top: 8px; line-height: 1.7; }
.hero-side .checkout b { color: #fff; font-size: 16px; font-weight: 700; }
.card.hero .btn.ghost { background: rgba(255,255,255,.14); border: 1px solid rgba(255,255,255,.35); color: #fff; }

/* punches: white cards OUTSIDE hero */
.punch-grid { display: flex; gap: 12px; margin-bottom: 16px; }
.punch {
  flex: 1; min-width: 0; background: var(--card); border: 1px solid var(--border);
  border-radius: 14px; padding: 16px 8px; text-align: center; box-shadow: var(--shadow);
}
.punch .v { font-size: 22px; font-weight: 600; color: var(--text); white-space: nowrap; }
.punch .l { font-size: 12px; color: var(--muted); margin-top: 4px; font-weight: 500; }
.punch .v.dim { color: var(--faint); }

/* sync: small status line, not a big card */
.sync-line {
  display: flex; align-items: center; gap: 8px;
  background: var(--card); border: 1px solid var(--border); border-radius: 14px;
  padding: 8px 8px 8px 16px; margin-bottom: 16px; box-shadow: var(--shadow);
}
.sync-line .txt { flex: 1; min-width: 0; font-size: 13px; color: var(--muted); line-height: 1.6; }
.sync-line .txt b { color: var(--text); font-weight: 600; }
.sync-dot { width: 8px; height: 8px; border-radius: 50%; background: var(--ok); flex: none; }
.sync-dot.off { background: var(--warn); }

/* ---------- chips / stats ---------- */
.chips { display: flex; gap: 12px; margin-top: 12px; }
.chip {
  flex: 1; min-width: 0; background: var(--bg);
  border: 1px solid var(--border);
  border-radius: 14px; padding: 12px 6px; text-align: center;
}
.chip .v { font-size: 20px; font-weight: 600; color: var(--text); line-height: 1.4; }
.chip .l { font-size: 12px; color: var(--muted); margin-top: 4px; font-weight: 500; }

/* ---------- buttons: 48px, radius 12, no heavy shadow ---------- */
.btn {
  display: flex; align-items: center; justify-content: center; gap: 8px;
  width: 100%; min-height: 48px; margin-top: 12px; padding: 12px 16px;
  border: none; border-radius: 12px; cursor: pointer;
  background: var(--btn); color: var(--on-btn);
  font-family: inherit; font-size: 15px; font-weight: 600; box-shadow: none;
}
.btn:active { opacity: .88; }
.btn.ghost { background: var(--card); border: 1px solid var(--border); color: var(--primary); }
.btn.danger { background: var(--bad-bg); border: 1px solid transparent; color: var(--bad); }
.btn:disabled { opacity: .65; }
.btnrow { display: flex; gap: 10px; flex-wrap: wrap; margin-bottom: 16px; }
.btnrow .btn { flex: 1 1 96px; min-width: 0; min-height: 52px; margin-top: 0; padding: 8px 6px; font-size: 14px; line-height: 1.35; }
.btn svg { width: 20px; height: 20px; flex: none; }

/* ---------- segmented / kind pickers / filters ---------- */
.seg { display: flex; gap: 4px; margin-bottom: 16px; background: var(--dim-bg); border-radius: 12px; padding: 4px; }
.seg button {
  flex: 1; min-height: 48px; padding: 8px 4px; border-radius: 8px; cursor: pointer;
  background: transparent; border: none; color: var(--muted);
  font-family: inherit; font-size: 14px; font-weight: 600;
}
.seg button.sel { background: var(--card); color: var(--primary); box-shadow: var(--shadow); }
.kinds { display: flex; flex-wrap: wrap; gap: 8px; margin: 12px 0; }
.kinds button {
  min-height: 48px; padding: 8px 16px; border-radius: 999px; cursor: pointer;
  background: var(--card); border: 1px solid var(--border); color: var(--text);
  font-family: inherit; font-size: 14px; font-weight: 600;
}
.kinds button.sel { background: var(--btn); border-color: var(--btn); color: #fff; }

/* ---------- forms: inputs 52px ---------- */
label.f { display: block; font-size: 13px; color: var(--muted); margin: 16px 0 8px; font-weight: 600; }
input[type=text], input[type=number], input[type=time], input[type=date], select, textarea {
  width: 100%; min-height: 52px; padding: 12px 16px; border-radius: 12px; font-size: 16px;
  background: var(--input-bg); border: 1px solid var(--input-border);
  color: var(--text); font-family: inherit; direction: ltr; text-align: center;
  font-variant-numeric: tabular-nums;
}
input.rtl, textarea.rtl { direction: rtl; text-align: right; }
input:focus, select:focus, textarea:focus { outline: 2px solid var(--primary); outline-offset: 1px; border-color: transparent; }
.datepicker { position: relative; }
.date-field {
  width: 100%; min-height: 52px; padding: 12px 16px; border-radius: 12px;
  background: var(--input-bg); border: 1px solid var(--input-border);
  color: var(--text); font-family: inherit; font-size: 16px; font-weight: 600;
  display: flex; justify-content: space-between; align-items: center; cursor: pointer;
}
.date-ph { color: var(--muted); font-weight: 500; }
.date-chev { color: var(--muted); font-size: 18px; }
.cal {
  margin-top: 8px; padding: 12px; border-radius: 16px;
  background: var(--card); border: 1px solid var(--border);
  box-shadow: 0 8px 24px rgba(23,21,43,.12);
}
.cal-head { display: flex; gap: 8px; align-items: center; }
.cal-nav {
  width: 44px; height: 44px; flex: none; border-radius: 12px; cursor: pointer;
  background: var(--input-bg); border: 1px solid var(--input-border);
  color: var(--text); font-size: 22px; font-family: inherit;
}
.cal-sel { flex: 1; min-height: 44px !important; direction: rtl !important; font-size: 15px !important; }
.cal-year { flex: 0 0 96px; }
.cal-grid { display: grid; grid-template-columns: repeat(7, 1fr); gap: 4px; margin-top: 8px; }
.cal-dow span { text-align: center; font-size: 11px; color: var(--muted); font-weight: 600; padding: 4px 0; }
.cal-day {
  min-height: 44px; border-radius: 12px; cursor: pointer; font-family: inherit;
  background: transparent; border: 1px solid transparent; color: var(--text);
  font-size: 15px; font-variant-numeric: tabular-nums;
}
.cal-day.today { border-color: var(--primary); color: var(--primary); font-weight: 700; }
.cal-day.sel { background: var(--btn); color: #fff; font-weight: 700; }
.cal-foot { display: flex; gap: 8px; margin-top: 10px; }
.cal-foot .btn { flex: 1; margin-top: 0; }
.period-select { margin-top: 12px; direction: rtl !important; font-weight: 600; }
.row2 { display: flex; gap: 12px; }
.row2 > div { flex: 1; min-width: 0; }
.alert { font-size: 14px; line-height: 1.7; margin-top: 12px; font-weight: 500; }
.alert.bad { color: var(--bad); }
.alert.warn { color: var(--warn); }

/* ---------- rows / tags ---------- */
.dayrow {
  display: flex; justify-content: space-between; align-items: center; gap: 12px;
  min-height: 76px; padding: 12px 4px; border-bottom: 1px solid var(--border); cursor: pointer;
}
.dayrow:last-child { border-bottom: none; }
.dayrow .d1 { font-weight: 600; font-size: 15px; }
.dayrow .d2 { font-size: 13px; color: var(--muted); margin-top: 4px; line-height: 1.6; }
.tag { font-size: 12px; font-weight: 500; border-radius: 999px; padding: 4px 12px; white-space: nowrap; }
.tag.ok { background: var(--ok-bg); color: var(--ok); }
.tag.warn { background: var(--warn-bg); color: var(--warn); }
.tag.bad { background: var(--bad-bg); color: var(--bad); }
.tag.info { background: var(--info-bg); color: var(--info); }
.tag.dim { background: var(--dim-bg); color: var(--dim-text); }

.progress { height: 8px; border-radius: 999px; background: var(--dim-bg); overflow: hidden; margin-top: 12px; }
.progress > div { height: 100%; background: var(--primary); border-radius: 999px; transition: width .5s ease; }

/* month summary: completion % largest */
.month-selector {
  display: flex; align-items: center; justify-content: space-between; gap: 8px;
  margin-bottom: 16px;
}
.month-selector .label { font-size: 16px; font-weight: 600; text-align: center; flex: 1; }
.month-selector .label .sub { display: block; font-size: 12px; color: var(--muted); font-weight: 500; margin-top: 2px; }
.big-pct { font-size: 36px; font-weight: 700; line-height: 1.15; color: var(--text); }
.big-pct-sub { font-size: 13px; color: var(--muted); margin-top: 4px; }

/* ---------- salary: solid dark card, aligned numbers, no capsules ---------- */
.card.salary { background: var(--primary-dark); color: #fff; border: none; box-shadow: none; }
.card.salary .pill { background: rgba(255,255,255,.16); color: #fff; }
.card.salary p, .card.salary .small { color: rgba(255,255,255,.78); }
.card.salary h2 { color: #fff; }
.salary-top { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; }
.eye-btn {
  width: 48px; height: 48px; border-radius: 12px; cursor: pointer; flex: none;
  background: rgba(255,255,255,.12); border: 1px solid rgba(255,255,255,.25); color: #fff;
  display: flex; align-items: center; justify-content: center;
}
.eye-btn svg { width: 24px; height: 24px; }
.bigmoney { font-size: 36px; font-weight: 700; color: var(--text); margin: 8px 0; line-height: 1.2; }
.card.salary .bigmoney { color: #fff; }
.bigmoney .cur { font-size: 16px; font-weight: 600; }
.money-row {
  display: flex; justify-content: space-between; align-items: center; gap: 12px;
  min-height: 52px; padding: 8px 4px; border-bottom: 1px solid var(--border);
}
.money-row:last-child { border-bottom: none; }
.money-row .lbl { font-size: 15px; font-weight: 500; }
.money-row .amt { font-size: 16px; font-weight: 600; direction: ltr; unicode-bidi: isolate; font-variant-numeric: tabular-nums; white-space: nowrap; }
.money-row .amt.pos { color: var(--ok); }
.money-row .amt.neg { color: var(--bad); }
.money-row.total { border-top: 1px solid var(--border); }
.money-row.total .lbl, .money-row.total .amt { font-weight: 700; }

/* ---------- toast / message ---------- */
.msg {
  background: var(--text); color: var(--bg);
  border-radius: 14px; padding: 16px; margin-bottom: 16px;
  font-size: 15px; line-height: 1.7; font-weight: 500; box-shadow: var(--shadow);
}
.msg .btn { margin-top: 12px; background: rgba(127,127,127,.25); color: inherit; border: 1px solid rgba(127,127,127,.4); }
.toast {
  position: fixed; inset-inline: 16px; z-index: 200;
  bottom: calc(88px + env(safe-area-inset-bottom, 0px));
  background: var(--text); color: var(--bg);
  border-radius: 14px; padding: 12px 16px;
  font-size: 14px; line-height: 1.6; font-weight: 500;
  box-shadow: 0 8px 24px rgba(23,21,43,.28); cursor: pointer;
  animation: toast-in .25s ease-out;
}
@keyframes toast-in { from { opacity: 0; transform: translateY(10px); } to { opacity: 1; transform: none; } }

.diag { font-size: 13px; line-height: 1.7; color: var(--muted); padding: 8px 0; border-bottom: 1px solid var(--border); }
.chart { margin: 8px 0 4px; }
.chart svg { display: block; max-width: 100%; height: auto; }
.msgtext { white-space: pre-wrap; word-break: break-word; font-size: 15px; line-height: 1.8; color: var(--text); }
.empty { text-align: center; padding: 32px 16px; }
.empty h3 { margin: 0 0 4px; font-size: 16px; }

/* ---------- theme picker (الإعدادات / المظهر) ---------- */
.theme-grid { display: grid; grid-template-columns: repeat(5, 1fr); gap: 8px; margin-top: 12px; }
.theme-opt {
  border: 1px solid var(--border); background: var(--card); border-radius: 14px;
  padding: 12px 2px; cursor: pointer; font-family: inherit; text-align: center;
  min-height: 88px;
}
.theme-opt .sw { width: 32px; height: 32px; border-radius: 50%; margin: 0 auto 8px; }
.theme-opt .tn { font-size: 12px; font-weight: 600; color: var(--text); line-height: 1.5; }
.theme-opt.sel { border: 2px solid var(--primary); background: var(--primary-light); }

/* ---------- bottom nav: 72px + safe-area, pill behind active icon only ---------- */
nav {
  display: flex; background: var(--nav-bg);
  border-top: 1px solid var(--border);
  padding: 8px 8px calc(8px + env(safe-area-inset-bottom));
  min-height: calc(72px + env(safe-area-inset-bottom));
}
nav button {
  flex: 1; background: none; border: none; color: var(--nav-unsel);
  font-family: inherit; font-size: 12px; font-weight: 500;
  padding: 4px 0; cursor: pointer; white-space: nowrap;
  display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px;
}
nav button .nav-ic {
  width: 56px; height: 32px; border-radius: 999px;
  display: flex; align-items: center; justify-content: center;
}
nav button svg { width: 24px; height: 24px; }
nav button.sel { color: var(--nav-sel); font-weight: 600; }
nav button.sel .nav-ic { background: var(--primary-light); }

/* ---------- more sheet ---------- */
.sheet-backdrop {
  position: fixed; inset: 0; background: rgba(15,10,35,.45); z-index: 40;
  display: flex; align-items: flex-end;
}
.sheet {
  background: var(--card); color: var(--text); width: 100%;
  border-radius: 20px 20px 0 0; padding: 12px 16px calc(20px + env(safe-area-inset-bottom));
}
.sheet .grab { width: 40px; height: 4px; border-radius: 99px; background: var(--border); margin: 0 auto 16px; }
.sheet h2 { font-size: 18px; font-weight: 600; margin-bottom: 12px; }
.more-grid { display: grid; grid-template-columns: repeat(4, 1fr); gap: 12px; }
.more-item {
  border: 1px solid var(--border); background: var(--card); border-radius: 14px;
  min-height: 88px; padding: 12px 4px; cursor: pointer; font-family: inherit;
  display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px;
  color: var(--text); font-size: 13px; font-weight: 600;
}
.more-item svg { width: 24px; height: 24px; color: var(--primary); }
.more-item.sel { border-color: var(--primary); background: var(--primary-light); color: var(--primary); }

/* ---------- full-screen sheet: day editor + request review (19) ---------- */
.fullsheet {
  position: fixed; inset: 0; z-index: 120; background: var(--bg);
  overflow-y: auto; -webkit-overflow-scrolling: touch;
  padding: calc(16px + env(safe-area-inset-top, 0px)) 16px calc(24px + env(safe-area-inset-bottom, 0px));
}
.fullsheet .sheet-head {
  display: flex; align-items: center; justify-content: space-between;
  gap: 12px; margin-bottom: 16px;
}
.fullsheet .sheet-head h2 { font-size: 20px; font-weight: 700; }
.toast { display: flex; align-items: center; gap: 12px; cursor: default; }
.toast .toast-txt { flex: 1; min-width: 0; }
.toast .toast-x {
  flex: none; width: 40px; height: 40px; border-radius: 10px; cursor: pointer;
  background: rgba(127,127,127,.25); color: inherit;
  border: 1px solid rgba(127,127,127,.45); font-family: inherit; font-size: 16px;
}
.field-err { font-size: 13px; color: var(--bad); font-weight: 600; margin-top: 6px; line-height: 1.6; }
input[aria-invalid="true"] { border-color: var(--bad); }
button.dayrow {
  width: 100%; background: none; border: none; border-bottom: 1px solid var(--border);
  font-family: inherit; color: var(--text); text-align: start;
}
button:focus-visible, a:focus-visible { outline: 2px solid var(--primary); outline-offset: 2px; }
@media (prefers-reduced-motion: reduce) {
  * { animation: none !important; transition: none !important; }
}
/* ---------- v2.9 professionalism package ---------- */
main > * { animation: page-in .22s ease-out; }
@keyframes page-in { from { opacity: 0; transform: translateY(6px); } to { opacity: 1; transform: none; } }
.offline-badge { display:flex; align-items:center; gap:8px; background:var(--warn-bg); color:var(--warn);
  border-radius:12px; padding:10px 14px; margin-bottom:12px; font-size:14px; font-weight:600; }
.sync-age { font-size:13px; font-weight:600; color:var(--muted); }
.sync-age.stale { color:var(--warn); }
.cal-grid { display:grid; grid-template-columns:repeat(7,1fr); gap:6px; margin-top:12px; }
.cal-dow { text-align:center; font-size:12px; font-weight:700; color:var(--muted); padding:4px 0; }
.cal-day { min-height:52px; border-radius:12px; border:1px solid var(--border); background:var(--card);
  color:var(--text); font-family:inherit; cursor:pointer; padding:4px 2px;
  display:flex; flex-direction:column; align-items:center; justify-content:center; gap:2px; }
.cal-day .dn { font-size:16px; font-weight:700; line-height:1.1; }
.cal-day .dt { font-size:10px; font-weight:600; line-height:1.2; }
.cal-day.today { outline:2px solid var(--primary); outline-offset:-2px; }
.cal-day.complete { background:var(--ok-bg); color:var(--ok); border-color:transparent; }
.cal-day.deficit { background:var(--warn-bg); color:var(--warn); border-color:transparent; }
.cal-day.missing { background:var(--bad-bg); color:var(--bad); border-color:transparent; }
.cal-day.leave { background:var(--info-bg); color:var(--info); border-color:transparent; }
.cal-day.trip { background:var(--primary-light); color:var(--primary); border-color:transparent; }
.cal-day.perm { background:var(--accent-soft); color:var(--accent); border-color:transparent; }
.cal-day.holiday { background:var(--dim-bg); color:var(--dim-text); border-color:transparent; }
.cal-day.future { opacity:.45; }
.cal-legend { display:flex; flex-wrap:wrap; gap:8px 14px; margin-top:12px; font-size:12px; color:var(--muted); }
.cal-legend span::before { content:""; display:inline-block; width:10px; height:10px; border-radius:3px; margin-inline-end:5px; background:var(--dim-bg); }
.cal-legend .lg-complete::before { background:var(--ok-bg); border:1px solid var(--ok); }
.cal-legend .lg-deficit::before { background:var(--warn-bg); border:1px solid var(--warn); }
.cal-legend .lg-missing::before { background:var(--bad-bg); border:1px solid var(--bad); }
.cal-legend .lg-leave::before { background:var(--info-bg); border:1px solid var(--info); }
.cal-legend .lg-trip::before { background:var(--primary-light); border:1px solid var(--primary); }
.empty-state { text-align:center; padding:28px 16px; color:var(--muted); }
.empty-state .es-ic { width:56px; height:56px; margin:0 auto 10px; border-radius:18px;
  background:var(--primary-light); color:var(--primary); display:flex; align-items:center; justify-content:center; }
.empty-state .es-ic svg { width:28px; height:28px; }
.empty-state h3 { color:var(--text); font-size:16px; margin-bottom:4px; }
.empty-state p { font-size:14px; line-height:1.7; }
.search-box { width:100%; min-height:52px; border-radius:12px; border:1px solid var(--input-border);
  background:var(--input-bg); color:var(--text); font-family:inherit; font-size:16px; padding:10px 14px; margin-bottom:12px; }
.forecast { background:var(--info-bg); border-color:transparent; box-shadow:none; }
.forecast h2 { color:var(--info); }
.whatsnew li { margin:0 18px 8px 0; line-height:1.8; color:var(--muted); font-size:15px; }
button, .btn, .cal-day, .more-item { transition: transform .12s ease, background .15s ease, border-color .15s ease; }
button:active, .btn:active { transform: scale(.98); }
@media (prefers-reduced-motion: reduce) { main > * { animation:none; } }
"#;

#[cfg(target_os = "android")]
fn main() {
    // Crash capture: panic=abort means a Rust panic kills the process with
    // no Java exception. Record it first; the Kotlin shell shows the file
    // on next launch (CrashGuard.checkPrevious).
    std::panic::set_hook(Box::new(|info| {
        // v2.8.6: stamp version + epoch so CrashGuard can tell a stale
        // crash (older build, auto-clear) from a fresh one.
        let epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let msg = format!(
            "Basmety {} crash_epoch={} entry=rust-main\nRust panic: {info}\n",
            env!("CARGO_PKG_VERSION"),
            epoch
        );
        let _ = std::fs::write("/data/data/com.ahmed.basmety/files/crash-native.txt", msg);
    }));
    if !claim_app_launch() {
        // Activity recreated in the same process (theme/font/density
        // change or "don't keep activities"): launching again would
        // re-initialize ndk-context and panic. Park this entry thread
        // instead; the manifest configChanges + singleTask should
        // make this path unreachable in normal use.
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }
    dioxus::launch(App);
}

#[cfg(not(target_os = "android"))]
fn main() {
    eprintln!("Basmety is an Android app; build with: dx build --platform android --release");
}

// ------------------------------------------------------------ app data

#[cfg(target_os = "android")]
#[derive(Clone)]
struct AppData {
    settings: Settings,
    days: BTreeMap<Date, DayRecord>,
    settlements: BTreeMap<Date, DaySettlement>,
    holidays: Vec<Holiday>,
    state: AppState,
    diag: Vec<DiagEntry>,
    requests: RequestsData,
    salary: SalaryData,
    migration: Option<MigrationReport>,
    /// Store load warnings (corrupt-file quarantine / backup recovery)
    /// from THIS load — surfaced in the UI, never silent (item 7).
    warnings: Vec<String>,
    /// v2.9: last known connectivity (shell net.json; default online).
    online: bool,
}

#[cfg(target_os = "android")]
fn epoch_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(target_os = "android")]
fn epoch_ms_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(target_os = "android")]
fn today_now() -> (Date, Minutes, String) {
    let (date, mins, secs) = cairo_now(epoch_secs());
    (date, mins, format!("{date} {}:{:02}", fmt_hm(mins), secs))
}

#[cfg(target_os = "android")]
fn load_data() -> AppData {
    let store = AppStore::device();
    let settings = store.load_settings();
    let holidays = store.load_holidays();
    let holiday_set: BTreeSet<Date> = holidays.iter().map(|h| h.date).collect();
    let (today, _, _) = today_now();
    let mut days = store.load_days();
    // Re-enrich with current rules/holidays so screens always agree.
    for d in days.values_mut() {
        let keep_worked = d.worked_minutes;
        if d.in_time.is_some() && d.out_time.is_some() {
            d.worked_minutes = 0; // recompute from times
        }
        enrich(d, &settings, &holiday_set, &BTreeSet::new(), today);
        if d.worked_minutes == 0 && keep_worked > 0 && d.in_time.is_none() {
            d.worked_minutes = keep_worked;
        }
    }
    let settlements = store.load_settlements();
    let state = store.load_state();
    let diag = store.load_diag();
    let requests = store.load_requests();
    let salary = store.load_salary();
    let migration = store.load_migration();
    let warnings = store.take_warnings();
    let online = std::fs::read_to_string(store.bridge_dir().join("net.json"))
        .ok()
        .and_then(|s| basmety::json::parse(&s))
        .map(|v| v.bool_or("online", true))
        .unwrap_or(true);
    AppData {
        settings,
        days,
        settlements,
        holidays,
        state,
        diag,
        requests,
        salary,
        migration,
        warnings,
        online,
    }
}

/// User-visible Arabic save-failure line (critique 7). Contains
/// «تحذير»/«مقدرناش» so is_error_message keeps it as an error card.
#[cfg(target_os = "android")]
fn save_error_ar(what: &str, e: &std::io::Error) -> String {
    format!("تحذير: مقدرناش نحفظ {what} على الجهاز ({e}) — اللي شايفه ممكن ما يكونش اتحفظ")
}

/// Append an extra line to the current message (deduped).
#[cfg(target_os = "android")]
fn append_message(message: &mut Signal<String>, extra: &str) {
    let cur = message();
    if cur.contains(extra) {
        return;
    }
    message.set(if cur.is_empty() {
        extra.to_string()
    } else {
        format!("{cur} — {extra}")
    });
}

/// Append store warnings to the current message (deduped), as an
/// error-classified line so they are never auto-dismissed.
#[cfg(target_os = "android")]
fn surface_warnings(store: &AppStore, message: &mut Signal<String>) {
    let warnings = store.take_warnings();
    if warnings.is_empty() {
        return;
    }
    let mut msg = message();
    for w in warnings {
        if !msg.contains(&w) {
            if !msg.is_empty() {
                msg.push_str(" — ");
            }
            msg.push_str(&format!("تحذير: {w}"));
        }
    }
    message.set(msg);
}

// ------------------------------------------------------------ bridge (Rust -> shell)

#[cfg(target_os = "android")]
static CMD_COUNTER: AtomicI64 = AtomicI64::new(0);

#[cfg(target_os = "android")]
fn send_cmd(action: &str, params: Vec<(&str, Value)>) {
    let store = AppStore::device();
    let dir = store.bridge_dir();
    let _ = std::fs::create_dir_all(&dir);
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let seq = millis * 1000 + CMD_COUNTER.fetch_add(1, Ordering::SeqCst) % 1000;
    let text = bridge_command(seq, action, params);
    let tmp = dir.join(format!("cmd-{seq}.json.tmp"));
    let dest = dir.join(format!("cmd-{seq}.json"));
    if std::fs::write(&tmp, &text).is_ok() {
        let _ = std::fs::rename(&tmp, &dest);
    }
}

/// v2.9: subtle confirmation haptic (18ms shell vibration).
#[cfg(target_os = "android")]
fn haptic() {
    send_cmd("haptic", vec![]);
}

// v2.8.4 update-check gate (Ahmed: «ليه لما بدخل على اي برنامج عملناه
// مبيحدثش لوحده لازم ادوس ابحث عن تحديث»): startup() ran once per
// process, so resuming from Recents/background never re-checked.
// Every foreground return now asks request_update_check(false);
// should_auto_update_check enforces the 60s minimum interval and the
// in-flight guard, so cold start + onResume + visibilitychange
// together still fetch at most once a minute. Manual checks bypass
// the interval but never stack a second fetch on an in-flight one
// (the caller marks update_manual so that fetch's result surfaces).
#[cfg(target_os = "android")]
static UPDATE_LAST_STARTED_SECS: AtomicI64 = AtomicI64::new(0);
#[cfg(target_os = "android")]
static UPDATE_IN_FLIGHT_SINCE_SECS: AtomicI64 = AtomicI64::new(0);

#[cfg(target_os = "android")]
fn request_update_check(manual: bool) -> bool {
    let now = epoch_secs();
    let in_flight = UPDATE_IN_FLIGHT_SINCE_SECS.load(Ordering::SeqCst);
    let in_flight = if in_flight > 0 { Some(in_flight) } else { None };
    let due = if manual {
        // Manual: always check, unless a fetch is already running
        // (its result will surface via update_manual).
        in_flight
            .map(|since| now < since || now - since >= UPDATE_IN_FLIGHT_STALE_SECS)
            .unwrap_or(true)
    } else {
        should_auto_update_check(now, UPDATE_LAST_STARTED_SECS.load(Ordering::SeqCst), in_flight)
    };
    if !due {
        return false;
    }
    UPDATE_LAST_STARTED_SECS.store(now, Ordering::SeqCst);
    UPDATE_IN_FLIGHT_SINCE_SECS.store(now, Ordering::SeqCst);
    send_cmd(
        "check_update",
        vec![("url", Value::Str(version_url_busted(VERSION_URL, now)))],
    );
    true
}

#[cfg(target_os = "android")]
fn cmd_open_portal(mode: &str) {
    // v2.6.2 (Ahmed: «المزامنه تتم ف الخفاء بدون ظهور»): sync modes run
    // in a hidden PortalActivity window — no portal flash, no toast,
    // no card. Only explicit login/browse open visibly, because he
    // asked to see the portal himself.
    let silent = matches!(mode, "sync" | "salary_sync");
    send_cmd(
        "open_portal",
        vec![
            ("mode", Value::Str(mode.to_string())),
            ("silent", Value::Bool(silent)),
        ],
    );
}

/// Generate a request job id WITHOUT sending anything. Submit/cancel
/// must generate + persist this id (begin_submit/begin_cancel +
/// checked save) BEFORE the portal trip starts (critique 5/6).
#[cfg(target_os = "android")]
fn new_job_id() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    format!("req-{millis}-{}", CMD_COUNTER.fetch_add(1, Ordering::SeqCst))
}

/// Send a Phase 3 request job to PortalActivity (sequencing in the
/// shell, decisions here). Returns the job id results must match.
#[cfg(target_os = "android")]
fn send_request_job(
    action: &str,
    kind: RequestKind,
    payload: Option<Value>,
    expected: Option<Value>,
    match_req: Option<Value>,
) -> String {
    let job_id = new_job_id();
    send_request_job_with_id(&job_id, action, kind, payload, expected, match_req);
    job_id
}

/// Send a request job with a caller-generated (already persisted) id.
#[cfg(target_os = "android")]
fn send_request_job_with_id(
    job_id: &str,
    action: &str,
    kind: RequestKind,
    payload: Option<Value>,
    expected: Option<Value>,
    match_req: Option<Value>,
) {
    let job_id = job_id.to_string();
    let mut pairs: Vec<(&str, Value)> = vec![
        ("jobId", Value::Str(job_id.clone())),
        ("action", Value::Str(action.to_string())),
        ("kind", Value::Str(kind.id().to_string())),
    ];
    if let Some(p) = payload {
        pairs.push(("payload", p));
    }
    if let Some(e) = expected {
        pairs.push(("expected", e));
    }
    if let Some(m) = match_req {
        pairs.push(("match", m));
    }
    let job = Value::obj(pairs).to_string_compact();
    let mode = match action {
        "requests_sync" => "requests_sync",
        "prepare" => "request_prepare",
        "submit" => "request_submit",
        "cancel" => "request_cancel",
        _ => "browse",
    };
    send_cmd(
        "open_portal",
        vec![
            ("mode", Value::Str(mode.to_string())),
            ("job", Value::Str(job)),
            // Silent only for read-only sync; prepare/submit/cancel
            // stay visible (explicit review + confirmation safety).
            ("silent", Value::Bool(action == "requests_sync")),
        ],
    );
}

/// Open-request reminders (critique 25): planned UNMARKED; marked
/// sent only after actual posting, or after the deferred queue has
/// been persisted in quiet hours — quiet hours never burn a
/// reminder. Returns a user-visible save error, if any.
/// Called on startup and after every requests sync.
#[cfg(target_os = "android")]
fn fire_open_reminders(data: &AppData) -> Option<String> {
    let (today, now_mins, _) = today_now();
    let store = AppStore::device();
    let mut req = store.load_requests();
    let planned = plan_open_reminders_unmarked(
        &req.requests,
        today,
        data.settings.open_request_days,
        &req.notified,
    );
    if planned.is_empty() {
        return None;
    }
    if in_quiet_hours(now_mins, data.settings.quiet_start, data.settings.quiet_end) {
        // Defer first and persist the queue; only then mark sent.
        let mut st = store.load_state();
        for r in &planned {
            defer_notification(
                &mut st,
                &data.settings,
                today,
                now_mins,
                r.id,
                &r.title,
                &r.body,
                &r.dedupe_key,
            );
        }
        if let Err(e) = store.save_state(&st) {
            return Some(save_error_ar("تنبيهات الطلبات المؤجلة", &e));
        }
    } else {
        for r in &planned {
            cmd_notify(r.id, &r.title, &r.body, &data.settings, false);
        }
    }
    mark_open_reminders_sent(&mut req.notified, &planned, today);
    store
        .save_requests(&req)
        .err()
        .map(|e| save_error_ar("علامات تذكير الطلبات المفتوحة", &e))
}

/// Post a notification now, or — inside quiet hours — defer it in
/// persisted state (critique 25) instead of swallowing it. The
/// dedupe key makes a repeated call for the same notice harmless.
#[cfg(target_os = "android")]
fn cmd_notify(id: i32, title: &str, body: &str, settings: &Settings, alert: bool) {
    let (today, now_mins, _) = today_now();
    if in_quiet_hours(now_mins, settings.quiet_start, settings.quiet_end) {
        let store = AppStore::device();
        let mut st = store.load_state();
        let key = format!("cmd-{id}-{today}-{title}-{body}");
        if defer_notification(&mut st, settings, today, now_mins, id, title, body, &key) {
            if let Err(e) = store.save_state(&st) {
                let (_, _, stamp) = today_now();
                store.add_diag(DiagEntry {
                    time: stamp,
                    endpoint: "تنبيه مؤجل".to_string(),
                    ok: false,
                    detail: format!("مقدرناش نحفظ التنبيه المؤجل «{title}»: {e}"),
                });
            }
        }
        return;
    }
    send_cmd(
        "notify_now",
        vec![
            ("id", Value::Num(id as f64)),
            ("title", Value::Str(title.to_string())),
            ("body", Value::Str(body.to_string())),
            ("alert", Value::Bool(alert)),
            ("quiet_start", Value::Num(settings.quiet_start as f64)),
            ("quiet_end", Value::Num(settings.quiet_end as f64)),
        ],
    );
}

/// Flush deferred notifications that are due and outside quiet
/// hours, persisting the drained queue (critique 25). Returns a
/// user-visible save error, if any.
#[cfg(target_os = "android")]
fn flush_deferred_notifications() -> Option<String> {
    let store = AppStore::device();
    let settings = store.load_settings();
    let (today, now_mins, _) = today_now();
    let mut st = store.load_state();
    if st.deferred_notifications.is_empty() {
        return None;
    }
    let due = take_due_notifications(&mut st, &settings, today, now_mins);
    if due.is_empty() {
        return None; // still quiet / not due yet — nothing lost
    }
    // Persist the drained queue BEFORE posting, so a crash cannot
    // re-post the same notices on next launch.
    if let Err(e) = store.save_state(&st) {
        return Some(save_error_ar("حالة التنبيهات المؤجلة", &e));
    }
    for (id, title, body) in &due {
        cmd_notify(*id, title, body, &settings, false);
    }
    None
}

/// (Re)schedule or cancel the checkout reminder from current data.
/// Returns a user-visible save error, if any.
#[cfg(target_os = "android")]
fn refresh_reminder(data: &AppData) -> Option<String> {
    let (today, now_mins, _) = today_now();
    let plan = plan_checkout_reminder(data.days.get(&today), &data.settings, today, now_mins);
    match plan {
        Some(p) => {
            send_cmd(
                "schedule_reminder",
                vec![
                    ("epoch_ms", Value::Num(p.epoch_ms as f64)),
                    ("title", Value::Str(p.title.clone())),
                    ("body", Value::Str(p.body.clone())),
                    ("quiet_start", Value::Num(data.settings.quiet_start as f64)),
                    ("quiet_end", Value::Num(data.settings.quiet_end as f64)),
                ],
            );
            let store = AppStore::device();
            let mut st = store.load_state();
            st.reminder_for_date = p.date.to_string();
            st.reminder_epoch_ms = p.epoch_ms;
            store
                .save_state(&st)
                .err()
                .map(|e| save_error_ar("حالة تذكير الانصراف", &e))
        }
        None => {
            // Cancel only a stale reminder for today (checked out / disabled).
            if data.state.reminder_for_date == today.to_string() && data.state.reminder_epoch_ms > 0 {
                send_cmd("cancel_reminder", vec![]);
                let store = AppStore::device();
                let mut st = store.load_state();
                st.reminder_epoch_ms = 0;
                return store
                    .save_state(&st)
                    .err()
                    .map(|e| save_error_ar("حالة تذكير الانصراف", &e));
            }
            None
        }
    }
}

/// v2.7 forgotten-checkout alert: schedule it ahead of time, or —
/// when its moment already passed (app opened late) — notify now,
/// at most once per day (persisted `forgotten_notified_on`; quiet
/// hours still defer inside cmd_notify, never swallow). No plan
/// (checked out / disabled / no entry) cancels any stale alert.
#[cfg(target_os = "android")]
fn refresh_alerts(data: &AppData) -> Option<String> {
    let (today, now_mins, _) = today_now();
    let now_ms = epoch_ms_now();
    let plan = plan_forgotten_checkout(
        data.days.get(&today),
        &data.settings,
        today,
        now_mins,
        now_ms,
    );
    match plan {
        Some(p) if p.epoch_ms > now_ms => {
            send_cmd(
                "schedule_alert",
                vec![
                    ("id", Value::Num(p.id as f64)),
                    ("epoch_ms", Value::Num(p.epoch_ms as f64)),
                    ("title", Value::Str(p.title)),
                    ("body", Value::Str(p.body)),
                    ("quiet_start", Value::Num(data.settings.quiet_start as f64)),
                    ("quiet_end", Value::Num(data.settings.quiet_end as f64)),
                ],
            );
            None
        }
        Some(p) => {
            let store = AppStore::device();
            if store.load_state().forgotten_notified_on == today.to_string() {
                return None; // already notified today
            }
            cmd_notify(p.id, &p.title, &p.body, &data.settings, true);
            // Load AFTER cmd_notify: in quiet hours it persists the
            // deferred queue in state, which must not be clobbered.
            let mut st = store.load_state();
            st.forgotten_notified_on = today.to_string();
            store
                .save_state(&st)
                .err()
                .map(|e| save_error_ar("حالة تنبيه نسيان بصمة الخروج", &e))
        }
        None => {
            send_cmd("cancel_alert", vec![("id", Value::Num(9202.0))]);
            None
        }
    }
}

/// v2.7 monthly summary: (re)schedule the summary notification for
/// 09:00 Cairo on the next period start, summarising the period
/// that just ended. Re-sent on every refresh (same epoch; the shell
/// replaces it) so the text always reflects the latest known data;
/// `monthly_summary_scheduled_for` only dedupes the state write.
#[cfg(target_os = "android")]
fn refresh_monthly_summary(data: &AppData) -> Option<String> {
    if !data.settings.monthly_summary_enabled {
        // Cancel any already-armed monthly summary (shell id 9203).
        send_cmd("cancel_alert", vec![("id", Value::Num(9203.0))]);
        return None;
    }
    let (today, _, _) = today_now();
    let (start, epoch_ms) = next_monthly_summary_epoch(today, &data.settings);
    let prev = previous_period(start, &data.settings);
    let label = period_label_ar(prev);
    let body = monthly_summary(&data.days, &data.settlements, &data.settings, prev)
        .summary_text_ar(&label);
    send_cmd(
        "schedule_monthly",
        vec![
            ("epoch_ms", Value::Num(epoch_ms as f64)),
            ("title", Value::Str("ملخص شهرك في بصمتي".to_string())),
            ("body", Value::Str(body)),
        ],
    );
    let store = AppStore::device();
    let mut st = store.load_state();
    if st.monthly_summary_scheduled_for != start.to_string() {
        st.monthly_summary_scheduled_for = start.to_string();
        return store
            .save_state(&st)
            .err()
            .map(|e| save_error_ar("حالة الملخص الشهري", &e));
    }
    None
}

/// v2.7 home-screen widget payload for today.
#[cfg(target_os = "android")]
fn refresh_widget(data: &AppData) {
    let (today, now_mins, _) = today_now();
    let payload = widget_payload(data.days.get(&today), &data.settings, today, now_mins);
    // v2.8 six widgets: all text precomputed here from local synced
    // data only; the shell just renders. No sync is triggered.
    let period = period_containing(today, &data.settings);
    let (perm_used, perm_total, perm_remaining) =
        permission_counter(&data.days, &data.settlements, &data.settings, period);
    let sum = monthly_summary(&data.days, &data.settlements, &data.settings, period);
    let missing = data
        .days
        .values()
        .filter(|d| {
            d.date >= period.0 && d.date <= today && d.status == DayStatus::Missing
        })
        .count();
    let progress_pct = match payload.remaining_minutes {
        Some(rem) => {
            let req = data.settings.required_minutes().max(1);
            (((req - rem).max(0) * 100) / req).min(100)
        }
        None => {
            if payload.in_label.is_empty() { 0 } else { 100 }
        }
    };
    let last_req = data.requests.requests.iter().max_by_key(|r| {
        (
            r.created.unwrap_or(r.first_seen),
            r.date.unwrap_or(r.first_seen),
        )
    });
    let (last_req_text, last_req_detail) = match last_req {
        Some(r) => (
            format!("{} — {}", r.kind.label_ar(), r.status),
            match r.date {
                Some(d) => format!("تاريخ الطلب {d}"),
                None => String::new(),
            },
        ),
        None => ("لسه مفيش طلبات متزامنة".to_string(), String::new()),
    };
    send_cmd(
        "update_widget",
        vec![
            ("in_label", Value::Str(payload.in_label)),
            ("out_label", Value::Str(payload.out_label)),
            ("manual_in", Value::Bool(payload.manual_in)),
            ("headline", Value::Str(payload.headline_ar)),
            ("countdown", Value::Str(payload.countdown_ar)),
            ("countdown_detail", Value::Str(payload.countdown_detail_ar)),
            ("target_epoch_ms", Value::Num(payload.target_epoch_ms as f64)),
            ("status", Value::Str(payload.status_ar)),
            ("progress_pct", Value::Num(progress_pct as f64)),
            (
                "perm_text",
                Value::Str(format!("{perm_remaining} من {perm_total}")),
            ),
            (
                "perm_big_detail",
                Value::Str(match perm_remaining { 0 => "خلصت أذونات الفترة دي".to_string(), 1 => "فاضلك إذن واحد في الفترة دي".to_string(), _ => "فاضلك إذنين في الفترة دي".to_string() }),
            ),
            (
                "perm_detail",
                Value::Str(format!(
                    "استخدمت {perm_used} — كل إذن ساعتين، مرتين في الفترة ({})", period_label_ar(period)
                )),
            ),
            (
                "month_text",
                Value::Str(format!(
                    "حضور {} • تأخير {} • بدون بصمة {}",
                    sum.attendance_days, sum.late_days, missing
                )),
            ),
            (
                "month_chips",
                Value::Str(format!(
                    "حضور {}|تأخير {}|بدون بصمة {}|مأموريات {}|إجازات {}|أذونات {}/{}",
                    sum.attendance_days, sum.late_days, missing,
                    sum.missions, sum.leave_days,
                    sum.permissions_used, sum.permissions_total
                )),
            ),
            (
                "month_detail",
                Value::Str(format!(
                    "مأموريات {} • إجازات {} • أذونات {}/{}",
                    sum.missions, sum.leave_days, sum.permissions_used, sum.permissions_total
                )),
            ),
            ("period_label", Value::Str(period_label_ar(period))),
            ("last_req_text", Value::Str(last_req_text)),
            ("last_req_detail", Value::Str(last_req_detail)),
        ],
    );
}

/// All v2.7 refreshes that follow a data/settings change (forgotten
/// alert + monthly summary + widget). Returns the first save error.
#[cfg(target_os = "android")]
fn refresh_v27(data: &AppData) -> Option<String> {
    let err = refresh_alerts(data);
    let err2 = refresh_monthly_summary(data);
    refresh_widget(data);
    err.or(err2)
}

// ------------------------------------------------------------ bridge (shell -> Rust)

#[cfg(target_os = "android")]
#[derive(Clone, Default, PartialEq)]
struct PermStatus {
    notifications: bool,
    exact_alarm: bool,
    can_install: bool,
    /// v2.7: a biometric / device-credential lock is enrolled.
    biometric: bool,
    known: bool,
}

/// Process any result files the shell dropped; returns true if the UI
/// data changed and should reload.
#[cfg(target_os = "android")]
fn process_bridge(
    message: &mut Signal<String>,
    update: &mut Signal<Option<UpdateInfo>>,
    progress: &mut Signal<String>,
    perm: &mut Signal<PermStatus>,
    update_manual: &mut Signal<bool>,
    update_manual_code: &mut Signal<i64>,
    review: &mut Signal<Option<ReviewState>>,
    req_busy: &mut Signal<String>,
    req_job: &mut Signal<String>,
    guard: &mut Signal<SubmitGuard>,
    locked: &mut Signal<bool>,
    lock_error: &mut Signal<String>,
    tab: &mut Signal<Tab>,
    req_prefill: &mut Signal<Option<RequestPrefill>>,
) -> bool {
    let store = AppStore::device();
    let dir = store.bridge_dir();
    let (today, _, stamp) = today_now();
    let mut changed = false;

    // v2.8 quick-action widget deep link: open the request form
    // prefilled with the kind only. Never submits — Ahmed reviews
    // and confirms in-app exactly as before.
    let deep = dir.join("deep_link.json");
    if let Ok(text) = std::fs::read_to_string(&deep) {
        let _ = std::fs::remove_file(&deep);
        if let Some(v) = basmety::json::parse(&text) {
            if let Some(kind) = RequestKind::from_id(v.str_or("kind", "")) {
                req_prefill.set(Some(RequestPrefill {
                    kind,
                    date: today,
                    attendance: if kind == RequestKind::TimeOff {
                        "بصمة خروج".to_string()
                    } else {
                        String::new()
                    },
                    location: String::new(),
                    reason: String::new(),
                }));
                tab.set(Tab::Requests);
            }
        }
    }

    // v2.8.4 foreground return: the shell writes foreground.json on
    // every MainActivity onResume (native lifecycle — fires even
    // when the WebView was frozen in background). A fresh stamp
    // re-runs the gated auto update check; a stale one (leftover
    // from a killed process) is ignored — startup already checked.
    let foreground = dir.join("foreground.json");
    if let Ok(text) = std::fs::read_to_string(&foreground) {
        let _ = std::fs::remove_file(&foreground);
        if let Some(v) = basmety::json::parse(&text) {
            let ts_ms = v.i64_or("epoch_ms", 0);
            let age_ms = epoch_ms_now() - ts_ms;
            if ts_ms > 0 && (-60_000..=180_000).contains(&age_ms) {
                request_update_check(false);
                send_cmd("net_status", vec![]);
                changed = true;
            }
        }
    }

    // v2.9 backup import picker result + connectivity refresh.
    let import_result = dir.join("import_result.json");
    if let Ok(text) = std::fs::read_to_string(&import_result) {
        let _ = std::fs::remove_file(&import_result);
        if let Some(v) = basmety::json::parse(&text) {
            message.set(v.str_or("msg", "").to_string());
            changed = true;
        }
    }
    if dir.join("net.json").exists() {
        // Reload once per poll is too much; net.json mtime check is
        // skipped — load_data reads it whenever anything else
        // changes, and startup/foreground re-request it.
    }

    // Portal extraction result
    let portal_result = dir.join("portal_result.json");
    if let Ok(text) = std::fs::read_to_string(&portal_result) {
        let _ = std::fs::remove_file(&portal_result);
        if let Some(wrapper) = basmety::json::parse(&text) {
            let payload = wrapper.str_or("payload", "").to_string();
            let result = parse_extract_result(&payload);
            // snapshot diagnostics into the sync log (zero-event scans)
            if result.events.is_empty() {
                if let Ok(snap) = std::fs::read_to_string(dir.join("portal_snapshot.json")) {
                    store.add_diag(DiagEntry {
                        time: stamp.clone(),
                        endpoint: "تشخيص صفحة البوابة".to_string(),
                        ok: false,
                        detail: snap.chars().take(400).collect(),
                    });
                }
            }
            let outcome = apply_sync(&store, &result, today, &stamp);
            // v2.6.2 silent sync: NO toast/card for success, partial
            // or failure. apply_sync already recorded the honest
            // outcome in state (last_sync_error / partial stamp;
            // last-full-sync moves only on a complete sync, old data
            // preserved) and the sync log; the home sync-line shows
            // that status in place and the «آخر مزامنة كاملة»
            // timestamp is the only visible trace of a good sync.
            if let Some(e) = &outcome.save_error {
                store.add_diag(DiagEntry {
                    time: stamp.clone(),
                    endpoint: "مزامنة البصمات".to_string(),
                    ok: false,
                    detail: format!("مقدرناش نحفظ نتيجة المزامنة ({e})"),
                });
            }
            let settings = store.load_settings();
            for (id, title, body) in &outcome.notifications {
                cmd_notify(*id, title, body, &settings, false);
            }
            changed = true;
        }
    }

    // Phase 3 request-job result
    let request_result = dir.join("request_result.json");
    if let Ok(text) = std::fs::read_to_string(&request_result) {
        let _ = std::fs::remove_file(&request_result);
        if let Some(wrapper) = basmety::json::parse(&text) {
            let job_id = wrapper.str_or("jobId", "").to_string();
            // Ignore results from an abandoned job (Ahmed cancelled the
            // wait); a submit result is never ignored while pending.
            let reqs = store.load_requests();
            let pending_job = reqs
                .pending
                .as_ref()
                .map(|p| p.job_id.clone())
                .unwrap_or_default();
            let pending_cancel_job = reqs
                .pending_cancel
                .as_ref()
                .map(|p| p.job_id.clone())
                .unwrap_or_default();
            if job_id == req_job()
                || (!pending_job.is_empty() && job_id == pending_job)
                || (!pending_cancel_job.is_empty() && job_id == pending_cancel_job)
            {
                process_request_result(&wrapper, message, review, req_busy, req_job, guard);
                changed = true;
            }
        }
    }

    // Update check result (critique 26): classify first, record
    // second — the checked-on day stamp moves ONLY on a successful
    // check (record_update_check), never before the fetch and never
    // on failure, so a failed check retries instead of burning the day.
    let update_result = dir.join("update_result.json");
    if let Ok(text) = std::fs::read_to_string(&update_result) {
        let _ = std::fs::remove_file(&update_result);
        UPDATE_IN_FLIGHT_SINCE_SECS.store(0, Ordering::SeqCst);
        if let Some(wrapper) = basmety::json::parse(&text) {
            let body = wrapper.str_or("body", "").to_string();
            let check = classify_update_response(
                wrapper.bool_or("ok", false),
                Some(&body),
                VERSION_CODE,
            );
            let mut st = store.load_state();
            record_update_check(&mut st, &check, today);
            let save_err = store
                .save_state(&st)
                .err()
                .map(|e| save_error_ar("حالة التحقق من التحديث", &e));
            match &check {
                UpdateCheck::Available(info) => {
                    store.add_diag(DiagEntry {
                        time: stamp.clone(),
                        endpoint: "البحث عن آخر تحديث".to_string(),
                        ok: true,
                        detail: format!("يوجد تحديث: {} (code {})", info.version_name, info.version_code),
                    });
                    // A manual check overrides dismissal display
                    // for exactly this version (session-only).
                    if update_manual() {
                        update_manual_code.set(info.version_code);
                    }
                    update.set(Some(info.clone()));
                }
                UpdateCheck::Latest => {
                    store.add_diag(DiagEntry {
                        time: stamp.clone(),
                        endpoint: "البحث عن آخر تحديث".to_string(),
                        ok: true,
                        detail: "لا يوجد تحديث أحدث من النسخة الحالية".to_string(),
                    });
                    update.set(None);
                    update_manual_code.set(0);
                }
                UpdateCheck::Failed(why) => {
                    store.add_diag(DiagEntry {
                        time: stamp.clone(),
                        endpoint: "البحث عن آخر تحديث".to_string(),
                        ok: false,
                        detail: format!("فشل التحقق من التحديث: {why}"),
                    });
                }
            }
            if update_manual() {
                message.set(check.message_ar());
            }
            if let Some(e) = save_err {
                let cur = message();
                message.set(if cur.is_empty() { e } else { format!("{cur} — {e}") });
            }
            update_manual.set(false);
            changed = true;
        }
    }

    // Holidays refresh result
    let holidays_result = dir.join("holidays_result.json");
    if let Ok(_text) = std::fs::read_to_string(&holidays_result) {
        let _ = std::fs::remove_file(&holidays_result);
        let page_path = dir.join("holidays_page.html");
        let html = std::fs::read_to_string(&page_path).unwrap_or_default();
        let _ = std::fs::remove_file(&page_path);
        let parsed = parse_holiday_page(&html);
        if parsed.len() >= 5 {
            let save_err = store
                .save_holidays(&parsed)
                .err()
                .map(|e| save_error_ar("قائمة الإجازات الرسمية", &e));
            let _ = store.save_holiday_meta(
                "presidency.eg — الموقع الرسمي لرئاسة الجمهورية",
                &today.to_string(),
            );
            store.add_diag(DiagEntry {
                time: stamp.clone(),
                endpoint: "تحديث الإجازات الرسمية".to_string(),
                ok: true,
                detail: format!("اتقرت {} إجازة من الموقع الرسمي", parsed.len()),
            });
            message.set(match save_err {
                Some(e) => e,
                None => format!("اتحدّثت الإجازات الرسمية من الموقع الرسمي — {}", fmt_count_ar(parsed.len() as i64, ("إجازة", "إجازتين", "إجازات", "إجازة"))),
            });
        } else {
            store.add_diag(DiagEntry {
                time: stamp.clone(),
                endpoint: "تحديث الإجازات الرسمية".to_string(),
                ok: false,
                detail: format!("الصفحة مرجعتش إجازات كفاية ({} ) — فضلنا على القائمة المدمجة", parsed.len()),
            });
            message.set("مقدرناش نقرا الإجازات من الموقع الرسمي — فضلنا على القائمة المدمجة الموثقة".to_string());
        }
        changed = true;
    }

    // Phase 4 salary-slip result
    let salary_result = dir.join("salary_result.json");
    if let Ok(text) = std::fs::read_to_string(&salary_result) {
        let _ = std::fs::remove_file(&salary_result);
        if let Some(wrapper) = basmety::json::parse(&text) {
            let payload = wrapper.str_or("payload", "").to_string();
            let mut salary = store.load_salary();
            match parse_salary_payload(&payload, today, &stamp) {
                SalaryParse::Slip(slip) => {
                    let label = slip.period_label.clone();
                    if !slip.employee_name.trim().is_empty() {
                        let mut cur = store.load_settings();
                        if cur.portal_name != slip.employee_name {
                            cur.portal_name = slip.employee_name.clone();
                            let _ = store.save_settings(&cur);
                        }
                    }
                    salary.upsert(*slip);
                    salary.last_sync = stamp.clone();
                    salary.last_error = String::new();
                    let save_err = store
                        .save_salary(&salary)
                        .err()
                        .map(|e| save_error_ar("قسيمة المرتب", &e));
                    store.add_diag(DiagEntry {
                        time: stamp.clone(),
                        endpoint: "مزامنة المرتب".into(),
                        ok: true,
                        detail: format!("قسيمة {label} اتزامنت"),
                    });
                    // Silent sync (v2.6.2): no toast; the slip and
                    // «آخر مزامنة» in the salary tab update in place.
                    if let Some(e) = save_err {
                        store.add_diag(DiagEntry {
                            time: stamp.clone(),
                            endpoint: "مزامنة المرتب".into(),
                            ok: false,
                            detail: e,
                        });
                    }
                }
                SalaryParse::Login => {
                    salary.last_error =
                        "جلسة البوابة انتهت — سجّل دخولك في البوابة وبعدين زامن المرتب تاني".into();
                    let save_err = store.save_salary(&salary).err();
                    store.add_diag(DiagEntry {
                        time: stamp.clone(),
                        endpoint: "مزامنة المرتب".into(),
                        ok: false,
                        detail: "صفحة دخول — الجلسة انتهت".into(),
                    });
                    // Silent: error lives in salary.last_error +
                    // sync log, never a popup.
                    if let Some(e) = save_err {
                        store.add_diag(DiagEntry {
                            time: stamp.clone(),
                            endpoint: "مزامنة المرتب".into(),
                            ok: false,
                            detail: save_error_ar("حالة مزامنة المرتب", &e),
                        });
                    }
                }
                SalaryParse::Failed(msg) => {
                    salary.last_error = msg.clone();
                    let save_err = store.save_salary(&salary).err();
                    store.add_diag(DiagEntry {
                        time: stamp.clone(),
                        endpoint: "مزامنة المرتب".into(),
                        ok: false,
                        detail: msg.chars().take(400).collect(),
                    });
                    if let Some(e) = save_err {
                        store.add_diag(DiagEntry {
                            time: stamp.clone(),
                            endpoint: "مزامنة المرتب".into(),
                            ok: false,
                            detail: save_error_ar("حالة مزامنة المرتب", &e),
                        });
                    }
                }
            }
            changed = true;
        }
    }

    // Phase 4 Excel export outcome
    let export_result = dir.join("export_result.json");
    if let Ok(text) = std::fs::read_to_string(&export_result) {
        let _ = std::fs::remove_file(&export_result);
        if let Some(wrapper) = basmety::json::parse(&text) {
            let msg = wrapper.str_or("msg", "").to_string();
            if !msg.is_empty() {
                message.set(msg);
            }
        }
    }

    // Session hint
    if let Ok(text) = std::fs::read_to_string(dir.join("session.json")) {
        if let Some(v) = basmety::json::parse(&text) {
            let hint = v.str_or("hint", "").to_string();
            let mut st = store.load_state();
            if !hint.is_empty() && st.session_hint != hint {
                st.session_hint = hint;
                st.session_hint_at = stamp.clone();
                let _ = store.save_state(&st);
                changed = true;
            }
        }
    }

    // v2.7 app-lock biometric result (shell writes it after a
    // request_biometric command; a stale file is cleared at startup
    // before the auto-request, so this is always a fresh verdict).
    let biometric_result = dir.join("biometric_result.json");
    if let Ok(text) = std::fs::read_to_string(&biometric_result) {
        let _ = std::fs::remove_file(&biometric_result);
        if let Some(v) = basmety::json::parse(&text) {
            if v.bool_or("ok", false) {
                locked.set(false);
                lock_error.set(String::new());
            } else if locked() {
                let err = v.str_or("error", "").trim().to_string();
                lock_error.set(if err.is_empty() {
                    "مقدرناش نتحقق من البصمة — جرّب تاني".to_string()
                } else {
                    format!("مقدرناش نفتح بالبصمة: {err} — جرّب تاني")
                });
            }
        }
    }

    // v2.8.2 saved-login status (username only): rerender Settings
    // when it changes after save/clear.
    {
        use std::sync::Mutex;
        static LAST_CREDS: Mutex<String> = Mutex::new(String::new());
        if let Ok(text) = std::fs::read_to_string(dir.join("creds_status.json")) {
            let mut last = LAST_CREDS.lock().unwrap();
            if *last != text {
                let first = last.is_empty();
                *last = text;
                if !first {
                    changed = true;
                }
            }
        }
    }

    // Permission status
    if let Ok(text) = std::fs::read_to_string(dir.join("perm.json")) {
        if let Some(v) = basmety::json::parse(&text) {
            let p = PermStatus {
                notifications: v.bool_or("notifications", false),
                exact_alarm: v.bool_or("exact_alarm", false),
                can_install: v.bool_or("can_install", false),
                biometric: v.bool_or("biometric", false),
                known: true,
            };
            if perm() != p {
                perm.set(p);
            }
        }
    }

    // Update download progress
    if let Ok(text) = std::fs::read_to_string(dir.join("update_progress.json")) {
        if let Some(v) = basmety::json::parse(&text) {
            let state = v.str_or("state", "");
            let pct = v.i64_or("pct", 0);
            let msg = v.str_or("msg", "");
            let line = match state {
                "downloading" if pct >= 0 => format!("{msg} {pct}%"),
                _ => msg.to_string(),
            };
            if progress() != line {
                progress.set(line);
            }
        }
    }

    // Load warnings accumulated during this poll (corrupt files,
    // backup recovery) are user-visible, never silent (item 7).
    surface_warnings(&store, message);

    changed
}


/// Apply one Phase 3 request-job result from PortalActivity.
/// Submit outcomes are decided here, honestly (critique 3/4/5/6):
/// verified = a NEW row vs the persisted pre-submit snapshot
/// (find_new_submitted) / not-submitted = provably no Apply click,
/// or portal validation alerts + absent from a PROVEN-COMPLETE list /
/// unknown = clicked but unverifiable — never auto-resubmitted.
/// Cancel: clicked != cancelled; only resolve_pending_cancel on a
/// proven-complete after-list gives a verdict. Balances and the
/// last-sync stamp move only on proven-complete reads.
#[cfg(target_os = "android")]
fn process_request_result(
    wrapper: &Value,
    message: &mut Signal<String>,
    review: &mut Signal<Option<ReviewState>>,
    req_busy: &mut Signal<String>,
    req_job: &mut Signal<String>,
    guard: &mut Signal<SubmitGuard>,
) {
    let store = AppStore::device();
    let (today, _, stamp) = today_now();
    let action = wrapper.str_or("action", "").to_string();
    let results: Vec<Value> = wrapper
        .get("results")
        .and_then(|r| r.as_arr())
        .cloned()
        .unwrap_or_default();
    let result_of = |act: &str| -> Option<Value> {
        results
            .iter()
            .find(|r| r.str_or("action", "") == act)
            .and_then(|r| r.get("result").cloned())
    };
    req_busy.set(String::new());
    req_job.set(String::new());

    // Merge any mylist/balances payloads carried by this job, per
    // kind, with completeness proof (critique 3): a complete read
    // replaces its kind; an incomplete one only unions and can never
    // erase stored requests. Balances merge only from complete reads
    // (a balances-page read counts complete only when it is ok, on
    // the right form page, and actually carries balances).
    let mut req = store.load_requests();
    // v2.9: snapshot statuses so a real change after sync can notify
    // (smart notifications only — no change, no noise).
    let old_statuses: std::collections::BTreeMap<String, String> = req
        .requests
        .iter()
        .map(|r| (r.key(), r.status.clone()))
        .collect();
    let mut complete_kinds: Vec<RequestKind> = Vec::new();
    let mut incomplete: Vec<String> = Vec::new();
    let mut login_seen = false;
    for entry in &results {
        let Some(result) = entry.get("result") else { continue };
        match entry.str_or("action", "") {
            "mylist" => match parse_mylist_read(result, today) {
                Ok(read) => {
                    if read.complete {
                        if !complete_kinds.contains(&read.kind) {
                            complete_kinds.push(read.kind);
                        }
                        merge_balances(&mut req.balances, read.balances.clone());
                    } else {
                        incomplete.push(format!(
                            "قائمة {} مش كاملة ({}){}",
                            read.kind.label_ar(),
                            if read.reasons.is_empty() {
                                "مفيش إثبات اكتمال".to_string()
                            } else {
                                read.reasons.join("؛ ")
                            },
                            if read.diagnostics.is_empty() {
                                String::new()
                            } else {
                                format!(" — {}", read.diagnostics)
                            }
                        ));
                    }
                    req.requests = merge_requests_safe(&req.requests, &read);
                }
                Err(e) => {
                    if e == "LOGIN_PAGE" {
                        login_seen = true;
                    } else {
                        incomplete.push(format!("قائمة ما اتقرتش ({e})"));
                    }
                }
            },
            "balances" => {
                let kind = RequestKind::from_id(entry.str_or("kind", ""))
                    .or_else(|| RequestKind::from_id(result.str_or("kind", "")));
                if result.str_or("error", "") == "LOGIN_PAGE" {
                    login_seen = true;
                } else {
                    let url = result.str_or("url", "");
                    let on_form_page = kind
                        .map(|k| url.contains(k.form_path()))
                        .unwrap_or(false);
                    let fresh = result
                        .get("balances")
                        .map(parse_balances_value)
                        .unwrap_or_default();
                    if result.bool_or("ok", false) && on_form_page && !fresh.is_empty() {
                        merge_balances(&mut req.balances, fresh);
                    } else {
                        let diag = diagnostics_summary(result);
                        incomplete.push(format!(
                            "أرصدة {} ما اتأكدتش من صفحة النموذج{}",
                            kind.map(|k| k.label_ar()).unwrap_or("الطلبات"),
                            if diag.is_empty() {
                                String::new()
                            } else {
                                format!(" — {diag}")
                            }
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    // A requests sync is proven-complete only when ALL THREE kinds
    // read complete with no incomplete/login residue.
    let all_kinds_complete = RequestKind::all()
        .iter()
        .all(|k| complete_kinds.contains(k))
        && incomplete.is_empty()
        && !login_seen;

    // Persist helper: critical save errors are user-visible and are
    // appended to whatever verdict message was set (critique 7).
    let save_req = |req: &RequestsData, message: &mut Signal<String>| -> bool {
        match store.save_requests(req) {
            Ok(()) => true,
            Err(e) => {
                let err = save_error_ar("بيانات الطلبات", &e);
                let cur = message();
                message.set(if cur.is_empty() {
                    err
                } else {
                    format!("{cur} — {err}")
                });
                false
            }
        }
    };

    match action.as_str() {
        "requests_sync" => {
            // Resolve a pending submit/cancel against this sync when
            // its kind read proven-complete.
            let mut resolution: Option<String> = None;
            if let Some(p) = req.pending.clone() {
                if complete_kinds.contains(&p.draft.kind) {
                    let found = req
                        .submit_snapshot
                        .as_ref()
                        .and_then(|snap| find_new_submitted(&req.requests, &p.draft, snap))
                        .cloned();
                    if let Some(row) = found {
                        req.pending = None;
                        req.submit_snapshot = None;
                        let mut g = guard();
                        g.mark_outcome(SubmitOutcome::Verified);
                        guard.set(g);
                        review.set(None);
                        resolution = Some(format!(
                            "اتأكدنا من القائمة — طلبك {} بتاريخ {} وحالته «{}» موجود فعلًا، ما تقدّمش تاني",
                            row.title_ar(),
                            row.date.map(|d| d.to_string()).unwrap_or_default(),
                            row.status
                        ));
                        mark_entered_on_system(&store, &p.draft);
                    } else {
                        // Complete list, not found: outcome stays
                        // unknown, but acknowledgement unlocks.
                        if let Some(pp) = req.pending.as_mut() {
                            pp.phase = "unknown".into();
                        }
                        let mut g = guard();
                        if g.phase == SubmitPhase::Submitting {
                            g.mark_outcome(SubmitOutcome::Unknown);
                        }
                        if g.phase == SubmitPhase::Unknown {
                            g.mark_list_synced();
                        }
                        guard.set(g);
                    }
                }
            }
            if req.pending_cancel.is_some() {
                let pc_kind = req.pending_cancel.as_ref().map(|c| c.kind);
                if let Some(kind) = pc_kind {
                    if complete_kinds.contains(&kind) {
                        let rows = req.requests.clone();
                        let verdict = req.resolve_pending_cancel(&rows, true);
                        resolution = Some(match verdict {
                            CancelVerify::VerifiedGone | CancelVerify::VerifiedCancelled => {
                                "اتأكدنا من القائمة — الطلب اللي لغيته مش موجود/ملغي فعلًا".to_string()
                            }
                            CancelVerify::StillPresent => {
                                "تحذير: الطلب اللي حاولت تلغيه لسه ظاهر في القائمة — الإلغاء ما تمش، جرّب من البوابة".to_string()
                            }
                            CancelVerify::Unproven => {
                                "نتيجة الإلغاء لسه مش معروفة — زامن تاني واتأكد من القائمة".to_string()
                            }
                        });
                    }
                }
            }
            if login_seen && complete_kinds.is_empty() {
                req.last_error =
                    "جلسة البوابة انتهت — سجّل دخولك في البوابة وبعدين زامن الطلبات تاني".into();
                req.last_error_details = String::new();
                // Silent sync: last_error + diag only, no popup.
                store.add_diag(DiagEntry {
                    time: stamp.clone(),
                    endpoint: "مزامنة الطلبات".into(),
                    ok: false,
                    detail: "صفحة دخول — الجلسة انتهت".into(),
                });
            } else if all_kinds_complete {
                // Stamp + clear error ONLY on a proven-complete sync.
                req.last_sync = stamp.clone();
                req.last_error = String::new();
                req.last_error_details = String::new();
                let open = req.requests.iter().filter(|r| is_open_status(&r.status)).count();
                // Silent sync: no success toast. A pending
                // submit/cancel resolution verdict still surfaces —
                // that is a safety outcome Ahmed asked to verify,
                // not sync noise.
                if let Some(res) = resolution {
                    message.set(res);
                }
                store.add_diag(DiagEntry {
                    time: stamp.clone(),
                    endpoint: "مزامنة الطلبات".into(),
                    ok: true,
                    detail: format!("{} طلب، {open} مفتوح (قراءة كاملة مثبتة)", req.requests.len()),
                });
                // Complete sync while Unknown unlocks acknowledgement.
                let mut g = guard();
                if g.phase == SubmitPhase::Unknown {
                    g.mark_list_synced();
                    guard.set(g);
                }
            } else {
                // Partial: merged what was read, but the last-full
                // stamp does not move and the error stays visible.
                let mut reasons = incomplete.clone();
                if login_seen {
                    reasons.push("جلسة البوابة انتهت في النص".to_string());
                }
                for kind in RequestKind::all() {
                    if !complete_kinds.contains(&kind)
                        && !reasons.iter().any(|r| r.contains(kind.label_ar()))
                    {
                        reasons.push(format!("قائمة {} ما اتقرتش كاملة", kind.label_ar()));
                    }
                }
                // User sees ONE short line; the diagnostic detail
                // lives behind «تفاصيل» and in the sync log.
                req.last_error =
                    "المزامنة ما كملتش — بياناتك القديمة زي ما هي. جرّب تاني.".into();
                req.last_error_details = reasons.join("؛ ");
                // Silent sync: partial error stays in
                // req.last_error/details + diag (shown in place on
                // the requests tab), never a popup card.
                if let Some(res) = resolution {
                    message.set(res);
                }
                store.add_diag(DiagEntry {
                    time: stamp.clone(),
                    endpoint: "مزامنة الطلبات".into(),
                    ok: false,
                    detail: format!(
                        "مزامنة جزئية للطلبات: {}",
                        req.last_error_details
                    ),
                });
            }
            if save_req(&req, message) {
                // v2.9 status-change notification (quiet-hours aware
                // inside cmd_notify; deduped by old->new transition).
                if all_kinds_complete {
                    let settings = store.load_settings();
                    for r in &req.requests {
                        if let Some(old) = old_statuses.get(&r.key()) {
                            if old != &r.status {
                                cmd_notify(
                                    9300 + (r.key().bytes().map(|b| b as i32).sum::<i32>() % 90),
                                    "حالة طلبك اتغيرت",
                                    &format!(
                                        "{} بتاريخ {} بقت «{}»",
                                        r.title_ar(),
                                        r.date.map(|d| d.to_string()).unwrap_or_default(),
                                        status_display_ar(&r.status)
                                    ),
                                    &settings,
                                    false,
                                );
                            }
                        }
                    }
                }
                if let Some(e) = fire_open_reminders(&load_data()) {
                    store.add_diag(DiagEntry {
                        time: stamp.clone(),
                        endpoint: "تذكير الطلبات المفتوحة".into(),
                        ok: false,
                        detail: e,
                    });
                }
            }
        }
        "prepare" => {
            let Some(current) = review() else {
                save_req(&req, message);
                return;
            };
            let result = result_of("prepare").unwrap_or(Value::Null);
            let mut outcome = parse_prepare_result(&result.to_string_compact(), &current.draft);
            // Balances only from a proven (ok) form read.
            if outcome.ok {
                merge_balances(&mut req.balances, outcome.balances.clone());
            }
            save_req(&req, message);
            let expected = result.get("readback").cloned().unwrap_or(Value::Null);
            if outcome.ok {
                let mut g = guard();
                match g.mark_prepared(&wrapper.str_or("jobId", "")) {
                    Ok(()) => {
                        guard.set(g);
                        message.set("النموذج اتفحص واتملا واتقرا راجع — راجع القيم ودوس تأكيد التقديم لو صح".into());
                    }
                    Err(e) => {
                        outcome.ok = false;
                        outcome.blockers.push(e.clone());
                        message.set(e);
                    }
                }
            } else {
                let mut g = guard();
                g.cancel_prepared();
                guard.set(g);
                message.set("في حاجة وقفت التقديم قبل ما يتبعت — شوف شاشة المراجعة".into());
            }
            review.set(Some(ReviewState {
                draft: current.draft,
                outcome,
                expected,
                ready: true,
            }));
        }
        "submit" => {
            let pending = req.pending.clone();
            let draft = pending
                .as_ref()
                .map(|p| p.draft.clone())
                .or_else(|| review().map(|r| r.draft));
            let snapshot = req.submit_snapshot.clone();
            let submit = result_of("submit").unwrap_or(Value::Null);
            let submitted = submit.bool_or("submitted", wrapper.bool_or("applyClicked", false));
            let alerts: Vec<String> = submit
                .get("alerts")
                .and_then(|a| a.as_arr())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let outcome_text = submit.str_or("outcome", "").to_string();
            let mut g = guard();
            match draft {
                None => {
                    message.set("نتيجة تقديم من غير طلب معروف — زامن الطلبات واتأكد من القائمة".into());
                }
                Some(draft) => {
                    // Verified ONLY by a genuinely new row vs the
                    // persisted snapshot — an old identical request
                    // never verifies (critique 4). No snapshot (legacy
                    // pending) means no verification is possible.
                    let found = snapshot
                        .as_ref()
                        .and_then(|snap| find_new_submitted(&req.requests, &draft, snap))
                        .cloned();
                    let list_complete = complete_kinds.contains(&draft.kind);
                    if let Some(row) = found {
                        req.pending = None;
                        req.submit_snapshot = None;
                        g.mark_outcome(SubmitOutcome::Verified);
                        review.set(None);
                        message.set(format!(
                            "اتقدّم واتأكدنا من القائمة — {} بتاريخ {} وحالته «{}»",
                            row.title_ar(),
                            row.date.map(|d| d.to_string()).unwrap_or_default(),
                            row.status
                        ));
                        store.add_diag(DiagEntry {
                            time: stamp.clone(),
                            endpoint: "تقديم طلب".into(),
                            ok: true,
                            detail: format!("اتأكد في القائمة (صف جديد): {}", draft.summary_ar()),
                        });
                        if let Some(e) = mark_entered_on_system(&store, &draft) {
                            let cur = message();
                            message.set(format!("{cur} — {e}"));
                        }
                    } else if !submitted {
                        // Provably no Apply click: safe to retry.
                        req.pending = None;
                        req.submit_snapshot = None;
                        g.mark_outcome(SubmitOutcome::NotSubmitted);
                        let fill = submit.get("fill").cloned().unwrap_or(Value::Null);
                        let outcome = parse_prepare_result(&fill.to_string_compact(), &draft);
                        let why = if outcome.blockers.is_empty() {
                            "البوابة ما قبلتش الملء".to_string()
                        } else {
                            outcome.blockers.join("؛ ")
                        };
                        message.set(format!(
                            "الطلب ما اتقدّمش (Apply ما اتداسش) — {why}. عدّل وجرّب تاني براحتك."
                        ));
                        store.add_diag(DiagEntry {
                            time: stamp.clone(),
                            endpoint: "تقديم طلب".into(),
                            ok: false,
                            detail: format!("ما اتقدّمش: {why}"),
                        });
                    } else if outcome_text == "stayed-with-alerts"
                        && !alerts.is_empty()
                        && list_complete
                    {
                        // Portal validation alerts AND absent from a
                        // PROVEN-COMPLETE list: not submitted.
                        req.pending = None;
                        req.submit_snapshot = None;
                        g.mark_outcome(SubmitOutcome::NotSubmitted);
                        message.set(format!(
                            "البوابة رفضت الطلب وما ظهرش في القائمة الكاملة — رسالتها: {}",
                            alerts.join("؛ ")
                        ));
                        store.add_diag(DiagEntry {
                            time: stamp.clone(),
                            endpoint: "تقديم طلب".into(),
                            ok: false,
                            detail: format!("رفض من البوابة: {}", alerts.join("؛ ")),
                        });
                    } else {
                        // Clicked but unverifiable (incl. alerts with
                        // an incomplete list): honest unknown.
                        if let Some(p) = req.pending.as_mut() {
                            p.phase = "unknown".into();
                        }
                        g.mark_outcome(SubmitOutcome::Unknown);
                        message.set(
                            "دوسنا Apply بس مقدرناش نتأكد من القائمة — النتيجة مش معروفة. \
                             ما تقدّمش تاني؛ زامن الطلبات أو افتح قائمة البوابة واتأكد بنفسك الأول."
                                .into(),
                        );
                        store.add_diag(DiagEntry {
                            time: stamp.clone(),
                            endpoint: "تقديم طلب".into(),
                            ok: false,
                            detail: format!("نتيجة مجهولة بعد Apply: {}", draft.summary_ar()),
                        });
                    }
                }
            }
            guard.set(g);
            save_req(&req, message);
        }
        "cancel" => {
            let cancel = result_of("cancel").unwrap_or(Value::Null);
            // Explicit clicked flag only: a missing result (timeout)
            // is NOT proof that nothing was clicked.
            let clicked_explicit = cancel
                .get("clicked")
                .and_then(|v| v.as_bool())
                .or_else(|| wrapper.get("cancelClicked").and_then(|v| v.as_bool()));
            let error = cancel.str_or("error", "").to_string();
            let kind = req
                .pending_cancel
                .as_ref()
                .map(|c| c.kind)
                .or_else(|| {
                    results
                        .first()
                        .and_then(|r| RequestKind::from_id(r.str_or("kind", "")))
                })
                .unwrap_or(RequestKind::BusinessTrip);
            match clicked_explicit {
                Some(false) => {
                    // Provably no cancel click: nothing happened.
                    req.pending_cancel = None;
                    message.set(match error.as_str() {
                        "NO_CANCEL_ACTION" => format!(
                            "مفيش زر إلغاء ظاهر للطلب ده في قائمة البوابة — الإلغاء من البوابة نفسها: {}",
                            kind.list_url()
                        ),
                        "ROW_AMBIGUOUS" => {
                            "لقينا أكتر من طلب مطابق في القائمة — ما لغيناش حاجة عشان ما نغلطش. الغيه من البوابة بنفسك.".into()
                        }
                        "ROW_NOT_FOUND" => {
                            "الطلب مش ظاهر في القائمة دلوقتي — زامن الطلبات واتأكد".into()
                        }
                        "LOGIN_PAGE" => "جلسة البوابة انتهت — سجّل دخولك وجرّب تاني".into(),
                        _ => "الإلغاء ما تمش — ما اتداسش أي زر إلغاء".into(),
                    });
                }
                Some(true) => {
                    // Clicked != cancelled: verdict only from the
                    // after-list, proven-complete or not at all.
                    if req.pending_cancel.is_some() {
                        let after_complete = complete_kinds.contains(&kind);
                        let rows = req.requests.clone();
                        let verdict = req.resolve_pending_cancel(&rows, after_complete);
                        message.set(match verdict {
                            CancelVerify::VerifiedGone => {
                                "اتلغى واتأكدنا من القائمة الكاملة — الطلب مش موجود خلاص".into()
                            }
                            CancelVerify::VerifiedCancelled => {
                                "اتلغى واتأكدنا من القائمة الكاملة — حالة الطلب بقت ملغي".into()
                            }
                            CancelVerify::StillPresent => {
                                "تحذير: اتداس إلغاء بس الطلب لسه ظاهر في القائمة الكاملة — الإلغاء ما تمش، جرّب من البوابة بنفسك".into()
                            }
                            CancelVerify::Unproven => {
                                "اتداس إلغاء بس مقدرناش نقرا القائمة كاملة بعدها — النتيجة مش معروفة، زامن الطلبات واتأكد بنفسك قبل أي محاولة تانية".into()
                            }
                        });
                        store.add_diag(DiagEntry {
                            time: stamp.clone(),
                            endpoint: "إلغاء طلب".into(),
                            ok: matches!(
                                verdict,
                                CancelVerify::VerifiedGone | CancelVerify::VerifiedCancelled
                            ),
                            detail: format!("حكم الإلغاء بعد قراءة القائمة: {verdict:?}"),
                        });
                    } else {
                        message.set(
                            "اتداس إلغاء بس مفيش سجل إلغاء معلّق نقارن بيه — زامن الطلبات واتأكد من حالة الطلب بنفسك".into(),
                        );
                    }
                }
                None => {
                    // No explicit clicked proof: keep the pending
                    // cancel as unknown, never claim either way.
                    if let Some(pc) = req.pending_cancel.as_mut() {
                        pc.phase = "unknown".into();
                    }
                    message.set(
                        "مقدرناش نعرف الإلغاء اتداس ولا لأ — النتيجة مش معروفة. زامن الطلبات واتأكد من حالة الطلب قبل أي محاولة تانية.".into(),
                    );
                }
            }
            save_req(&req, message);
        }
        _ => {
            save_req(&req, message);
        }
    }
}

#[cfg(target_os = "android")]
fn merge_balances(into: &mut Vec<Balance>, fresh: Vec<Balance>) {
    for b in fresh {
        if let Some(existing) = into.iter_mut().find(|x| x.name == b.name) {
            *existing = b;
        } else {
            into.push(b);
        }
    }
    sort_balances(into);
}

/// After a verified submit: mark the settlement entered-on-system and
/// classify a missing whole day (مأمورية/إجازة) if it was unclassified.
/// Returns a user-visible save error, if any.
#[cfg(target_os = "android")]
fn mark_entered_on_system(store: &AppStore, draft: &RequestDraft) -> Option<String> {
    let Some(date) = draft.date_parsed() else { return None };
    let mut err: Option<String> = None;
    let mut settlements = store.load_settlements();
    if let Some(s) = settlements.get_mut(&date) {
        s.entered_on_system = true;
        if let Err(e) = store.save_settlements(&settlements) {
            err = Some(save_error_ar("علامة «دخلته على السيستم»", &e));
        }
    }
    let whole_day = (draft.kind == RequestKind::BusinessTrip && draft.attendance == "يوم")
        || draft.kind == RequestKind::Leave;
    if whole_day {
        let mut days = store.load_days();
        if let Some(rec) = days.get_mut(&date) {
            if rec.in_time.is_none() && rec.classification_type.is_none() {
                rec.classification_type = Some(match draft.kind {
                    RequestKind::BusinessTrip => "مأمورية".to_string(),
                    _ => leave_type_ar(&draft.type_text),
                });
                rec.classification_note = if draft.location.trim().is_empty() {
                    None
                } else {
                    Some(draft.location.trim().to_string())
                };
                rec.status = if draft.kind == RequestKind::BusinessTrip {
                    DayStatus::Mission
                } else {
                    DayStatus::Leave
                };
                if let Err(e) = store.save_days(&days) {
                    err = Some(save_error_ar("تصنيف اليوم بعد التقديم", &e));
                }
            }
        }
    }
    err
}

/// Generate the Excel export in Rust, write it to files/exports/,
/// and hand it to the shell share/save flow.
#[cfg(target_os = "android")]
fn do_export(data: &AppData, period: (Date, Date), mode: &str, message: &mut Signal<String>) {
    let (today, _, stamp) = today_now();
    let bytes = build_export(
        &data.days,
        &data.settlements,
        &data.settings,
        period,
        today,
        &data.requests.requests,
        &data.salary.slips,
        &stamp,
    );
    let store = AppStore::device();
    let dir = store.exports_dir();
    let _ = std::fs::create_dir_all(&dir);
    let filename = export_filename(period);
    match std::fs::write(dir.join(&filename), &bytes) {
        Ok(()) => {
            store.add_diag(DiagEntry {
                time: stamp,
                endpoint: "تصدير إكسل".into(),
                ok: true,
                detail: format!("{filename} ({} بايت) — وضع {mode}", bytes.len()),
            });
            send_cmd(
                "export_file",
                vec![
                    ("filename", Value::Str(filename)),
                    (
                        "mime",
                        Value::Str(
                            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                                .to_string(),
                        ),
                    ),
                    ("mode", Value::Str(mode.to_string())),
                ],
            );
            message.set(if mode == "save" {
                "اختر مكان حفظ ملف الإكسل…".to_string()
            } else {
                "بيتجهّز ملف الإكسل للمشاركة…".to_string()
            });
        }
        Err(e) => message.set(format!("مقدرناش نكتب ملف الإكسل: {e}")),
    }
}

/// v2.7 PDF export: attendance + settlement for the period only —
/// build_month_pdf takes no salary data, so unlike the Excel export
/// there is no salary warning to confirm; the UI says so plainly.
#[cfg(target_os = "android")]
fn do_export_pdf(data: &AppData, period: (Date, Date), mode: &str, message: &mut Signal<String>) {
    let (_, _, stamp) = today_now();
    let label = period_label_ar(period);
    let bytes = build_month_pdf(&data.days, &data.settlements, &data.settings, period, &label);
    let store = AppStore::device();
    let dir = store.exports_dir();
    let _ = std::fs::create_dir_all(&dir);
    let filename = pdf_filename(period);
    match std::fs::write(dir.join(&filename), &bytes) {
        Ok(()) => {
            store.add_diag(DiagEntry {
                time: stamp,
                endpoint: "تصدير PDF".into(),
                ok: true,
                detail: format!("{filename} ({} بايت) — وضع {mode}", bytes.len()),
            });
            send_cmd(
                "export_file",
                vec![
                    ("filename", Value::Str(filename)),
                    ("mime", Value::Str("application/pdf".to_string())),
                    ("mode", Value::Str(mode.to_string())),
                ],
            );
            message.set(if mode == "save" {
                "اختر مكان حفظ ملف الـPDF…".to_string()
            } else {
                "بيتجهّز ملف الـPDF للمشاركة…".to_string()
            });
        }
        Err(e) => message.set(format!("مقدرناش نكتب ملف الـPDF: {e}")),
    }
}

/// Startup: permission status, throttled update check, auto-sync on
/// open when the portal session is alive (approved behaviour; only
/// when the last sync is stale so opening the app to glance at today
/// does not flash the portal every time), reminder scheduling.
#[cfg(target_os = "android")]
fn startup(data: &AppData, message: &mut Signal<String>) {
    send_cmd("net_status", vec![]);
    // v2.9: fresh installs skip «ما الجديد» (nothing is "new" yet);
    // updaters (last_seen older but non-zero, or legacy state with
    // data) see it once. Legacy: state exists but field absent = 0
    // with sync history -> treat as updater by stamping code-1.
    {
        let store0 = AppStore::device();
        let mut st0 = store0.load_state();
        if st0.last_seen_version_code == 0 {
            st0.last_seen_version_code = if st0.last_sync.is_empty() {
                VERSION_CODE
            } else {
                VERSION_CODE - 1
            };
            let _ = store0.save_state(&st0);
        }
    }
    send_cmd("perm_status", vec![]);
    send_cmd("creds_status", vec![]);
    // v2.7: a biometric verdict from a previous run must never
    // unlock this one; clear it before App auto-requests a fresh one.
    let _ = std::fs::remove_file(
        AppStore::device().bridge_dir().join("biometric_result.json"),
    );
    // v2.7 hourly silent background sync (shell-side schedule).
    send_cmd(
        "schedule_bg_sync",
        vec![("enabled", Value::Bool(data.settings.bg_sync_enabled))],
    );
    let store = AppStore::device();
    let (today, now_mins, stamp) = today_now();

    // Phase 4 one-time Kotlin data migration (read-only originals).
    if let Some(report) = run_migration_once(&store, &stamp) {
        if !report.employee_name.trim().is_empty() {
            let mut cur = store.load_settings();
            if cur.portal_name.is_empty() {
                cur.portal_name = report.employee_name.clone();
                let _ = store.save_settings(&cur);
            }
        }
        if !report.imported.is_empty() {
            message.set(report.summary_ar());
        }
        store.add_diag(DiagEntry {
            time: stamp.clone(),
            endpoint: "ترحيل بيانات النسخة القديمة".into(),
            ok: true,
            detail: format!(
                "اترحّل: {} | اتخطى: {}",
                report.imported.join("؛ "),
                report.skipped.join("؛ ")
            ),
        });
    }

    // v2.7.1 (Ahmed: «اول ما اليوزر يفتح البرنامج يدور على تحميل
    // تحديث لو فيه»): check on EVERY app open, silently. No update /
    // offline / failure = no banner, no error message (process_bridge
    // only surfaces failures for the manual settings button).
    request_update_check(false);

    // auto-sync on open if session alive and data stale (>60 min
    // since the last FULL sync — a partial attempt does not count)
    let full_sync = if data.state.last_full_sync.is_empty() {
        &data.state.last_sync
    } else {
        &data.state.last_full_sync
    };
    let last_sync_date = Date::parse(full_sync);
    let last_sync_mins = parse_hm(full_sync).unwrap_or(0);
    let stale = match last_sync_date {
        None => true,
        Some(d) if d < today => true,
        Some(_) => now_mins - last_sync_mins > 60,
    };
    if data.settings.auto_sync && data.state.session_hint == "alive" && stale {
        // Silent (v2.6.2): hidden portal window, no message at all;
        // data + «آخر مزامنة كاملة» just update in place.
        cmd_open_portal("sync");
    }

    // Deferred notifications first (due + outside quiet hours),
    // then issue notifications planned at the real clock: inside
    // quiet hours they defer in persisted state, never swallow
    // (critique 25). Persist before posting.
    let mut startup_errors: Vec<String> = Vec::new();
    if let Some(e) = flush_deferred_notifications() {
        startup_errors.push(e);
    }
    let mut st = store.load_state();
    let notes =
        plan_issue_notifications_at(&data.days, &data.settings, today, now_mins, &mut st);
    if let Err(e) = store.save_state(&st) {
        startup_errors.push(save_error_ar("حالة التنبيهات", &e));
    } else {
        for (id, title, body) in &notes {
            cmd_notify(*id, title, body, &data.settings, false);
        }
    }

    if let Some(e) = refresh_reminder(data) {
        startup_errors.push(e);
    }
    if let Some(e) = refresh_v27(data) {
        startup_errors.push(e);
    }
    if let Some(e) = fire_open_reminders(data) {
        startup_errors.push(e);
    }

    // A persisted pending submit/cancel from a previous launch is an
    // unknown outcome — surface it on launch, never auto-retry
    // (critique 5/6).
    let reqs = store.load_requests();
    let mut pending_notes: Vec<String> = Vec::new();
    if let Some(p) = &reqs.pending {
        pending_notes.push(format!(
            "تحذير: في تقديم نتيجته مش معروفة ({}) — ما تقدّمش تاني قبل ما تزامن الطلبات وتتأكد من القائمة",
            p.draft.summary_ar()
        ));
    }
    if reqs.pending_cancel.is_some() {
        pending_notes.push(
            "تحذير: في إلغاء طلب نتيجته مش معروفة — زامن الطلبات واتأكد من حالة الطلب قبل أي محاولة إلغاء تانية"
                .to_string(),
        );
    }
    let extra: Vec<String> = pending_notes.into_iter().chain(startup_errors).collect();
    if !extra.is_empty() {
        let cur = message();
        message.set(if cur.is_empty() {
            extra.join(" — ")
        } else {
            format!("{cur} — {}", extra.join(" — "))
        });
    }
    surface_warnings(&store, message);
    let _ = stamp;
}

// ------------------------------------------------------------ shared UI helpers

#[cfg(target_os = "android")]
const WEEKDAYS_AR: [&str; 7] = [
    "الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت", "الأحد",
];

#[cfg(target_os = "android")]
fn date_label_ar(date: Date) -> String {
    format!(
        "{} {} {} {}",
        WEEKDAYS_AR[date.weekday() as usize],
        date.day,
        MONTHS_AR[(date.month - 1) as usize],
        date.year
    )
}

/// Period jump dropdown options: current period + previous 11.
#[cfg(target_os = "android")]
fn period_options(settings: &Settings, today: Date) -> Vec<(i32, String)> {
    let mut period = period_containing(today, settings);
    let mut out = Vec::new();
    for i in 0..12 {
        out.push((-i, period_label_ar(period)));
        period = period_previous(period, settings);
    }
    out
}

/// Dropdown calendar date picker (Ahmed, 22 Dec 2026: «كل التواريخ
/// دروب داون كاليندر»). Tap the field -> calendar dropdown with Arabic
/// month names, week starting Saturday, today + selected highlighted,
/// month/year dropdowns and prev/next month navigation. The stored
/// value stays ISO YYYY-MM-DD exactly as before.
#[cfg(target_os = "android")]
#[component]
fn DatePicker(
    id: &'static str,
    mut value: Signal<String>,
    today: Date,
    placeholder: &'static str,
    allow_clear: bool,
) -> Element {
    let mut open = use_signal(|| false);
    let initial = Date::parse(&value()).unwrap_or(today);
    let mut view_year = use_signal(|| initial.year);
    let mut view_month = use_signal(|| initial.month);
    let selected = Date::parse(&value());
    let (vy, vm) = (view_year(), view_month());
    let first = Date { year: vy, month: vm, day: 1 };
    // Week starts Saturday: Sat(weekday 5) -> column 0.
    let lead = (first.weekday() + 2) % 7;
    let dim = Date::days_in_month(vy, vm);
    let mut cells: Vec<Option<u32>> = (0..lead).map(|_| None).collect();
    cells.extend((1..=dim).map(Some));
    let label = match selected {
        Some(d) => date_label_ar(d),
        None => placeholder.to_string(),
    };
    let shift_month = move |mut vy_s: Signal<i32>, mut vm_s: Signal<u32>, delta: i32| {
        let total = vy_s() * 12 + (vm_s() as i32 - 1) + delta;
        vy_s.set(total.div_euclid(12));
        vm_s.set((total.rem_euclid(12) + 1) as u32);
    };
    rsx! {
        div { class: "datepicker",
            button {
                id: "{id}",
                class: "date-field",
                aria_haspopup: "dialog",
                aria_expanded: if open() { "true" } else { "false" },
                onclick: move |_| {
                    if !open() {
                        let base = Date::parse(&value()).unwrap_or(today);
                        view_year.set(base.year);
                        view_month.set(base.month);
                    }
                    open.set(!open());
                },
                span { class: if selected.is_some() { "date-val" } else { "date-ph" }, "{label}" }
                span { class: "date-chev", if open() { "▴" } else { "▾" } }
            }
            if open() {
                div { class: "cal", role: "dialog", aria_label: "اختيار التاريخ",
                    div { class: "cal-head",
                        button { class: "cal-nav", aria_label: "الشهر اللي قبله",
                            onclick: move |_| shift_month(view_year, view_month, -1), "›" }
                        select { class: "cal-sel", aria_label: "الشهر",
                            onchange: move |e| {
                                if let Ok(m) = e.value().parse::<u32>() { view_month.set(m); }
                            },
                            for m in 1..=12u32 {
                                option { value: "{m}", selected: m == vm, "{MONTHS_AR[(m - 1) as usize]}" }
                            }
                        }
                        select { class: "cal-sel cal-year", aria_label: "السنة",
                            onchange: move |e| {
                                if let Ok(y) = e.value().parse::<i32>() { view_year.set(y); }
                            },
                            for y in (today.year - 20)..=(today.year + 5) {
                                option { value: "{y}", selected: y == vy, "{y}" }
                            }
                        }
                        button { class: "cal-nav", aria_label: "الشهر اللي بعده",
                            onclick: move |_| shift_month(view_year, view_month, 1), "‹" }
                    }
                    div { class: "cal-grid cal-dow",
                        for dow in ["السبت", "الأحد", "الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة"] {
                            span { "{dow}" }
                        }
                    }
                    div { class: "cal-grid",
                        for cell in cells {
                            match cell {
                                None => rsx! { span { class: "cal-empty" } },
                                Some(day) => {
                                    let d = Date { year: vy, month: vm, day };
                                    let cls = if Some(d) == selected {
                                        "cal-day sel"
                                    } else if d == today {
                                        "cal-day today"
                                    } else {
                                        "cal-day"
                                    };
                                    rsx! {
                                        button { class: "{cls}",
                                            aria_label: "{date_label_ar(d)}",
                                            aria_pressed: if Some(d) == selected { "true" } else { "false" },
                                            onclick: move |_| {
                                                value.set(d.to_string());
                                                open.set(false);
                                            },
                                            "{day}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "cal-foot",
                        button { class: "btn ghost", onclick: move |_| {
                            value.set(today.to_string());
                            open.set(false);
                        }, "النهاردة" }
                        if allow_clear {
                            button { class: "btn ghost", onclick: move |_| {
                                value.set(String::new());
                                open.set(false);
                            }, "مسح" }
                        }
                        button { class: "btn ghost", onclick: move |_| open.set(false), "إغلاق" }
                    }
                }
            }
        }
    }
}

/// Compact duration for stat chips: «112 س» / «3 س 20 د» / «45 د».
/// Western digits everywhere (one numeral system, per critique).
#[cfg(target_os = "android")]
fn fmt_minutes_short(m: i32) -> String {
    let a = m.abs();
    let (h, mm) = (a / 60, a % 60);
    if h > 0 && mm > 0 {
        format!("{h} س {mm} د")
    } else if h > 0 {
        format!("{h} س")
    } else {
        format!("{mm} د")
    }
}

/// Portal status display: literal «فتح»/open/pending means the request
/// is submitted and awaiting a decision -> «قيد المراجعة». The raw
/// portal status stays in data and is shown alongside when different.
#[cfg(target_os = "android")]
fn status_display_ar(status: &str) -> String {
    if is_open_status(status) {
        "قيد المراجعة".to_string()
    } else {
        status.trim().to_string()
    }
}

/// Day tag from punch_state (critique 8): a past entry-only day is
/// «ناقص بصمة خروج» (never «شغال»/«مكتمل»), an exit-only day is
/// «ناقص بصمة دخول» (never «بدون بصمة» absence).
#[cfg(target_os = "android")]
fn status_tag(
    d: &DayRecord,
    settings: &Settings,
    holidays: &BTreeSet<Date>,
    today: Date,
) -> (&'static str, &'static str) {
    if let Some(cls) = &d.classification_type {
        if d.in_time.is_none() && d.out_time.is_none() {
            return if cls == "مأمورية" { ("مأمورية", "info") } else { ("مصنّف", "info") };
        }
    }
    match punch_state(d, settings, holidays, &BTreeSet::new(), today) {
        PunchState::MissingCheckIn => ("ناقص بصمة دخول", "warn"),
        PunchState::MissingCheckOut => ("ناقص بصمة خروج", "warn"),
        PunchState::InProgress => ("يومك شغال", "info"),
        PunchState::Complete => {
            if d.late_minutes + d.early_minutes == 0 {
                ("يوم مكتمل", "ok")
            } else {
                ("يوم ناقص", "warn")
            }
        }
        PunchState::NoPunch => {
            if d.status == DayStatus::Missing {
                ("بدون بصمة", "bad")
            } else {
                ("ما بصمتش لسه", "dim")
            }
        }
        PunchState::NotRequired => match d.status {
            DayStatus::Holiday => ("إجازة رسمية", "dim"),
            DayStatus::Weekend => ("يوم راحة", "dim"),
            DayStatus::Leave => ("إجازة", "info"),
            DayStatus::Mission => ("مأمورية", "info"),
            DayStatus::Classified => ("مصنّف", "info"),
            DayStatus::Missing => ("بدون بصمة", "bad"),
            DayStatus::Work => {
                if d.classification_type.is_some() {
                    ("مصنّف", "info")
                } else if d.has_both_punches() {
                    ("يوم مكتمل", "ok")
                } else {
                    ("يوم راحة", "dim")
                }
            }
        },
    }
}

#[cfg(target_os = "android")]
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Home,
    Month,
    Deficits,
    Settlement,
    Requests,
    Salary,
    Settings,
}

/// Review-screen state (Phase 3): the draft Ahmed entered, the exact
/// read-back from the filled portal form, and blockers. Confirm is
/// only possible from here, once, via SubmitGuard.
#[cfg(target_os = "android")]
#[derive(Clone, PartialEq)]
struct ReviewState {
    draft: RequestDraft,
    outcome: PrepareOutcome,
    expected: Value, // raw readback object, re-checked before Apply
    ready: bool,     // prepare result arrived
}


/// Bottom-nav / more-sheet line icons (inline SVG, currentColor).
#[cfg(target_os = "android")]
#[component]
fn NavIcon(name: &'static str) -> Element {
    let paths: &[&str] = match name {
        "home" => &["M3 10.5 12 3l9 7.5", "M5 9.5V21h14V9.5", "M9.5 21v-6h5v6"],
        "cal" => &["M3 10h18", "M8 3v4", "M16 3v4"],
        "doc" => &["M6 2h9l5 5v15H6z", "M14 2v6h6", "M9 13h6", "M9 17h6"],
        "wallet" => &["M3 7a2 2 0 0 1 2-2h13v3", "M3 7v11a2 2 0 0 0 2 2h16a1 1 0 0 0 1-1v-8a1 1 0 0 0-1-1H5a2 2 0 0 1-2-2z"],
        "chart" => &["M4 20V10", "M10 20V4", "M16 20v-7", "M22 20H2"],
        "scale" => &["M12 3v18", "M5 21h14", "M12 6 5 6l-2.5 6a3.5 3.5 0 0 0 5 0L5 6", "M12 6l7 0 2.5 6a3.5 3.5 0 0 1-5 0L19 6"],
        "chat" => &["M21 12a8 8 0 0 1-8 8H4l-1 1V12a8 8 0 0 1 8-8h2a8 8 0 0 1 8 8z"],
        "gear" => &["M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z", "M19 12a7 7 0 0 0-.1-1.2l2-1.6-2-3.4-2.4 1a7 7 0 0 0-2-1.2L14 3h-4l-.5 2.6a7 7 0 0 0-2 1.2l-2.4-1-2 3.4 2 1.6A7 7 0 0 0 5 12c0 .4 0 .8.1 1.2l-2 1.6 2 3.4 2.4-1a7 7 0 0 0 2 1.2L10 21h4l.5-2.6a7 7 0 0 0 2-1.2l2.4 1 2-3.4-2-1.6c.1-.4.1-.8.1-1.2z"],
        "refresh" => &["M21 12a9 9 0 1 1-2.64-6.36", "M21 3v6h-6"],
        "plus" => &["M12 5v14", "M5 12h14"],
        "eye" => &["M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7z", "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z"],
        "eye-off" => &["M2 12s3.5-7 10-7c2 0 3.8.7 5.3 1.7M22 12s-3.5 7-10 7c-2 0-3.8-.7-5.3-1.7", "M4 4l16 16"],
        "x" => &["M5 5l14 14", "M19 5L5 19"],
        "chev-r" => &["m9 6 6 6-6 6"],
        "chev-l" => &["m15 6-6 6 6 6"],
        _ => &[],
    };
    rsx! {
        svg {
            view_box: "0 0 24 24", fill: "none", stroke: "currentColor",
            stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round",
            if name == "cal" {
                rect { x: "3", y: "5", width: "18", height: "16", rx: "3" }
            }
            if name == "dots" {
                circle { cx: "5", cy: "12", r: "2", fill: "currentColor", stroke: "none" }
                circle { cx: "12", cy: "12", r: "2", fill: "currentColor", stroke: "none" }
                circle { cx: "19", cy: "12", r: "2", fill: "currentColor", stroke: "none" }
            }
            for d in paths {
                path { d: "{d}" }
            }
        }
    }
}

#[cfg(target_os = "android")]
#[component]
fn App() -> Element {
    let mut tab = use_signal(|| Tab::Home);
    let mut show_more = use_signal(|| false);
    let mut data = use_signal(load_data);
    let mut message = use_signal(String::new);
    let mut update = use_signal(|| None::<UpdateInfo>);
    let mut progress = use_signal(String::new);
    let mut perm = use_signal(PermStatus::default);
    let mut update_manual = use_signal(|| false);
    // Version a MANUAL check surfaced: banner shows it even if that
    // version was previously dismissed (session-only override).
    let mut update_manual_code = use_signal(|| 0i64);
    let editor_date = use_signal(|| None::<Date>);
    // Salary is hidden by default every entry; revealing is session-only
    // and re-hides on tab leave / app background (item 16).
    let mut salary_revealed = use_signal(|| false);
    let mut tick = use_signal(|| 0i64);
    // v2.7 app lock: starts locked when enabled; if perm.json later
    // proves no biometric/credential is enrolled, the poll loop
    // unlocks instead of locking Ahmed out of his own data.
    let mut locked = use_signal(|| AppStore::device().load_settings().app_lock_enabled);
    let mut lock_error = use_signal(String::new);
    // Phase 3 request-flow state
    let mut req_prefill = use_signal(|| None::<RequestPrefill>);
    let mut review = use_signal(|| None::<ReviewState>);
    let mut req_busy = use_signal(String::new);
    let mut req_job = use_signal(String::new);
    let mut guard = use_signal(|| {
        // Restore from a persisted pending submit (app died mid-trip):
        // submitting/unknown is preserved, never reset to Idle
        // (critique 5) — never auto-resubmit; Ahmed checks first.
        match AppStore::device().load_requests().pending {
            Some(p) => SubmitGuard::from_pending(&p),
            None => SubmitGuard::default(),
        }
    });

    // Startup once, then poll bridge result files + minute tick.
    use_future(move || async move {
        startup(&data(), &mut message);
        if locked() {
            // Auto-prompt once on mount (startup cleared any stale
            // verdict first); retry stays manual via the lock screen.
            send_cmd("request_biometric", vec![]);
        }
        let mut toast_text = String::new();
        let mut toast_ticks = 0u32;
        loop {
            let _ = dioxus::document::eval("await new Promise(r => setTimeout(r, 900)); return 1;").await;
            let changed = process_bridge(&mut message, &mut update, &mut progress, &mut perm, &mut update_manual, &mut update_manual_code,
                &mut review, &mut req_busy, &mut req_job, &mut guard, &mut locked, &mut lock_error,
                &mut tab, &mut req_prefill);
            // No enrolled biometric/credential -> never stay locked.
            if locked() && perm().known && !perm().biometric {
                locked.set(false);
                lock_error.set(String::new());
            }
            if changed {
                data.set(load_data());
                // After any sync applied in process_bridge, the
                // reminder + v2.7 alert/monthly/widget all refresh
                // from the fresh data (silently — no sync toast).
                for e in [refresh_reminder(&data()), refresh_v27(&data())]
                    .into_iter()
                    .flatten()
                {
                    let cur = message();
                    if !cur.contains(&e) {
                        message.set(if cur.is_empty() { e } else { format!("{cur} — {e}") });
                    }
                }
            }
            // v2.6: success toast auto-dismisses (~3s); errors stay.
            {
                let m = message();
                if m.is_empty() || basmety::erp::is_error_message(&m) {
                    toast_text.clear();
                    toast_ticks = 0;
                } else if m != toast_text {
                    toast_text = m;
                    toast_ticks = 0;
                } else {
                    toast_ticks += 1;
                    if toast_ticks >= 4 {
                        message.set(String::new());
                        toast_text.clear();
                        toast_ticks = 0;
                    }
                }
            }
            let (_, now_mins, _) = today_now();
            if tick() != now_mins as i64 {
                tick.set(now_mins as i64);
                // Crossing quiet-hours end while the app is open:
                // flush deferred notifications (critique 25).
                if let Some(e) = flush_deferred_notifications() {
                    let cur = message();
                    if !cur.contains(&e) {
                        message.set(if cur.is_empty() { e } else { format!("{cur} — {e}") });
                    }
                }
            }
        }
    });

    // Re-hide salary when the app goes to background (Recents/task
    // switch); on return to foreground, re-run the gated auto update
    // check (second trigger beside the shell onResume signal file —
    // whichever fires, the 60s/in-flight gate dedupes).
    use_future(move || async move {
        loop {
            let _ = dioxus::document::eval(
                "await new Promise(r => { const h = () => { if (document.hidden) { document.removeEventListener('visibilitychange', h); r(1); } }; document.addEventListener('visibilitychange', h); }); return 1;",
            )
            .await;
            salary_revealed.set(false);
            let _ = dioxus::document::eval(
                "await new Promise(r => { const h = () => { if (!document.hidden) { document.removeEventListener('visibilitychange', h); r(1); } }; document.addEventListener('visibilitychange', h); }); return 1;",
            )
            .await;
            request_update_check(false);
        }
    });

    let tabs = [
        (Tab::Home, "الرئيسية", "home"),
        (Tab::Month, "الشهر", "cal"),
        (Tab::Requests, "الطلبات", "doc"),
        (Tab::Salary, "المرتب", "wallet"),
    ];
    let more_tabs = [
        (Tab::Deficits, "الناقص", "chart"),
        (Tab::Settlement, "التسوية", "scale"),
        (Tab::Settings, "الإعدادات", "gear"),
    ];
    let in_more = matches!(tab(), Tab::Deficits | Tab::Settlement | Tab::Settings);
    let theme_class = format!(
        "app t-{}{}",
        data().settings.theme_id,
        if data().settings.theme_auto { " t-auto" } else { "" }
    );
    let _ = tick();
    // v2.7 app lock: while locked, NOTHING else renders — no tabs,
    // no messages, no salary data.
    if locked() {
        return rsx! {
            style { {FONT_CSS} }
            style { {CSS} }
            div { class: "{theme_class}", dir: "rtl", lang: "ar",
                header {
                    div { class: "logo-tile",
                        img { src: format!("data:image/png;base64,{LOGO_B64}"), alt: "بصمتي" }
                    }
                    div {
                        h1 { "بصمتي" }
                        div { class: "sub", "جامعة هليوبوليس" }
                    }
                }
                main {
                    div { class: "card lock-wrap",
                        img { src: format!("data:image/png;base64,{LOGO_B64}"), alt: "بصمتي" }
                        h2 { "بصمتي مقفول" }
                        p { class: "small", "افتح ببصمتك أو رمز قفل الموبايل عشان تشوف بصماتك وبياناتك." }
                        if !lock_error().is_empty() {
                            p { class: "alert bad", role: "alert", "{lock_error()}" }
                        }
                        button {
                            class: "btn",
                            onclick: move |_| {
                                lock_error.set(String::new());
                                send_cmd("request_biometric", vec![]);
                            },
                            "افتح بالبصمة"
                        }
                    }
                }
            }
        };
    }
    rsx! {
        style { {FONT_CSS} }
        style { {CSS} }
        div { class: "{theme_class}", dir: "rtl", lang: "ar",
            header {
                div { class: "logo-tile",
                    img { src: format!("data:image/png;base64,{LOGO_B64}"), alt: "بصمتي" }
                }
                div {
                    h1 { "بصمتي" }
                    div { class: "sub", "جامعة هليوبوليس" }
                }
            }
            main {
                for w in data().warnings.clone() {
                    div { class: "msg", role: "alert", "تحذير: {w}" }
                }
                if !message().is_empty() && basmety::erp::is_error_message(&message()) {
                    div { class: "msg", role: "alert",
                        "{message()}"
                        button { class: "btn ghost", onclick: move |_| message.set(String::new()), "إغلاق" }
                    }
                }
                if !message().is_empty() && !basmety::erp::is_error_message(&message()) {
                    div { class: "toast", role: "status",
                        span { class: "toast-txt", "{message()}" }
                        button {
                            class: "toast-x",
                            aria_label: "إغلاق الرسالة",
                            onclick: move |_| message.set(String::new()),
                            NavIcon { name: "x" }
                        }
                    }
                }
                if let Some(date) = editor_date() {
                    DayEditor { key: "{date}", data, date, editor_date, message }
                }
                if review().is_some() {
                    ReviewCard { data, message, review, req_busy, req_job, guard }
                }
                if !data().online {
                    div { class: "offline-badge", role: "status",
                        "أنت أوفلاين دلوقتي — كل الشاشات شغالة من آخر بيانات متزامنة، والطلبات الجديدة هتتحفظ مسودات لحد ما النت يرجع."
                    }
                }
                if data().state.last_seen_version_code < VERSION_CODE
                    && data().state.last_seen_version_code > 0
                {
                    div { class: "card whatsnew", role: "dialog", aria_label: "ما الجديد في بصمتي",
                        span { class: "pill", "ما الجديد في {VERSION_NAME}" }
                        h2 { "بصمتي بقى أذكى وأوضح" }
                        ul {
                            li { "عمر آخر مزامنة ظاهر على طول، وبادج واضح لو أنت أوفلاين." }
                            li { "مسودات طلبات أوفلاين: اكتب طلبك من غير نت وابعه بعد تأكيدك لما يرجع." }
                            li { "نسخة احتياطية مشفرة بكلمة سر تصدّرها وتسترجعها على أي تليفون." }
                            li { "تقويم شهري بصري بألوان الحضور والإجازة والمأمورية والإذن، وتوقع تقديري لآخر الشهر." }
                            li { "بحث وفلترة في الطلبات، وسجل تشخيص بلغة بسيطة قابل للنسخ." }
                        }
                        button {
                            class: "btn",
                            onclick: move |_| {
                                haptic();
                                let store = AppStore::device();
                                let mut st = store.load_state();
                                st.last_seen_version_code = VERSION_CODE;
                                let _ = store.save_state(&st);
                                data.set(load_data());
                            },
                            "تمام، فهمت"
                        }
                    }
                }
                UpdateBanner { data, message, update, progress, update_manual_code }
                match tab() {
                    Tab::Home => rsx! { HomeTab { data, message, tab, editor_date } },
                    Tab::Month => rsx! { MonthTab { data, message, editor_date } },
                    Tab::Deficits => rsx! { DeficitsTab { data, message, editor_date, tab, req_prefill } },
                    Tab::Settlement => rsx! { SettlementTab { data, message, tab, req_prefill } },
                    Tab::Requests => rsx! { RequestsTab { data, message, req_prefill, review, req_busy, req_job, guard } },
                    Tab::Salary => rsx! { SalaryTab { data, message, salary_revealed } },
                    Tab::Settings => rsx! { SettingsTab { data, message, update, progress, perm, update_manual } },
                }
            }
            if show_more() {
                div { class: "sheet-backdrop", onclick: move |_| show_more.set(false),
                    div { class: "sheet", onclick: move |e| e.stop_propagation(),
                        div { class: "grab" }
                        h2 { "المزيد" }
                        div { class: "more-grid",
                            for (t, label, icon) in more_tabs {
                                button {
                                    class: if tab() == t { "more-item sel" } else { "more-item" },
                                    aria_label: "{label}",
                                    onclick: move |_| {
                                        salary_revealed.set(false);
                                        send_cmd("set_secure", vec![("on", Value::Bool(t == Tab::Salary))]);
                                        tab.set(t);
                                        show_more.set(false);
                                        data.set(load_data());
                                    },
                                    NavIcon { name: icon }
                                    "{label}"
                                }
                            }
                        }
                    }
                }
            }
            nav { aria_label: "التنقل الرئيسي",
                for (t, label, icon) in tabs {
                    button {
                        class: if tab() == t { "sel" } else { "" },
                        aria_label: "{label}",
                        aria_current: if tab() == t { "page" } else { "false" },
                        onclick: move |_| {
                            salary_revealed.set(false);
                            send_cmd("set_secure", vec![("on", Value::Bool(t == Tab::Salary))]);
                            tab.set(t);
                            data.set(load_data());
                        },
                        span { class: "nav-ic", NavIcon { name: icon } }
                        "{label}"
                    }
                }
                button {
                    class: if in_more { "sel" } else { "" },
                    aria_label: "المزيد",
                    onclick: move |_| show_more.set(true),
                    span { class: "nav-ic", NavIcon { name: "dots" } }
                    "المزيد"
                }
            }
        }
    }
}

// ------------------------------------------------------------ update banner

/// v2.8.4: shown on EVERY tab (it used to live only on Home, so
/// resuming onto Month/Requests/Salary hid a found update). Auto
/// checks respect dismissal; a manual check overrides it for the
/// version it found (update_banner_visible).
#[cfg(target_os = "android")]
#[component]
fn UpdateBanner(
    mut data: Signal<AppData>,
    mut message: Signal<String>,
    mut update: Signal<Option<UpdateInfo>>,
    progress: Signal<String>,
    mut update_manual_code: Signal<i64>,
) -> Element {
    let dismissed = data().state.update_dismissed_code;
    let show = update()
        .as_ref()
        .map(|u| update_banner_visible(u.version_code, dismissed, update_manual_code()))
        .unwrap_or(false);
    rsx! {
        if show {
            if let Some(u) = update() {
                div { class: "card good",
                    span { class: "pill", "تحديث جديد" }
                    h2 { "في نسخة أحدث: {u.version_name}" }
                    if !u.notes.is_empty() {
                        p { "{u.notes}" }
                    }
                    if !progress().is_empty() {
                        p { "{progress()}" }
                    }
                    div { class: "btnrow",
                        button {
                            class: "btn",
                            onclick: move |_| {
                                send_cmd("download_update", vec![("url", Value::Str(u.apk_url.clone()))]);
                                message.set("بيتنزّل التحديث جوه التطبيق…".to_string());
                            },
                            "حدّث دلوقتي"
                        }
                        button {
                            class: "btn ghost",
                            onclick: move |_| {
                                let store = AppStore::device();
                                let mut st = store.load_state();
                                st.update_dismissed_code = u.version_code;
                                if let Err(e) = store.save_state(&st) {
                                    message.set(save_error_ar("تخطّي النسخة", &e));
                                }
                                update.set(None);
                                update_manual_code.set(0);
                                data.set(load_data());
                            },
                            "تخطّي النسخة دي"
                        }
                    }
                }
            }
        }
    }
}

// ------------------------------------------------------------ Home

#[cfg(target_os = "android")]
#[component]
fn HomeTab(
    data: Signal<AppData>,
    mut message: Signal<String>,
    mut tab: Signal<Tab>,
    mut editor_date: Signal<Option<Date>>,
) -> Element {
    let d = data();
    let (today, now_mins, _) = today_now();
    let rec = d.days.get(&today).cloned();
    let period = period_containing(today, &d.settings);
    let sum = month_summary(&d.days, period);
    let bank = month_bank(&d.days, &d.settlements, &d.settings, period);
    let missing_count = d
        .days
        .values()
        .filter(|x| {
            x.status == DayStatus::Missing
                && x.classification_type.is_none()
                && x.in_time.is_none()
                && x.out_time.is_none()
        })
        .count();
    // Exit-only / past entry-only days are NOT absences (critique 8).
    let missing_checkin_count = d.days.values().filter(|x| x.missing_checkin).count();
    let missing_checkout_count = d.days.values().filter(|x| x.missing_checkout).count();
    let target_out = rec.as_ref().and_then(|r| r.in_time).map(|i| i + d.settings.required_minutes());
    let worked_so_far = match &rec {
        Some(r) => match (r.in_time, r.out_time) {
            (Some(i), Some(o)) => (o - i).max(0),
            (Some(i), None) => (now_mins - i).max(0),
            _ => r.worked_minutes,
        },
        None => 0,
    };
    let pct = if d.settings.required_minutes() > 0 {
        (worked_so_far * 100 / d.settings.required_minutes()).clamp(0, 100)
    } else {
        0
    };
    let reminder_plan = plan_checkout_reminder(rec.as_ref(), &d.settings, today, now_mins);
    let (perm_used, perm_total, perm_remaining) =
        permission_counter(&d.days, &d.settlements, &d.settings, period);
    // v2.6 Basmety-identity headline: status-driven, never a generic
    // name greeting; name (portal/settings, never hardcoded) is small.
    let headline = home_headline(
        rec.as_ref().map(|r| r.status),
        rec.as_ref().map(|r| r.in_time.is_some()).unwrap_or(false),
        rec.as_ref().map(|r| r.out_time.is_some()).unwrap_or(false),
        worked_so_far,
        d.settings.required_minutes(),
        today.is_friday() || (d.settings.saturday_weekend && today.is_saturday()),
        d.holidays.iter().any(|h| h.date == today),
        !d.days.is_empty() || !d.state.last_sync.is_empty(),
    );
    let who = greeting_first_name(&d.settings);
    let ring_offset = 352.0 * (100 - pct) as f64 / 100.0;
    let full_sync_label = fmt_last_sync_ar(if d.state.last_full_sync.is_empty() {
        &d.state.last_sync
    } else {
        &d.state.last_full_sync
    });
    rsx! {
        if !d.settings.period_set {
            div { class: "card warn",
                h2 { "شهرك بيبدأ يوم كام؟" }
                p { "كل موظف في الجامعة فترة شهره بتبدأ وتنتهي في أيام مختلفة. بصمتي دلوقتي حاسب بالشهر الميلادي (1–31) — ظبّط بداية ونهاية فترتك عشان ملخص الفترة وعدّاد الأذونات يبقوا صح." }
                button {
                    class: "btn",
                    onclick: move |_| tab.set(Tab::Settings),
                    "ظبّط فترة الشهر"
                }
            }
        }

        div { class: "greet",
            div { class: "fp", aria_hidden: "true",
                // fingerprint-8 motif: two stacked ridge rings (the 8)
                svg { view_box: "0 0 48 48", fill: "none",
                    circle { cx: "24", cy: "15", r: "8.5", stroke: "#ffffff", stroke_width: "2.6", stroke_dasharray: "40 14", stroke_linecap: "round" }
                    circle { cx: "24", cy: "15", r: "4", stroke: "rgba(255,255,255,.75)", stroke_width: "2.4", stroke_dasharray: "18 8", stroke_linecap: "round" }
                    circle { cx: "24", cy: "34", r: "10.5", stroke: "#ffffff", stroke_width: "2.6", stroke_dasharray: "50 17", stroke_linecap: "round" }
                    circle { cx: "24", cy: "34", r: "5.5", stroke: "rgba(255,255,255,.75)", stroke_width: "2.4", stroke_dasharray: "24 11", stroke_linecap: "round" }
                    circle { cx: "24", cy: "34", r: "1.6", fill: "#ffffff", stroke: "none" }
                }
            }
            div { class: "greet-txt",
                h1 { "{headline}" }
                div { class: "sub",
                    "{date_label_ar(today)}"
                    if let Some(name) = &who {
                        span { class: "who", " — {name}" }
                    }
                }
            }
        }

        div { class: "card hero",
            match &rec {
                Some(r) if r.in_time.is_some() => rsx! {
                    div { class: "hero-row",
                        div { class: "ring", role: "img", aria_label: "أنجزت {pct}% من يوم الشغل",
                            svg { width: "128", height: "128", view_box: "0 0 128 128",
                                circle { cx: "64", cy: "64", r: "56", fill: "none",
                                    stroke: "rgba(255,255,255,.28)", stroke_width: "8" }
                                circle { cx: "64", cy: "64", r: "56", fill: "none",
                                    stroke: "#ffffff", stroke_width: "8", stroke_linecap: "round",
                                    stroke_dasharray: "352", stroke_dashoffset: "{ring_offset:.1}" }
                            }
                            div { class: "ring-center",
                                div { class: "pct", span { class: "num", "{pct}%" } }
                                div { class: "pct-sub", "{fmt_minutes_short(worked_so_far)} من {d.settings.required_hours} س" }
                            }
                        }
                        div { class: "hero-side",
                            div { class: "remain",
                                if r.out_time.is_some() {
                                    "اشتغلت {fmt_minutes_ar(worked_so_far)}"
                                    if r.overtime_minutes > 0 { " — أوفر تايم {fmt_minutes_ar(r.overtime_minutes)}" }
                                    if r.late_minutes > 0 { " — تأخير {fmt_minutes_ar(r.late_minutes)}" }
                                    if r.early_minutes > 0 { " — مشيت بدري {fmt_minutes_ar(r.early_minutes)}" }
                                } else if let Some(t) = target_out {
                                    if t > now_mins { "فاضل {fmt_minutes_ar(t - now_mins)} على الانصراف" }
                                    else { "عدّيت الانصراف المستهدف بـ{fmt_minutes_ar(now_mins - t)}" }
                                }
                            }
                            if let Some(t) = target_out {
                                div { class: "checkout",
                                    "الانصراف المستهدف"
                                    br {}
                                    b { class: "num", "{fmt_hm12(t.rem_euclid(1440))}" }
                                }
                            }
                        }
                    }
                    if r.after_latest_entry {
                        p { "دخلت بعد آخر ميعاد للدخول {fmt_hm12(d.settings.latest_entry)} — التأخير {fmt_minutes_ar(r.late_minutes)}" }
                    }
                    if r.manual_entry {
                        p { class: "small", "دي بصمة يدوية محلية (يدوي) — شغالة من غير سيستم، ولو المزامنة جابت البصمة الرسمية هتحل محلها." }
                    }
                },
                Some(r) if r.missing_checkin => rsx! {
                    h2 { "ناقص بصمة دخول" }
                    p { "عندك بصمة خروج النهاردة من غير بصمة دخول — راجع يومك أو صنّفه، ده مش يوم غياب." }
                },
                Some(r) if r.classification_type.is_some() => rsx! {
                    h2 { "يومك النهاردة" }
                    p { "النهاردة مصنّف: {r.classification_type.clone().unwrap_or_default()}"
                        if let Some(n) = &r.classification_note { " — {n}" }
                    }
                },
                _ => rsx! {
                    p {
                        "الدخول مرن من {fmt_hm12(d.settings.shift_start)} لحد {fmt_hm12(d.settings.latest_entry)}، "
                        "واليوم {d.settings.required_hours} ساعات من لحظة دخولك."
                    }
                },
            }
            if let Some(p) = &reminder_plan {
                p { class: "small", "تذكير الانصراف مضبوط الساعة {fmt_hm12(p.remind_at)} (قبل المستهدف بـ{d.settings.reminder_lead_min} دقيقة)" }
            }
        }

        if let Some(r) = &rec {
            if r.in_time.is_some() {
                div { class: "punch-grid",
                    div { class: "punch",
                        div { class: "v num", "{fmt_hm12(r.in_time.unwrap())}" }
                        div { class: "l", "بصمة الدخول" }
                    }
                    div { class: "punch",
                        if let Some(o) = r.out_time {
                            div { class: "v num", "{fmt_hm12(o)}" }
                        } else {
                            div { class: "v dim", "لسه" }
                        }
                        div { class: "l", "بصمة الخروج" }
                    }
                    div { class: "punch",
                        div { class: "v num", "{target_out.map(|t| fmt_hm12(t.rem_euclid(1440))).unwrap_or_else(|| \"-\".to_string())}" }
                        div { class: "l", "انصراف مستهدف" }
                    }
                }
            }
        }

        div { class: "sync-line",
            span { class: if d.state.session_hint == "alive" { "sync-dot" } else { "sync-dot off" }, aria_hidden: "true" }
            div { class: "txt",
                b {
                    "آخر مزامنة كاملة: "
                    "{full_sync_label}"
                }
                {
                    let (age_label, stale, _) = basmety::pro::sync_age(
                        if d.state.last_full_sync.is_empty() { &d.state.last_sync } else { &d.state.last_full_sync },
                        today, now_mins);
                    rsx! {
                        br {}
                        span { class: if stale { "sync-age stale" } else { "sync-age" },
                            "{age_label}"
                            if stale { " — البيانات ممكن تكون قديمة" }
                        }
                    }
                }
                br {}
                match d.state.session_hint.as_str() {
                    "alive" => "جلسة البوابة شغالة — المزامنة هتقرا على طول.",
                    "login" => "جلسة البوابة انتهت — سجّل دخولك مرة واحدة من الزر تحت.",
                    _ => "سجّل دخول البوابة مرة واحدة — كلمة السر في صفحة الجامعة نفسها، التطبيق ما بيستلمهاش.",
                }
                if d.state.last_sync_status == "partial" {
                    br {}
                    "آخر محاولة كانت مزامنة جزئية ({fmt_last_sync_ar(&d.state.last_partial_sync)}) — مش محسوبة مزامنة كاملة."
                }
                if !d.state.last_sync_error.is_empty() {
                    br {}
                    "{d.state.last_sync_error}"
                }
            }
            button {
                class: "icon-btn",
                title: "زامن البصمات", aria_label: "زامن البصمات",
                onclick: move |_| {
                    // Silent manual sync too — timestamp updates only.
                    cmd_open_portal("sync");
                },
                NavIcon { name: "refresh" }
            }
        }
        div { class: "btnrow",
            button {
                class: "btn ghost",
                onclick: move |_| editor_date.set(Some(today)),
                "بصمة يدوية لليوم / تصنيف"
            }
            button {
                class: "btn ghost",
                onclick: move |_| cmd_open_portal("login"),
                "تسجيل دخول البوابة"
            }
            button {
                class: "btn ghost",
                onclick: move |_| cmd_open_portal("browse"),
                "افتح البوابة"
            }
        }

        if missing_count > 0 || missing_checkin_count > 0 || missing_checkout_count > 0 {
            div { class: "card warn",
                if missing_count > 0 {
                    h2 { "{fmt_days_ar(missing_count as i64)} من غير بصمة" }
                    p { "أيام شغل مفيهاش بصمة ومحتاجة تصنيف (إجازة بنوعها أو مأمورية بمكانها) عشان التنبيه يقف وتتسجل صح." }
                }
                if missing_checkin_count > 0 {
                    h2 { "{fmt_days_ar(missing_checkin_count as i64)} ناقص بصمة دخول" }
                    p { "في خروج متسجل من غير دخول — دي مش أيام غياب، محتاجة مراجعة أو تسوية." }
                }
                if missing_checkout_count > 0 {
                    h2 { "{fmt_days_ar(missing_checkout_count as i64)} ناقص بصمة خروج" }
                    p { "في دخول متسجل من غير خروج في أيام فاتت — اليوم مش مكتمل ومحتاج مراجعة أو تسوية." }
                }
                button {
                    class: "btn",
                    onclick: move |_| tab.set(Tab::Deficits),
                    "راجع الأيام دي"
                }
            }
        }

        {
            let open_reqs = d.requests.requests.iter()
                .filter(|r| is_open_status(&r.status)).count();
            let pending_unknown = d.requests.pending.is_some();
            let pending_cancel_unknown = d.requests.pending_cancel.is_some();
            rsx! {
                if pending_unknown {
                    div { class: "card bad",
                        h2 { "تقديم نتيجته مش معروفة" }
                        p { "ما تقدّمش تاني قبل ما تتأكد من قائمة طلباتك." }
                        button { class: "btn", onclick: move |_| tab.set(Tab::Requests), "شوف الطلبات" }
                    }
                } else if pending_cancel_unknown {
                    div { class: "card bad",
                        h2 { "إلغاء نتيجته مش معروفة" }
                        p { "زامن الطلبات واتأكد من حالة الطلب قبل أي محاولة إلغاء تانية." }
                        button { class: "btn", onclick: move |_| tab.set(Tab::Requests), "شوف الطلبات" }
                    }
                } else if open_reqs > 0 {
                    div { class: "card warn",
                        h2 { "{fmt_requests_ar(open_reqs as i64)} لسه قيد المراجعة" }
                        p { class: "small", "آخر مزامنة طلبات: {fmt_last_sync_ar(&d.requests.last_sync)}" }
                        button { class: "btn ghost", onclick: move |_| tab.set(Tab::Requests), "شوف طلباتي" }
                    }
                }
            }
        }

        {
            // v2.9 month-end forecast (labelled estimate).
            let mut completed = 0i32;
            let mut balance = 0i32;
            let mut remaining_wd = 0i32;
            let mut cur = period.0;
            while cur <= period.1 {
                let weekend = cur.is_friday() || (d.settings.saturday_weekend && cur.is_saturday());
                let holiday = d.holidays.iter().any(|h| h.date == cur);
                if !weekend && !holiday {
                    if cur < today {
                        if let Some(r) = d.days.get(&cur) {
                            if r.in_time.is_some() && r.out_time.is_some() {
                                completed += 1;
                                balance += r.worked_minutes - d.settings.required_minutes();
                            }
                        }
                    } else if cur > today {
                        remaining_wd += 1;
                    }
                }
                cur = cur.add_days(1);
            }
            let fc = basmety::pro::forecast(balance, completed, remaining_wd);
            rsx! {
                div { class: "card forecast",
                    span { class: "pill", "توقع نهاية الفترة" }
                    h2 { "{fc.label_ar}" }
                    p { class: "small",
                        "ده تقدير على نمط أيامك المكتملة لحد دلوقتي، مش رقم رسمي. "
                        "أذوناتك المتبقية في الفترة: {perm_remaining} من {perm_total}."
                    }
                }
            }
        }
        div { class: "card",
            span { class: "pill", "{period_label_ar(period)}" }
            h2 { "ملخص الفترة" }
            div { class: "chips",
                div { class: "chip",
                    div { class: "v", "{fmt_minutes_short(sum.worked_minutes)}" }
                    div { class: "l", "إجمالي الشغل" }
                }
                div { class: "chip",
                    div { class: "v", "{sum.complete_days}" }
                    div { class: "l", "أيام مكتملة" }
                }
                div { class: "chip",
                    div { class: "v", "متبقي {bank.remaining()}" }
                    div { class: "l", "أذونات متبقية" }
                }
            }
            div { class: "chips",
                div { class: "chip",
                    div { class: "v", "{fmt_minutes_short(sum.deficit_minutes)}" }
                    div { class: "l", "إجمالي النقص" }
                }
                div { class: "chip",
                    div { class: "v", "{fmt_minutes_short(sum.overtime_minutes)}" }
                    div { class: "l", "أوفر تايم" }
                }
                div { class: "chip",
                    div { class: "v", "{sum.missing_days}" }
                    div { class: "l", "أيام بدون بصمة" }
                }
            }
            if sum.missing_checkin_days > 0 || sum.missing_checkout_days > 0 {
                p { class: "small",
                    "في الفترة دي: {sum.missing_checkin_days} يوم ناقص بصمة دخول • {sum.missing_checkout_days} يوم ناقص بصمة خروج (مش محسوبين غياب ولا مكتملين)"
                }
            }
            p { class: "small",
                "أذونات الفترة دي: استخدمت {perm_used} من {perm_total} — فاضلك {perm_remaining}"
            }
        }
    }
}

// ------------------------------------------------------------ Month

#[cfg(target_os = "android")]
#[component]
fn MonthTab(data: Signal<AppData>, mut message: Signal<String>, mut editor_date: Signal<Option<Date>>) -> Element {
    let d = data();
    let (today, _, _) = today_now();
    let mut offset = use_signal(|| 0i32);
    let mut period = period_containing(today, &d.settings);
    for _ in 0..offset() {
        period = period_next(period, &d.settings);
    }
    for _ in 0..(-offset()) {
        period = period_previous(period, &d.settings);
    }
    let sum = month_summary(&d.days, period);
    let bank = month_bank(&d.days, &d.settlements, &d.settings, period);
    let holiday_names: BTreeMap<Date, String> =
        d.holidays.iter().map(|h| (h.date, h.name.clone())).collect();

    // rows: period start ..= min(period end, today), plus recorded future days
    let mut rows: Vec<Date> = Vec::new();
    let mut cur = period.0;
    let last = if period.1 < today { period.1 } else { today };
    while cur <= last {
        rows.push(cur);
        cur = cur.add_days(1);
    }
    for date in d.days.keys() {
        if period_contains(period, *date) && *date > last {
            rows.push(*date);
        }
    }
    rows.sort();
    rows.dedup();
    rows.reverse();
    let mut filter = use_signal(|| 0i32); // 0 الكل، 1 مكتمل، 2 نقص، 3 بدون بصمة
    let mut export_confirm = use_signal(String::new);
    // Required minutes: workdays in period up to today (no weekend/holiday).
    let mut required_minutes = 0i32;
    {
        let mut cur = period.0;
        while cur <= last {
            let weekend = cur.is_friday() || (d.settings.saturday_weekend && cur.is_saturday());
            if !weekend && !holiday_names.contains_key(&cur) {
                required_minutes += d.settings.required_minutes();
            }
            cur = cur.add_days(1);
        }
    }
    let completion_pct = if required_minutes > 0 {
        (sum.worked_minutes * 100 / required_minutes).clamp(0, 100)
    } else {
        0
    };
    let holiday_set: BTreeSet<Date> = d.holidays.iter().map(|h| h.date).collect();
    let work_start = Date::parse(&d.state.work_start_date);
    let filtered_rows: Vec<Date> = rows
        .iter()
        .copied()
        .filter(|date| {
            let rec = d.days.get(date);
            // Filters follow punch_state (critique 8): entry-only
            // past / exit-only are «ناقص», never complete or absence.
            match filter() {
                1 => rec
                    .map(|r| {
                        punch_state(r, &d.settings, &holiday_set, &BTreeSet::new(), today)
                            == PunchState::Complete
                            && r.late_minutes + r.early_minutes == 0
                    })
                    .unwrap_or(false),
                2 => rec
                    .map(|r| {
                        r.late_minutes > 0
                            || r.early_minutes > 0
                            || r.missing_checkin
                            || r.missing_checkout
                    })
                    .unwrap_or(false),
                3 => match rec {
                    Some(r) => {
                        punch_state(r, &d.settings, &holiday_set, &BTreeSet::new(), today)
                            == PunchState::NoPunch
                            && r.status == DayStatus::Missing
                            && r.classification_type.is_none()
                    }
                    None => {
                        let weekend = date.is_friday() || (d.settings.saturday_weekend && date.is_saturday());
                        !weekend
                            && !holiday_names.contains_key(date)
                            && *date < today
                            && work_start.map(|w| *date >= w).unwrap_or(true)
                    }
                },
                _ => true,
            }
        })
        .collect();
    // v2.9 visual month calendar (week starts Saturday).
    let cal_blanks = ((period.0.weekday() + 2) % 7) as usize;
    let mut cal_cells: Vec<(Date, String, String)> = Vec::new();
    {
        let mut cur = period.0;
        while cur <= period.1 {
            let rec = d.days.get(&cur);
            let weekend = cur.is_friday() || (d.settings.saturday_weekend && cur.is_saturday());
            let cls = rec.and_then(|r| r.classification_type.clone()).unwrap_or_default();
            let (class, tag) = if holiday_names.contains_key(&cur) {
                ("holiday", "عطلة")
            } else if cls.contains("مأمورية") || rec.map(|r| r.status == DayStatus::Mission).unwrap_or(false) {
                ("trip", "مأمورية")
            } else if cls.contains("إذن") {
                ("perm", "إذن")
            } else if cls.contains("إجازة") || rec.map(|r| r.status == DayStatus::Leave).unwrap_or(false) {
                ("leave", "إجازة")
            } else if weekend {
                ("holiday", "راحة")
            } else if cur > today {
                ("future", "")
            } else if let Some(r) = rec {
                if r.in_time.is_some() && r.out_time.is_some() {
                    if r.late_minutes + r.early_minutes > 0 { ("deficit", "نقص") } else { ("complete", "مكتمل") }
                } else if r.in_time.is_some() || r.out_time.is_some() {
                    ("deficit", "ناقص")
                } else if r.status == DayStatus::Missing {
                    ("missing", "بدون بصمة")
                } else {
                    ("", "")
                }
            } else if cur < today {
                ("missing", "بدون بصمة")
            } else {
                ("", "النهاردة")
            };
            cal_cells.push((cur, class.to_string(), tag.to_string()));
            cur = cur.add_days(1);
        }
    }

    rsx! {
        div { class: "page-head",
            div { h1 { "سجل الحضور" } }
            if offset() != 0 {
                button { class: "btn ghost", style: "width:auto;margin-top:0", onclick: move |_| offset.set(0), "الفترة الحالية" }
            }
        }
        div { class: "month-selector",
            button { class: "icon-btn", title: "الفترة اللي قبلها", aria_label: "الفترة اللي قبلها", onclick: move |_| offset.set(offset() - 1),
                NavIcon { name: "chev-r" }
            }
            div { class: "label",
                "{period_label_ar(period)}"
            }
            button { class: "icon-btn", title: "الفترة اللي بعدها", aria_label: "الفترة اللي بعدها",
                disabled: offset() >= 0,
                onclick: move |_| offset.set((offset() + 1).min(0)),
                NavIcon { name: "chev-l" }
            }
        }
        select { class: "period-select", aria_label: "اختيار الفترة",
            onchange: move |e| {
                if let Ok(v) = e.value().parse::<i32>() { offset.set(v); }
            },
            for (off, label) in period_options(&d.settings, today) {
                option { value: "{off}", selected: offset() == off, "{label}" }
            }
        }
        div { class: "card",
            div { class: "big-pct", span { class: "num", "{completion_pct}%" } }
            div { class: "big-pct-sub",
                "اشتغلت {fmt_minutes_ar(sum.worked_minutes)} من {fmt_minutes_ar(required_minutes)} مطلوبة لحد النهاردة"
            }
            div { class: "progress", div { style: "width: {completion_pct}%" } }
            div { class: "chips",
                div { class: "chip",
                    div { class: "v", "{sum.complete_days}" }
                    div { class: "l", "أيام مكتملة" }
                }
                div { class: "chip",
                    div { class: "v", "{fmt_minutes_short(sum.deficit_minutes)}" }
                    div { class: "l", "نقص (تأخير+مبكر)" }
                }
                div { class: "chip",
                    div { class: "v", "{fmt_minutes_short(sum.overtime_minutes)}" }
                    div { class: "l", "أوفر تايم" }
                }
            }
            div { class: "chips",
                div { class: "chip",
                    div { class: "v", "{fmt_minutes_short(sum.worked_minutes)}" }
                    div { class: "l", "إجمالي الشغل" }
                }
                div { class: "chip",
                    div { class: "v", "متبقي {bank.remaining()}" }
                    div { class: "l", "أذونات الفترة" }
                }
                div { class: "chip",
                    div { class: "v", "{sum.missing_days}" }
                    div { class: "l", "بدون بصمة" }
                }
            }
            if sum.missing_checkin_days > 0 || sum.missing_checkout_days > 0 {
                p { class: "small",
                    "ناقص بصمة دخول: {sum.missing_checkin_days} يوم • ناقص بصمة خروج: {sum.missing_checkout_days} يوم (مش غياب ومش مكتمل)"
                }
            }
        }
        div { class: "card",
            h2 { "تقويم الفترة" }
            p { class: "small", "دوس على أي يوم عشان تشوف تفاصيله وتصنّفه." }
            div { class: "cal-grid", role: "grid", aria_label: "تقويم فترة الشهر",
                for dow in ["السبت", "الأحد", "الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة"] {
                    div { class: "cal-dow", "{dow}" }
                }
                for _ in 0..cal_blanks {
                    div {}
                }
                for (date, class, tag) in cal_cells.clone() {
                    button {
                        class: if date == today { "cal-day {class} today" } else { "cal-day {class}" },
                        aria_label: "{date_label_ar(date)} {tag}",
                        onclick: move |_| editor_date.set(Some(date)),
                        span { class: "dn num", "{date.day}" }
                        if !tag.is_empty() {
                            span { class: "dt", "{tag}" }
                        }
                    }
                }
            }
            div { class: "cal-legend",
                span { class: "lg-complete", "مكتمل" }
                span { class: "lg-deficit", "نقص/ناقص" }
                span { class: "lg-missing", "بدون بصمة" }
                span { class: "lg-leave", "إجازة" }
                span { class: "lg-trip", "مأمورية" }
                span { "عطلة/راحة" }
            }
        }
        {
            let bars = day_bars(&d.days, &d.settings, period, today);
            let worked_svg = svg_worked_vs_target(&bars);
            let totals_svg = svg_deficit_overtime(sum.deficit_minutes, sum.overtime_minutes);
            let status_svg = {
                // Distribution from punch_state (critique 8), not raw
                // status: missing-punch days are «ناقصة», exit-only is
                // never absence, today-in-progress is not complete.
                let mut counts = StatusCounts::default();
                let mut cur = period.0;
                let last_day = period.1.min(today);
                while cur <= last_day {
                    let weekend = cur.is_friday()
                        || (d.settings.saturday_weekend && cur.is_saturday());
                    match d.days.get(&cur) {
                        Some(r) => match punch_state(
                            r,
                            &d.settings,
                            &holiday_set,
                            &BTreeSet::new(),
                            today,
                        ) {
                            PunchState::Complete => {
                                if r.late_minutes + r.early_minutes > 0 {
                                    counts.deficit += 1;
                                } else {
                                    counts.complete += 1;
                                }
                            }
                            PunchState::MissingCheckIn | PunchState::MissingCheckOut => {
                                counts.deficit += 1;
                            }
                            PunchState::InProgress => {}
                            PunchState::NoPunch => {
                                if r.status == DayStatus::Missing && cur < today {
                                    counts.missing += 1;
                                }
                            }
                            PunchState::NotRequired => {
                                if weekend || holiday_set.contains(&cur) {
                                    counts.weekend_holiday += 1;
                                } else {
                                    counts.classified += 1;
                                }
                            }
                        },
                        None => {
                            if weekend || holiday_set.contains(&cur) {
                                counts.weekend_holiday += 1;
                            } else if cur < today
                                && work_start.map(|w| cur >= w).unwrap_or(true)
                            {
                                counts.missing += 1;
                            }
                        }
                    }
                    cur = cur.add_days(1);
                }
                svg_status_distribution(&counts)
            };
            let export_share = d.clone();
            let export_save = d.clone();
            let export_pdf_share = d.clone();
            let export_pdf_save = d.clone();
            let has_slips = !d.salary.slips.is_empty();
            rsx! {
                div { class: "card",
                    h2 { "رسوم الفترة" }
                    if worked_svg.is_empty() && totals_svg.is_empty() {
                        p { "مفيش بيانات كفاية للرسوم في الفترة دي لسه — زامن بصماتك الأول." }
                    } else {
                        h3 { "ساعات الشغل مقابل المستهدف لكل يوم" }
                        div { class: "chart", dangerous_inner_html: "{worked_svg}" }
                        if !totals_svg.is_empty() {
                            h3 { "النقص مقابل الأوفر تايم" }
                            div { class: "chart", dangerous_inner_html: "{totals_svg}" }
                        }
                        h3 { "توزيع حالات الحضور" }
                        div { class: "chart", dangerous_inner_html: "{status_svg}" }
                    }
                }
                div { class: "card",
                    h2 { "تصدير إكسل" }
                    p { class: "small",
                        "ملف Excel حقيقي (.xlsx) بيتولّد جوه التطبيق: ملخص + حضور الفترة دي + التسوية + الطلبات + المرتب، بعناوين عربي واتجاه يمين لشمال."
                    }
                    if export_confirm().is_empty() {
                        div { class: "btnrow",
                            button {
                                class: "btn",
                                onclick: move |_| {
                                    if !has_slips {
                                        do_export(&export_share, period, "share", &mut message);
                                    } else {
                                        export_confirm.set("share".to_string());
                                    }
                                },
                                "شارك ملف الإكسل"
                            }
                            button {
                                class: "btn ghost",
                                onclick: move |_| {
                                    if !has_slips {
                                        do_export(&export_save, period, "save", &mut message);
                                    } else {
                                        export_confirm.set("save".to_string());
                                    }
                                },
                                "احفظ في مكان تختاره"
                            }
                        }
                        p { class: "small",
                            "أو صدّر PDF للحضور والتسوية بس — من غير أي بيانات مرتب، فمش محتاج تأكيد المرتب."
                        }
                        div { class: "btnrow",
                            button {
                                class: "btn ghost",
                                onclick: move |_| do_export_pdf(&export_pdf_share, period, "share", &mut message),
                                "تصدير PDF (مشاركة)"
                            }
                            button {
                                class: "btn ghost",
                                onclick: move |_| do_export_pdf(&export_pdf_save, period, "save", &mut message),
                                "تصدير PDF (حفظ)"
                            }
                        }
                    } else {
                        p { class: "alert warn", role: "alert",
                            "تنبيه: ملف الإكسل هيشمل قسائم المرتب كاملة بصافيها وبنودها، مش الحضور بس. متأكد إنك عايز تصدّره؟"
                        }
                        div { class: "btnrow",
                            button {
                                class: "btn",
                                onclick: move |_| {
                                    let mode = export_confirm();
                                    export_confirm.set(String::new());
                                    do_export(&export_share, period, &mode, &mut message);
                                },
                                "أيوه، صدّر شامل المرتب"
                            }
                            button {
                                class: "btn ghost",
                                onclick: move |_| export_confirm.set(String::new()),
                                "لأ، إلغاء"
                            }
                        }
                    }
                }
            }
        }
        div { class: "seg",
            for (f, label) in [(0, "الكل"), (1, "يوم مكتمل"), (2, "يوم ناقص"), (3, "بدون بصمة")] {
                button {
                    class: if filter() == f { "sel" } else { "" },
                    onclick: move |_| filter.set(f),
                    "{label}"
                }
            }
        }
        div { class: "card",
            h2 { "الأيام" }
            p { class: "small", "دوس على أي يوم عشان تعدّل بصمته يدويًا أو تصنّفه." }
            if filtered_rows.is_empty() {
                div { class: "empty-state",
                    div { class: "es-ic", NavIcon { name: "cal" } }
                    h3 { "مفيش أيام مطابقة" }
                    p { "جرّب فلتر تاني أو فترة تانية، أو زامن بصماتك من الرئيسية." }
                }
            }
            for date in filtered_rows {
                {
                    let rec = d.days.get(&date).cloned();
                    let is_weekend = date.is_friday() || (d.settings.saturday_weekend && date.is_saturday());
                    let holiday = holiday_names.get(&date).cloned();
                    let (tag_text, tag_class) = match &rec {
                        Some(r) => status_tag(r, &d.settings, &holiday_set, today),
                        None if holiday.is_some() => ("إجازة رسمية", "dim"),
                        None if is_weekend => ("يوم راحة", "dim"),
                        None if date < today
                            && work_start.map(|w| date >= w).unwrap_or(true) =>
                        {
                            ("بدون بصمة", "bad")
                        }
                        None => ("ما بصمتش لسه", "dim"),
                    };
                    let detail = match &rec {
                        Some(r) => {
                            let mut s = format!(
                                "دخول {} • خروج {}",
                                r.in_time.map(fmt_hm).unwrap_or_else(|| "-".to_string()),
                                r.out_time.map(fmt_hm).unwrap_or_else(|| "-".to_string())
                            );
                            if r.worked_minutes > 0 {
                                s += &format!(" • شغل {}", fmt_minutes_ar(r.worked_minutes));
                            }
                            if r.late_minutes > 0 {
                                s += &format!(" • تأخير {}", fmt_minutes_ar(r.late_minutes));
                            }
                            if r.early_minutes > 0 {
                                s += &format!(" • مبكر {}", fmt_minutes_ar(r.early_minutes));
                            }
                            if r.overtime_minutes > 0 {
                                s += &format!(" • أوفر تايم {}", fmt_minutes_ar(r.overtime_minutes));
                            }
                            if let Some(cls) = &r.classification_type {
                                s += &format!(" • {cls}");
                                if let Some(n) = &r.classification_note {
                                    s += &format!(" ({n})");
                                }
                            }
                            if r.missing_checkin {
                                s += " • ناقص بصمة دخول";
                            }
                            if r.missing_checkout {
                                s += " • ناقص بصمة خروج";
                            }
                            if r.manual_entry {
                                s += " • يدوي ";
                            }
                            s
                        }
                        None => holiday.clone().unwrap_or_else(|| {
                            if is_weekend { "يوم راحة".to_string() } else { "مفيش بصمة متسجلة".to_string() }
                        }),
                    };
                    rsx! {
                        button {
                            class: "dayrow",
                            aria_label: "تعديل يوم {date_label_ar(date)} — {tag_text}",
                            onclick: move |_| editor_date.set(Some(date)),
                            div {
                                div { class: "d1", "{date_label_ar(date)}" }
                                div { class: "d2", "{detail}" }
                            }
                            span { class: "tag {tag_class}", "{tag_text}" }
                        }
                    }
                }
            }
        }
    }
}

// ------------------------------------------------------------ Deficits / Missing / Overtime

#[cfg(target_os = "android")]
#[derive(Clone, Copy, PartialEq)]
enum DeficitSeg {
    Short,
    Missing,
    Overtime,
}

#[cfg(target_os = "android")]
#[component]
fn DeficitsTab(
    mut data: Signal<AppData>,
    mut message: Signal<String>,
    mut editor_date: Signal<Option<Date>>,
    mut tab: Signal<Tab>,
    mut req_prefill: Signal<Option<RequestPrefill>>,
) -> Element {
    let d = data();
    let (today, _, _) = today_now();
    let mut seg = use_signal(|| DeficitSeg::Short);
    let period = period_containing(today, &d.settings);
    let bank = month_bank(&d.days, &d.settlements, &d.settings, period);
    let remaining = bank.remaining();

    let mut short: Vec<DayRecord> = d
        .days
        .values()
        .filter(|x| {
            period_contains(period, x.date)
                && ((x.closed && (x.late_minutes > 0 || x.early_minutes > 0))
                    || x.missing_checkin
                    || x.missing_checkout)
        })
        .cloned()
        .collect();
    short.sort_by(|a, b| b.date.cmp(&a.date));
    let total_short: i32 = short.iter().map(|x| x.late_minutes + x.early_minutes).sum();

    let mut missing: Vec<DayRecord> = d
        .days
        .values()
        .filter(|x| {
            x.status == DayStatus::Missing
                && x.classification_type.is_none()
                && x.in_time.is_none()
                && x.out_time.is_none()
        })
        .cloned()
        .collect();
    missing.sort_by(|a, b| b.date.cmp(&a.date));
    let mut classified: Vec<DayRecord> = d
        .days
        .values()
        .filter(|x| x.classification_type.is_some() && x.in_time.is_none())
        .cloned()
        .collect();
    classified.sort_by(|a, b| b.date.cmp(&a.date));

    let mut overtime: Vec<DayRecord> = d
        .days
        .values()
        .filter(|x| period_contains(period, x.date) && x.overtime_minutes > 0)
        .cloned()
        .collect();
    overtime.sort_by(|a, b| b.date.cmp(&a.date));
    let total_overtime: i32 = overtime.iter().map(|x| x.overtime_minutes).sum();

    rsx! {
        div { class: "page-head", div { h1 { "الناقص" } } }
        div { class: "seg",
            button { class: if seg() == DeficitSeg::Short { "sel" } else { "" },
                onclick: move |_| seg.set(DeficitSeg::Short), "العجز والأذونات" }
            button { class: if seg() == DeficitSeg::Missing { "sel" } else { "" },
                onclick: move |_| seg.set(DeficitSeg::Missing), "بدون بصمة ({missing.len()})" }
            button { class: if seg() == DeficitSeg::Overtime { "sel" } else { "" },
                onclick: move |_| seg.set(DeficitSeg::Overtime), "أوفر تايم" }
        }

        match seg() {
            DeficitSeg::Short => rsx! {
                div { class: if remaining == 0 { "card bad" } else { "card good" },
                    h2 { "بنك الأذونات — {period_label_ar(period)}" }
                    p { "أذونات الفترة: 2 بس — كل إذن بيغطي لحد ساعتين (120 دقيقة) من جزء واحد (دخول أو خروج)." }
                    p { "استخدمت: {bank.used} • فاضل: {remaining} • اتغطى: {fmt_minutes_ar(bank.covered_minutes)}" }
                    p { class: "small",
                        "التأخير بيتحسب من بعد {fmt_hm12(d.settings.latest_entry)} بس (الدخول {fmt_hm12(d.settings.shift_start)}–{fmt_hm12(d.settings.latest_entry)} مرن)، "
                        "والمشي بدري من نقصان الـ{d.settings.required_hours} ساعات من دخولك الفعلي."
                    }
                    p { "إجمالي نقص الفترة: {fmt_minutes_ar(total_short)} — {fmt_days_ar(short.len() as i64)} ناقصة" }
                    if remaining == 0 && !short.is_empty() {
                        p { "بنك الأذونات خلص الفترة دي — أي نقص جديد مش هيتغطى بإذن، فكّر في مأمورية أو إجازة من شاشة التسوية." }
                    }
                }
                if short.is_empty() {
                    div { class: "card empty-state",
                        div { class: "es-ic", NavIcon { name: "scale" } }
                        h3 { "مفيش أيام ناقصة الفترة دي" }
                        p { "حضورك مظبوط لحد دلوقتي — كمّل كده." }
                    }
                }
                for rec in short.clone() {
                    {
                        let morning_state = part_state(rec.date, Part::Morning, &d.days, &d.settlements);
                        let evening_state = part_state(rec.date, Part::Evening, &d.days, &d.settlements);
                        rsx! {
                            div { class: "card",
                                h3 { "{date_label_ar(rec.date)}" }
                                p { class: "small",
                                    "دخول {rec.in_time.map(fmt_hm).unwrap_or_else(|| \"-\".to_string())} • "
                                    "خروج {rec.out_time.map(fmt_hm).unwrap_or_else(|| \"-\".to_string())}"
                                }
                                if rec.after_latest_entry {
                                    p { "دخلت بعد آخر ميعاد للدخول {fmt_hm12(d.settings.latest_entry)}" }
                                }
                                if rec.missing_checkin {
                                    p { class: "alert warn", "ناقص بصمة دخول — في خروج من غير دخول، فاليوم مش غياب ومش مكتمل. سوّيه بإذن دخول أو مأمورية من التسوية، أو راجع البصمة يدويًا." }
                                    div { class: "btnrow",
                                        button {
                                            class: "btn ghost",
                                            onclick: move |_| {
                                                req_prefill.set(Some(prefill_for_deficit(rec.date, true)));
                                                tab.set(Tab::Requests);
                                            },
                                            "قدّم إذن دخول لليوم ده"
                                        }
                                        button {
                                            class: "btn ghost",
                                            onclick: move |_| editor_date.set(Some(rec.date)),
                                            "راجع اليوم يدويًا"
                                        }
                                    }
                                }
                                if rec.missing_checkout {
                                    p { class: "alert warn", "ناقص بصمة خروج — في دخول من غير خروج في يوم فات، فاليوم مش مكتمل. سوّيه بإذن خروج أو مأمورية من التسوية، أو راجع البصمة يدويًا." }
                                    div { class: "btnrow",
                                        button {
                                            class: "btn ghost",
                                            onclick: move |_| {
                                                req_prefill.set(Some(prefill_for_deficit(rec.date, false)));
                                                tab.set(Tab::Requests);
                                            },
                                            "قدّم إذن خروج لليوم ده"
                                        }
                                        button {
                                            class: "btn ghost",
                                            onclick: move |_| editor_date.set(Some(rec.date)),
                                            "راجع اليوم يدويًا"
                                        }
                                    }
                                }
                                if rec.late_minutes > 0 {
                                    SuggestionRow { date: rec.date, part: Part::Morning, label: "إذن دخول",
                                        minutes: rec.late_minutes, remaining, state: morning_state, data, message, tab, req_prefill }
                                }
                                if rec.early_minutes > 0 {
                                    SuggestionRow { date: rec.date, part: Part::Evening, label: "إذن خروج",
                                        minutes: rec.early_minutes, remaining, state: evening_state, data, message, tab, req_prefill }
                                }
                            }
                        }
                    }
                }
            },
            DeficitSeg::Missing => rsx! {
                div { class: "card",
                    h2 { "أيام بدون بصمة" }
                    p { class: "small",
                        "دي أيام شغل (مش يوم راحة ومش إجازة رسمية) ومفيهاش بصمة خالص. "
                        "صنّف كل يوم — إجازة بنوعها أو مأمورية بمكانها — عشان التنبيه يقف ويتسجل صح في ملخص الشهر."
                    }
                    if missing.is_empty() {
                        p { "مفيش أيام ناقصة تصنيف" }
                    }
                }
                for rec in missing.clone() {
                    div { class: "card warn",
                        h3 { "{date_label_ar(rec.date)} — مفيهوش بصمة" }
                        button {
                            class: "btn",
                            onclick: move |_| editor_date.set(Some(rec.date)),
                            "صنّف اليوم ده"
                        }
                        div { class: "btnrow",
                            button {
                                class: "btn ghost",
                                onclick: move |_| {
                                    req_prefill.set(Some(prefill_for_missing(rec.date, RequestKind::BusinessTrip)));
                                    tab.set(Tab::Requests);
                                },
                                "قدّم مأمورية لليوم ده"
                            }
                            button {
                                class: "btn ghost",
                                onclick: move |_| {
                                    req_prefill.set(Some(prefill_for_missing(rec.date, RequestKind::Leave)));
                                    tab.set(Tab::Requests);
                                },
                                "قدّم إجازة لليوم ده"
                            }
                        }
                    }
                }
                if !classified.is_empty() {
                    div { class: "card",
                        h2 { "أيام اتصنفت قبل كده" }
                        for rec in classified.clone() {
                            button {
                                class: "dayrow",
                                aria_label: "تعديل يوم {date_label_ar(rec.date)}",
                                onclick: move |_| editor_date.set(Some(rec.date)),
                                div {
                                    div { class: "d1", "{date_label_ar(rec.date)}" }
                                    div { class: "d2",
                                        "{rec.classification_type.clone().unwrap_or_default()}"
                                        if let Some(n) = &rec.classification_note { " — {n}" }
                                    }
                                }
                                span { class: "tag info", "مصنّف" }
                            }
                        }
                    }
                }
            },
            DeficitSeg::Overtime => rsx! {
                div { class: "card",
                    h2 { "الأوفر تايم — {period_label_ar(period)}" }
                    p { "إجمالي أوفر تايم الفترة: {fmt_minutes_ar(total_overtime)}" }
                    if overtime.is_empty() {
                        p { "مفيش أوفر تايم متسجل الفترة دي." }
                    }
                    for rec in overtime.clone() {
                        div { class: "dayrow",
                            div {
                                div { class: "d1", "{date_label_ar(rec.date)}" }
                                div { class: "d2",
                                    "دخول {rec.in_time.map(fmt_hm).unwrap_or_else(|| \"-\".to_string())} • "
                                    "خروج {rec.out_time.map(fmt_hm).unwrap_or_else(|| \"-\".to_string())} • "
                                    "شغل {fmt_minutes_ar(rec.worked_minutes)}"
                                }
                            }
                            span { class: "tag warn", "+{fmt_minutes_ar(rec.overtime_minutes)}" }
                        }
                    }
                }
            },
        }
    }
}

#[cfg(target_os = "android")]
#[component]
fn SuggestionRow(
    date: Date,
    part: Part,
    label: &'static str,
    minutes: i32,
    remaining: i32,
    state: PartState,
    mut data: Signal<AppData>,
    mut message: Signal<String>,
    mut tab: Signal<Tab>,
    mut req_prefill: Signal<Option<RequestPrefill>>,
) -> Element {
    rsx! {
        div {
            p {
                "مقترح: {label} — {fmt_minutes_ar(minutes)}"
                if minutes > 120 {
                    "  الإذن بيغطي ساعتين بس، هيتبقى {fmt_minutes_ar(minutes - 120)} مش متغطية."
                }
            }
            match state {
                PartState::Permission => rsx! {
                    p { "معلّم عندك بس إنك استخدمت {label} لليوم ده — ده مش تقديم في البوابة." }
                    button {
                        class: "btn ghost",
                        onclick: move |_| {
                            let store = AppStore::device();
                            let mut days = store.load_days();
                            if let Some(rec) = days.get_mut(&date) {
                                match part {
                                    Part::Morning => rec.permission_entry = false,
                                    Part::Evening => rec.permission_exit = false,
                                }
                                match store.save_days(&days) {
                                    Ok(()) => message.set(format!("اتشالت العلامة المحلية لـ{label} يوم {date}")),
                                    Err(e) => message.set(save_error_ar("علامة الإذن المحلية", &e)),
                                }
                                data.set(load_data());
                            }
                        },
                        "تراجع — شيل العلامة المحلية"
                    }
                },
                PartState::Mission => rsx! { p { "اتسوّت بمأمورية من شاشة التسوية — الإذن مش مستخدم هنا" } },
                PartState::Leave => rsx! { p { "اليوم متسوّي إجازة من شاشة التسوية" } },
                PartState::Pending => rsx! {
                    button {
                        class: "btn",
                        onclick: move |_| {
                            req_prefill.set(Some(prefill_for_deficit(date, part == Part::Morning)));
                            tab.set(Tab::Requests);
                        },
                        "قدّم {label} من التطبيق"
                    }
                    button {
                        class: "btn ghost",
                        disabled: remaining <= 0,
                        onclick: move |_| {
                            let store = AppStore::device();
                            let mut days = store.load_days();
                            if let Some(rec) = days.get_mut(&date) {
                                match part {
                                    Part::Morning => rec.permission_entry = true,
                                    Part::Evening => rec.permission_exit = true,
                                }
                                match store.save_days(&days) {
                                    Ok(()) => message.set(format!("اتعلّم عندك بس إنك استخدمت {label} ليوم {date} — ده مش تقديم، متنساش تقدمه فعليًا في البوابة")),
                                    Err(e) => message.set(save_error_ar("علامة الإذن المحلية", &e)),
                                }
                                data.set(load_data());
                            }
                        },
                        if remaining > 0 { "علّم عندي بس إني استخدمت {label} (مش تقديم)" } else { "الأذونات خلصت" }
                    }
                },
            }
        }
    }
}

// ------------------------------------------------------------ Settlement

#[cfg(target_os = "android")]
#[component]
fn SettlementTab(
    mut data: Signal<AppData>,
    mut message: Signal<String>,
    mut tab: Signal<Tab>,
    mut req_prefill: Signal<Option<RequestPrefill>>,
) -> Element {
    let d = data();
    let (today, _, _) = today_now();
    let mut offset = use_signal(|| 0i32);
    let mut period = period_containing(today, &d.settings);
    for _ in 0..offset() {
        period = period_next(period, &d.settings);
    }
    for _ in 0..(-offset()) {
        period = period_previous(period, &d.settings);
    }
    let entries = settle_entries(&d.days, &d.settlements, &d.settings, period);
    let bank = month_bank(&d.days, &d.settlements, &d.settings, period);
    let pending_total: i32 = entries.iter().map(|e| e.morning_pending + e.evening_pending).sum();
    let unsettled = entries.iter().filter(|e| !e.fully_settled).count();

    rsx! {
        div { class: "page-head", div { h1 { "التسوية" } } }
        div { class: "card",
            div { class: "btnrow",
                button { class: "btn ghost", onclick: move |_| offset.set(offset() - 1), "اللي قبله" }
                button { class: "btn ghost", onclick: move |_| offset.set(0), "الفترة الحالية" }
                button { class: "btn ghost", disabled: offset() >= 0, onclick: move |_| offset.set((offset() + 1).min(0)), "اللي بعده" }
            }
            select { class: "period-select", aria_label: "اختيار الفترة",
                onchange: move |e| {
                    if let Ok(v) = e.value().parse::<i32>() { offset.set(v); }
                },
                for (off, label) in period_options(&d.settings, today) {
                    option { value: "{off}", selected: offset() == off, "{label}" }
                }
            }
            span { class: "pill", "{period_label_ar(period)}" }
            h2 { "تسوية آخر الشهر" }
            p { class: "small",
                "كل يوم ناقص بيتقسم جزئين: صباحي (تأخير بعد {fmt_hm12(d.settings.latest_entry)}) ومسائي (مشي بدري). "
                "سوّي كل جزء بإذن (لحد 120 دقيقة، وعدد الأذونات 2 بس في الفترة) أو مأمورية، أو اليوم كله إجازة. "
                "التسوية دي تخطيط وتسجيل عندك — التقديم الفعلي بيتم في البوابة، وعلّم «دخلته على السيستم» لما تقدمه."
            }
            div { class: "chips",
                div { class: "chip",
                    div { class: "v", "{bank.used} / 2" }
                    div { class: "l", "أذونات مستخدمة" }
                }
                div { class: "chip",
                    div { class: "v", "{fmt_minutes_ar(bank.covered_minutes)}" }
                    div { class: "l", "اتغطى بالأذونات" }
                }
                div { class: "chip",
                    div { class: "v", "{unsettled}" }
                    div { class: "l", "أيام لسه مش متسوية" }
                }
            }
            if pending_total > 0 {
                p { "لسه في {fmt_minutes_ar(pending_total)} مش متسوية الفترة دي." }
            } else if unsettled > 0 {
                p { "في أيام ناقصها بصمة ومقدار نقصها مش معروف — محتاجة تسوية صريحة تحت." }
            } else if !entries.is_empty() {
                p { "كل الأيام الناقصة متسوية" }
            }
        }
        if entries.is_empty() {
            div { class: "card empty-state",
                div { class: "es-ic", NavIcon { name: "scale" } }
                h3 { "مفيش أيام محتاجة تسوية" }
                p { "كل أيام الفترة دي محسومة — مفيش حاجة مستنياك هنا." }
            }
        }
        for entry in entries.clone() {
            {
                let st = d.settlements.get(&entry.date).cloned().unwrap_or_else(|| DaySettlement::new(entry.date));
                let rec = d.days.get(&entry.date).cloned();
                rsx! {
                    div { class: if entry.fully_settled { "card good" } else { "card warn" },
                        h3 { "{date_label_ar(entry.date)}"
                            if entry.is_missing { " — يوم بدون بصمة" }
                            if entry.missing_checkin { " — ناقص بصمة دخول" }
                            if entry.missing_checkout { " — ناقص بصمة خروج" }
                            if entry.fully_settled { " " }
                        }
                        if let Some(r) = &rec {
                            if !entry.is_missing {
                                p { class: "small",
                                    "دخول {r.in_time.map(fmt_hm).unwrap_or_else(|| \"-\".to_string())} • "
                                    "خروج {r.out_time.map(fmt_hm).unwrap_or_else(|| \"-\".to_string())}"
                                    if let Some(i) = r.in_time {
                                        " • انصراف مستهدف {fmt_hm12((i + d.settings.required_minutes()).rem_euclid(1440))}"
                                    }
                                }
                            }
                        }
                        if entry.morning_need > 0 || entry.missing_checkin {
                            if entry.missing_checkin {
                                p { "الصباحي: ناقص بصمة دخول — مقدار النقص مش معروف، التسوية هنا باختيار صريح (إذن/مأمورية) مش بصفر دقائق" }
                            } else {
                                p { "الصباحي (تأخير): {fmt_minutes_ar(entry.morning_need)}"
                                    if entry.morning_pending > 0 { " — لسه {fmt_minutes_ar(entry.morning_pending)}" }
                                }
                            }
                            InstrumentPicker { date: entry.date, part: Part::Morning, current: st.morning,
                                whole_day_leave: st.whole_day_leave, data, message }
                        }
                        if entry.evening_need > 0 || entry.missing_checkout {
                            if entry.missing_checkout {
                                p { "المسائي: ناقص بصمة خروج — مقدار النقص مش معروف، التسوية هنا باختيار صريح (إذن/مأمورية) مش بصفر دقائق" }
                            } else {
                                p { "المسائي (مشي بدري): {fmt_minutes_ar(entry.evening_need)}"
                                    if entry.evening_pending > 0 { " — لسه {fmt_minutes_ar(entry.evening_pending)}" }
                                }
                            }
                            InstrumentPicker { date: entry.date, part: Part::Evening, current: st.evening,
                                whole_day_leave: st.whole_day_leave, data, message }
                        }
                        if !entry.fully_settled {
                            div { class: "btnrow",
                                button {
                                    class: "btn ghost",
                                    onclick: move |_| {
                                        req_prefill.set(Some(prefill_for_deficit(
                                            entry.date,
                                            entry.morning_pending > 0 || entry.missing_checkin,
                                        )));
                                        tab.set(Tab::Requests);
                                    },
                                    "طلب إذن لليوم ده"
                                }
                                button {
                                    class: "btn ghost",
                                    onclick: move |_| {
                                        req_prefill.set(Some(prefill_for_missing(
                                            entry.date, RequestKind::BusinessTrip)));
                                        tab.set(Tab::Requests);
                                    },
                                    "طلب مأمورية لليوم ده"
                                }
                            }
                        }
                        div { class: "kinds",
                            button {
                                class: if st.whole_day_leave { "sel" } else { "" },
                                aria_pressed: if st.whole_day_leave { "true" } else { "false" },
                                onclick: move |_| {
                                    let was = st.whole_day_leave;
                                    if let Some(e) = update_settlement(entry.date, data, |s| s.whole_day_leave = !s.whole_day_leave) {
                                        message.set(e);
                                        return;
                                    }
                                    message.set(if was {
                                        "اتشالت تسوية اليوم كله إجازة — دوس نفس الزر تاني لو عايز ترجعها".to_string()
                                    } else {
                                        "اتسوّى اليوم كله إجازة عندك — دي تسوية محلية، التقديم الفعلي في البوابة".to_string()
                                    });
                                },
                                if st.whole_day_leave { "اليوم كله إجازة — دوس للإلغاء" } else { "اليوم كله إجازة" }
                            }
                            button {
                                class: if st.entered_on_system { "sel" } else { "" },
                                onclick: move |_| {
                                    if let Some(e) = update_settlement(entry.date, data, |s| s.entered_on_system = !s.entered_on_system) {
                                        message.set(e);
                                    }
                                },
                                if st.entered_on_system { "دخلته على السيستم — دوس للإلغاء" } else { "علّم إني دخلته على السيستم" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "android")]
fn update_settlement<F: FnOnce(&mut DaySettlement)>(
    date: Date,
    mut data: Signal<AppData>,
    f: F,
) -> Option<String> {
    let store = AppStore::device();
    let mut map = store.load_settlements();
    let entry = map.entry(date).or_insert_with(|| DaySettlement::new(date));
    f(entry);
    let err = store
        .save_settlements(&map)
        .err()
        .map(|e| save_error_ar("تسوية اليوم", &e));
    data.set(load_data());
    err
}

#[cfg(target_os = "android")]
#[component]
fn InstrumentPicker(
    date: Date,
    part: Part,
    current: Instrument,
    whole_day_leave: bool,
    data: Signal<AppData>,
    mut message: Signal<String>,
) -> Element {
    // Item 24: picking an instrument while the day is settled as a
    // whole-day leave cancels that leave — confirm first, never silent.
    let mut confirm_inst = use_signal(|| None::<Instrument>);
    let options = [
        (Instrument::Pending, "لسه مش متسوية"),
        (Instrument::Permission, "إذن"),
        (Instrument::Mission, "مأمورية"),
    ];
    let mut apply_msg = message;
    let mut apply = move |inst: Instrument| {
        if let Some(e) = update_settlement(date, data, |s| {
            s.whole_day_leave = false;
            match part {
                Part::Morning => s.morning = inst,
                Part::Evening => s.evening = inst,
            }
        }) {
            apply_msg.set(e);
        }
    };
    rsx! {
        if whole_day_leave {
            p { class: "small", "اليوم متسوّي إجازة يوم كامل — اختيار أي تسوية للجزء ده هيلغي إجازة اليوم الكامل." }
        }
        div { class: "kinds", role: "group",
            aria_label: if part == Part::Morning { "تسوية الجزء الصباحي" } else { "تسوية الجزء المسائي" },
            for (inst, label) in options {
                button {
                    class: if current == inst && !whole_day_leave { "sel" } else { "" },
                    aria_pressed: if current == inst && !whole_day_leave { "true" } else { "false" },
                    onclick: move |_| {
                        if whole_day_leave {
                            confirm_inst.set(Some(inst));
                        } else {
                            apply(inst);
                        }
                    },
                    "{label}"
                }
            }
        }
        if let Some(inst) = confirm_inst() {
            p { class: "alert warn", role: "alert",
                "ده هيلغي تسوية «اليوم كله إجازة» لليوم ده. متأكد؟"
            }
            div { class: "btnrow",
                button {
                    class: "btn",
                    onclick: move |_| {
                        confirm_inst.set(None);
                        apply(inst);
                        message.set("اتلغت إجازة اليوم الكامل واتسوّى الجزء بالاختيار الجديد — تقدر ترجع تختار «اليوم كله إجازة» تحت".to_string());
                    },
                    "أيوه، إلغاء إجازة اليوم الكامل"
                }
                button {
                    class: "btn ghost",
                    onclick: move |_| confirm_inst.set(None),
                    "لأ، خلي اليوم كله إجازة"
                }
            }
        }
    }
}

// ------------------------------------------------------------ Day editor (manual + classify)

#[cfg(target_os = "android")]
const CLASSIFY_KINDS: [&str; 9] = [
    "إجازة عارضة", "إجازة سنوية", "إجازة مرضية", "إجازة بدون مرتب",
    "إجازة أخرى", "مأمورية", "غياب", "اشتغلت بس نسيت أبصم", "أخرى",
];

#[cfg(target_os = "android")]
#[component]
fn DayEditor(
    mut data: Signal<AppData>,
    date: Date,
    mut editor_date: Signal<Option<Date>>,
    mut message: Signal<String>,
) -> Element {
    let d = data();
    let existing = d.days.get(&date).cloned();
    let mut in_text = use_signal(|| {
        existing.as_ref().and_then(|r| r.in_time).map(fmt_hm).unwrap_or_default()
    });
    let mut out_text = use_signal(|| {
        existing.as_ref().and_then(|r| r.out_time).map(fmt_hm).unwrap_or_default()
    });
    // Item 21: punch-vs-classification is an explicit first choice, and
    // the classification kind has NO default. Existing data preselects
    // only its own mode/kind.
    let mut mode = use_signal(|| {
        match &existing {
            Some(r) if r.classification_type.is_some() && r.in_time.is_none() => "classify",
            Some(r) if r.in_time.is_some() => "punch",
            _ => "",
        }
        .to_string()
    });
    let mut kind = use_signal(|| {
        existing
            .as_ref()
            .and_then(|r| r.classification_type.clone())
            .unwrap_or_default()
    });
    let mut note = use_signal(|| {
        existing
            .as_ref()
            .and_then(|r| r.classification_note.clone())
            .unwrap_or_default()
    });
    let mut error = use_signal(String::new);
    let mut confirm_delete = use_signal(String::new);
    let mut deleted_snapshot = use_signal(|| None::<DayRecord>);
    let is_mission = kind() == "مأمورية";
    let has_manual = existing.as_ref().map(|r| r.manual_entry).unwrap_or(false);
    let has_classification =
        existing.as_ref().map(|r| r.classification_type.is_some()).unwrap_or(false);
    let has_punch = existing.as_ref().map(|r| r.in_time.is_some()).unwrap_or(false);

    rsx! {
        div { class: "fullsheet", role: "dialog", aria_modal: "true",
            aria_label: "محرر يوم {date_label_ar(date)}",
            div { class: "sheet-head",
                h2 { "تعديل يوم {date_label_ar(date)}" }
                button {
                    class: "icon-btn",
                    aria_label: "إغلاق المحرر من غير حفظ",
                    onclick: move |_| editor_date.set(None),
                    NavIcon { name: "x" }
                }
            }
            if let Some(_snap) = deleted_snapshot() {
                div { class: "card warn", role: "status",
                    p { "اتمسح اللي كان متسجل لليوم ده." }
                    button {
                        class: "btn ghost",
                        onclick: move |_| {
                            if let Some(snap) = deleted_snapshot() {
                                let store = AppStore::device();
                                let mut days = store.load_days();
                                days.insert(date, snap);
                                match store.save_days(&days) {
                                    Ok(()) => {
                                        deleted_snapshot.set(None);
                                        message.set("رجعنا اليوم زي ما كان".to_string());
                                        data.set(load_data());
                                        editor_date.set(None);
                                    }
                                    Err(e) => message.set(save_error_ar("استرجاع اليوم", &e)),
                                }
                            }
                        },
                        "تراجع — رجّع اليوم زي ما كان"
                    }
                }
            }
            div { class: "card",
                p { class: "small", "اليوم ده عندك بصمة ولا محتاج تصنيف؟ اختار واحدة — مش الاتنين." }
                div { class: "seg", role: "group", aria_label: "نوع تسجيل اليوم",
                    button {
                        class: if mode() == "punch" { "sel" } else { "" },
                        aria_pressed: if mode() == "punch" { "true" } else { "false" },
                        onclick: move |_| { mode.set("punch".to_string()); error.set(String::new()); },
                        "عندي بصمة"
                    }
                    button {
                        class: if mode() == "classify" { "sel" } else { "" },
                        aria_pressed: if mode() == "classify" { "true" } else { "false" },
                        onclick: move |_| { mode.set("classify".to_string()); error.set(String::new()); },
                        "مفيش بصمة — تصنيف"
                    }
                }
                if mode().is_empty() {
                    p { class: "small", "اختار فوق عشان تكمل." }
                }
                if mode() == "punch" {
                    p { class: "small",
                        "اكتب وقت الدخول والخروج زي ما بصمت فعليًا (مثال 08:15). الخروج ممكن تسيبه فاضي لو لسه ما خرجتش. "
                        "دي بصمة يدوية محلية لمتابعتك انت، مش تسجيل رسمي في السيستم ومش بتتبعت للبوابة. لو المزامنة جابت البصمة الرسمية هتحل محل اليدوية."
                        if has_classification { " حفظ البصمة هيلغي تصنيف اليوم الحالي." }
                    }
                    div { class: "row2",
                        div {
                            label { class: "f", r#for: "day-in", "وقت الدخول" }
                            input { id: "day-in", r#type: "text", value: "{in_text()}", placeholder: "08:15",
                                inputmode: "numeric",
                                oninput: move |e| in_text.set(e.value()) }
                        }
                        div {
                            label { class: "f", r#for: "day-out", "وقت الخروج" }
                            input { id: "day-out", r#type: "text", value: "{out_text()}", placeholder: "16:30",
                                inputmode: "numeric",
                                oninput: move |e| out_text.set(e.value()) }
                        }
                    }
                    div { class: "btnrow",
                        button {
                            class: "btn ghost",
                            onclick: move |_| {
                                let (_, now_mins, _) = today_now();
                                in_text.set(fmt_hm(now_mins));
                            },
                            "دخول دلوقتي (يدوي)"
                        }
                        button {
                            class: "btn ghost",
                            onclick: move |_| {
                                let (_, now_mins, _) = today_now();
                                out_text.set(fmt_hm(now_mins));
                            },
                            "خروج دلوقتي (يدوي)"
                        }
                    }
                }
                if mode() == "classify" {
                    p { class: "small",
                        "اختار نوع التصنيف بنفسك — مفيش نوع مختار جاهز."
                        if has_punch { " حفظ التصنيف هيمسح أوقات البصمة المسجلة لليوم ده عندك (المزامنة تقدر ترجع بصمة البوابة)." }
                    }
                    div { class: "kinds", role: "group", aria_label: "نوع التصنيف",
                        for k in CLASSIFY_KINDS {
                            button {
                                class: if kind() == k { "sel" } else { "" },
                                aria_pressed: if kind() == k { "true" } else { "false" },
                                onclick: move |_| kind.set(k.to_string()),
                                "{k}"
                            }
                        }
                    }
                    label { class: "f", r#for: "day-note",
                        if is_mission { "روحت فين؟ (لازم تكتب المكان)" }
                        else if kind() == "إجازة أخرى" || kind() == "أخرى" { "اكتب النوع / ملحوظة" }
                        else { "ملحوظة (اختياري)" }
                    }
                    input { id: "day-note", class: "rtl", r#type: "text", value: "{note()}",
                        oninput: move |e| note.set(e.value()) }
                    if is_mission && note().trim().is_empty() {
                        p { class: "field-err", "للمأمورية لازم تكتب روحت فين." }
                    }
                }
                if !error().is_empty() {
                    p { class: "alert bad", role: "alert", "{error()}" }
                }
                if !mode().is_empty() {
                    button {
                        class: "btn",
                        onclick: move |_| {
                            let store = AppStore::device();
                            let mut days = store.load_days();
                            let settings = store.load_settings();
                            let holidays = store.holiday_dates();
                            let (today, _, _) = today_now();
                            if mode() == "punch" {
                                let in_t = if in_text().trim().is_empty() { None } else { parse_hm(in_text().trim()) };
                                let out_t = if out_text().trim().is_empty() { None } else { parse_hm(out_text().trim()) };
                                let err = if !in_text().trim().is_empty() && in_t.is_none() {
                                    "وقت الدخول مش مفهوم — اكتبه زي 08:15"
                                } else if !out_text().trim().is_empty() && out_t.is_none() {
                                    "وقت الخروج مش مفهوم — اكتبه زي 16:30"
                                } else if in_t.is_none() && out_t.is_some() {
                                    "اكتب وقت الدخول الأول"
                                } else if in_t.is_none() {
                                    "اكتب وقت الدخول على الأقل"
                                } else { "" };
                                if !err.is_empty() {
                                    error.set(err.to_string());
                                    return;
                                }
                                let rec = days.entry(date).or_insert_with(|| DayRecord::new(date));
                                rec.in_time = in_t;
                                rec.out_time = out_t;
                                rec.manual_entry = true;
                                rec.manual_in = in_t.is_some();
                                rec.manual_out = out_t.is_some();
                                rec.classification_type = None;
                                rec.classification_note = None;
                                rec.worked_minutes = 0;
                                rec.closed = false;
                                enrich(rec, &settings, &holidays, &BTreeSet::new(), today);
                                if let Err(e) = store.save_days(&days) {
                                    error.set(save_error_ar("البصمة اليدوية", &e));
                                    return;
                                }
                                message.set(format!("اتحفظت البصمة اليدوية ليوم {date}"));
                            } else {
                                if kind().is_empty() {
                                    error.set("اختار نوع التصنيف الأول".to_string());
                                    return;
                                }
                                if kind() == "مأمورية" && note().trim().is_empty() {
                                    error.set("للمأمورية لازم تكتب روحت فين".to_string());
                                    return;
                                }
                                let rec = days.entry(date).or_insert_with(|| DayRecord::new(date));
                                rec.in_time = None;
                                rec.out_time = None;
                                rec.manual_entry = false;
                                rec.manual_in = false;
                                rec.manual_out = false;
                                rec.worked_minutes = 0;
                                rec.closed = false;
                                rec.classification_type = Some(kind());
                                rec.classification_note = if note().trim().is_empty() {
                                    None
                                } else {
                                    Some(note().trim().to_string())
                                };
                                rec.status = if kind() == "مأمورية" { DayStatus::Mission } else { DayStatus::Classified };
                                enrich(rec, &settings, &holidays, &BTreeSet::new(), today);
                                if let Err(e) = store.save_days(&days) {
                                    error.set(save_error_ar("تصنيف اليوم", &e));
                                    return;
                                }
                                message.set(format!("اتصنّف يوم {date}: {}", kind()));
                            }
                            data.set(load_data());
                            if let Some(e) = refresh_reminder(&data()) {
                                message.set(e);
                            } else if let Some(e) = refresh_v27(&data()) {
                                message.set(e);
                            }
                            editor_date.set(None);
                        },
                        "حفظ اليوم"
                    }
                }
                if has_manual || has_classification {
                    if confirm_delete().is_empty() {
                        button {
                            class: "btn danger",
                            onclick: move |_| confirm_delete.set("yes".to_string()),
                            if has_manual { "مسح البصمة اليدوية" } else { "مسح التصنيف" }
                        }
                    } else {
                        p { class: "alert warn", role: "alert",
                            "متأكد؟ هيمسح التسجيل الحالي لليوم ده، وتقدر تتراجع بعدها على طول من نفس الشاشة."
                        }
                        div { class: "btnrow",
                            button {
                                class: "btn danger",
                                onclick: move |_| {
                                    deleted_snapshot.set(existing.clone());
                                    confirm_delete.set(String::new());
                                    let store = AppStore::device();
                                    let mut days = store.load_days();
                                    if let Some(rec) = days.get_mut(&date) {
                                        rec.in_time = None;
                                        rec.out_time = None;
                                        rec.manual_entry = false;
                                        rec.manual_in = false;
                                        rec.manual_out = false;
                                        rec.classification_type = None;
                                        rec.classification_note = None;
                                        rec.worked_minutes = 0;
                                        rec.closed = false;
                                        let settings = store.load_settings();
                                        let holidays = store.holiday_dates();
                                        let (today, _, _) = today_now();
                                        rec.status = DayStatus::Work;
                                        enrich(rec, &settings, &holidays, &BTreeSet::new(), today);
                                    }
                                    match store.save_days(&days) {
                                        Ok(()) => message.set("اتمسح تسجيل اليوم — تقدر تتراجع من المحرر".to_string()),
                                        Err(e) => message.set(save_error_ar("مسح تسجيل اليوم", &e)),
                                    }
                                    data.set(load_data());
                                },
                                "أيوه، امسح"
                            }
                            button {
                                class: "btn ghost",
                                onclick: move |_| confirm_delete.set(String::new()),
                                "لأ، خليه"
                            }
                        }
                    }
                }
                button { class: "btn ghost", onclick: move |_| editor_date.set(None), "إغلاق من غير حفظ" }
            }
        }
    }
}


// ------------------------------------------------------------ Requests (Phase 3)

#[cfg(target_os = "android")]
#[component]
fn ReviewCard(
    mut data: Signal<AppData>,
    mut message: Signal<String>,
    mut review: Signal<Option<ReviewState>>,
    mut req_busy: Signal<String>,
    mut req_job: Signal<String>,
    mut guard: Signal<SubmitGuard>,
) -> Element {
    let Some(state) = review() else {
        return rsx! {};
    };
    let phase = guard().phase;
    let busy = !req_busy().is_empty();
    rsx! {
        div { class: "fullsheet", role: "dialog", aria_modal: "true",
            aria_label: "مراجعة الطلب قبل التقديم",
            div { class: "sheet-head",
                h2 { "مراجعة قبل التقديم" }
                if phase != SubmitPhase::Submitting {
                    button {
                        class: "icon-btn",
                        aria_label: "رجوع للتعديل وإلغاء المراجعة",
                        onclick: move |_| {
                            let mut g = guard();
                            g.cancel_prepared();
                            guard.set(g);
                            review.set(None);
                        },
                        NavIcon { name: "x" }
                    }
                }
            }
            div { class: if state.ready && state.outcome.ok { "card good" } else { "card warn" },
            span { class: "pill", "الطلب مقفول للتعديل أثناء المراجعة" }
            h2 { " {state.draft.summary_ar()}" }
            if !state.ready {
                p { "بنفتح البوابة، نفحص النموذج، نملاه، ونقراه راجع — لسه ما اتقدّمش أي حاجة…" }
            } else {
                h3 { "اللي اخترته" }
                for (label, value) in state.draft.review_lines() {
                    div { class: "dayrow",
                        div { class: "d1", "{label}" }
                        div { class: "d2", "{value}" }
                    }
                }
                if !state.outcome.readback_lines.is_empty() {
                    h3 { "اللي اتقرا راجع من نموذج البوابة نفسه" }
                    for (label, value) in state.outcome.readback_lines.clone() {
                        div { class: "dayrow",
                            div { class: "d1", "{label}" }
                            div { class: "d2", "{value}" }
                        }
                    }
                }
                for blocker in state.outcome.blockers.clone() {
                    p { " {blocker}" }
                }
                if state.outcome.ok {
                    p { class: "small",
                        "لو دوست تأكيد، هنرجع للبوابة نملا نفس القيم ونتأكد إنها مطابقة للمراجعة دي، "
                        "وبعدين ندوس زر التقديم في البوابة مرة واحدة بس ونقرا قائمة طلباتك للتحقق. مفيش إعادة تلقائية أبدًا."
                    }
                }
            }
            if phase == SubmitPhase::Submitting {
                p { "بيتم التقديم والتحقق من القائمة دلوقتي — ما تقفلش التطبيق…" }
            } else if phase == SubmitPhase::Unknown {
                p { "نتيجة التقديم ده مش معروفة — ما تقدّمش تاني قبل ما تتأكد من القائمة (زامن الطلبات)." }
            }
            if state.ready && state.outcome.ok && phase == SubmitPhase::Prepared {
                button {
                    class: "btn",
                    disabled: busy,
                    onclick: move |_| {
                        // Critique 5 order: generate the job_id FIRST,
                        // begin_submit (persists pending + pre-submit
                        // snapshot), CHECK the save — only then send
                        // the portal job with the SAME id. A failed
                        // begin/save means nothing is sent and the
                        // guard stays Prepared for a safe retry.
                        if busy || guard().phase != SubmitPhase::Prepared {
                            message.set("التقديم مش جاهز للتأكيد أو اتأكد قبل كده".to_string());
                            return;
                        }
                        let draft = state.draft.clone();
                        let (_, _, stamp) = today_now();
                        let job_id = new_job_id();
                        let store = AppStore::device();
                        let mut req = store.load_requests();
                        if let Err(e) = req.begin_submit(&job_id, draft.clone(), &stamp) {
                            message.set(e);
                            return;
                        }
                        if let Err(e) = store.save_requests(&req) {
                            message.set(format!(
                                "{} — التقديم ما اتبعتش، جرّب تاني",
                                save_error_ar("حالة التقديم قبل الإرسال", &e)
                            ));
                            return;
                        }
                        let mut g = guard();
                        if g.confirm().is_err() {
                            // Persisted pending exists but nothing was
                            // sent: surface honestly, do not send.
                            message.set(
                                "تحذير: التقديم اتسجل محليًا بس التأكيد اترفض — ما اتبعتش حاجة للبوابة، زامن الطلبات واتأكد قبل أي محاولة"
                                    .to_string(),
                            );
                            data.set(load_data());
                            return;
                        }
                        g.job_id = job_id.clone();
                        guard.set(g);
                        send_request_job_with_id(
                            &job_id,
                            "submit",
                            draft.kind,
                            Some(draft.payload()),
                            Some(state.expected.clone()),
                            None,
                        );
                        req_job.set(job_id);
                        req_busy.set("بيتم التقديم والتحقق من القائمة…".to_string());
                        data.set(load_data());
                    },
                    "أيوه، قدّم الطلب ده"
                }
            }
            if phase != SubmitPhase::Submitting {
                button {
                    class: "btn ghost",
                    onclick: move |_| {
                        let mut g = guard();
                        g.cancel_prepared();
                        guard.set(g);
                        review.set(None);
                    },
                    "رجوع للتعديل — إلغاء المراجعة دي من غير تقديم"
                }
                p { class: "small",
                    "الرجوع للتعديل بيلغي فحص البوابة ده؛ أي تعديل بعدها هيحتاج فحص ومراجعة من جديد، "
                    "عشان اللي يتقدّم يكون هو اللي راجعته بالظبط."
                }
            }
            }
        }
    }
}

#[cfg(target_os = "android")]
#[component]
fn RequestsTab(
    mut data: Signal<AppData>,
    mut message: Signal<String>,
    mut req_prefill: Signal<Option<RequestPrefill>>,
    mut review: Signal<Option<ReviewState>>,
    mut req_busy: Signal<String>,
    mut req_job: Signal<String>,
    mut guard: Signal<SubmitGuard>,
) -> Element {
    let d = data();
    let (today, _, _) = today_now();
    let prefill = req_prefill();
    let initial = prefill
        .as_ref()
        .map(|p| p.to_draft(today))
        .unwrap_or_else(|| RequestDraft::new(RequestKind::BusinessTrip, today));
    let mut kind = use_signal(|| initial.kind);
    let mut leave_type = use_signal(|| {
        if initial.kind == RequestKind::Leave {
            initial.type_text.clone()
        } else {
            "Annual Leave 15".to_string()
        }
    });
    let mut attendance = use_signal(|| initial.attendance.clone());
    let mut date = use_signal(|| initial.date.clone());
    let mut date_to = use_signal(|| initial.date_to.clone());
    let mut duration = use_signal(|| {
        if initial.duration.is_empty() { "1".to_string() } else { initial.duration.clone() }
    });
    let mut location = use_signal(|| initial.location.clone());
    let mut reason = use_signal(|| initial.reason.clone());
    let mut open_only = use_signal(|| false);
    let mut req_search = use_signal(String::new);
    let mut req_kind_filter = use_signal(|| 0i32); // 0 الكل 1 مأمورية 2 إجازة 3 إذن
    let mut show_form = use_signal(|| prefill.is_some());
    let mut confirm_cancel_key = use_signal(String::new);
    let mut threshold = use_signal(|| d.settings.open_request_days.to_string());

    let draft = RequestDraft {
        kind: kind(),
        type_text: match kind() {
            RequestKind::BusinessTrip => "مأمورية عمل".to_string(),
            RequestKind::Leave => leave_type(),
            RequestKind::TimeOff => "إذن راحة".to_string(),
        },
        attendance: if kind() == RequestKind::Leave {
            String::new()
        } else {
            attendance()
        },
        date: date(),
        date_to: if kind() == RequestKind::Leave { date_to() } else { String::new() },
        duration: duration(),
        location: location(),
        reason: reason(),
    };
    let validation = validate_draft(&draft, &d.requests.balances, &d.requests.requests, today);
    let draft_for_save = draft.clone();
    let busy = !req_busy().is_empty();
    let pending = d.requests.pending.clone();
    let open_count = d.requests.requests.iter().filter(|r| is_open_status(&r.status)).count();
    let q = req_search().trim().to_string();
    let rows: Vec<MyRequest> = d
        .requests
        .requests
        .iter()
        .filter(|r| !open_only() || is_open_status(&r.status))
        .filter(|r| match req_kind_filter() {
            1 => r.kind == RequestKind::BusinessTrip,
            2 => r.kind == RequestKind::Leave,
            3 => r.kind == RequestKind::TimeOff,
            _ => true,
        })
        .filter(|r| {
            q.is_empty()
                || r.title_ar().contains(&q)
                || r.detail.contains(&q)
                || r.status.contains(&q)
                || r.date.map(|x| x.to_string().contains(&q)).unwrap_or(false)
        })
        .cloned()
        .collect();
    let pending_cancel = d.requests.pending_cancel.clone();
    let can_prepare = validation.ok()
        && !busy
        && pending.is_none()
        && pending_cancel.is_none()
        && guard().can_prepare()
        && review().is_none();
    // Acknowledgement is disabled while busy/submitting and until a
    // proven-complete list sync after the unknown outcome (critique 5).
    let can_ack = guard().can_acknowledge_unknown(busy);
    let drafts_queue = basmety::pro::DraftQueue::from_json_string(
        &AppStore::device().load_drafts_raw(),
    )
    .unwrap_or_default();
    let perm_period = period_containing(today, &d.settings);
    let (perm_used, perm_total, perm_remaining) =
        permission_counter(&d.days, &d.settlements, &d.settings, perm_period);

    rsx! {
        div { class: "page-head",
            div {
                h1 { "الطلبات" }
                div { class: "sub", "آخر مزامنة: {fmt_last_sync_ar(&d.requests.last_sync)}" }
            }
            div { class: "head-actions",
                button {
                    class: "icon-btn",
                    title: "زامن الطلبات والأرصدة", aria_label: "زامن الطلبات والأرصدة",
                    disabled: busy,
                    onclick: move |_| {
                        // Silent sync: no busy card, no message; the
                        // refresh button disables (busy state) and
                        // «آخر مزامنة» updates when done.
                        let job_id = send_request_job("requests_sync", RequestKind::BusinessTrip, None, None, None);
                        req_job.set(job_id);
                        req_busy.set("sync".to_string());
                    },
                    NavIcon { name: "refresh" }
                }
                button {
                    class: "head-btn",
                    onclick: move |_| show_form.set(!show_form()),
                    NavIcon { name: "plus" }
                    "طلب جديد"
                }
            }
        }

        if let Some(p) = pending.clone() {
            div { class: "card bad",
                h2 {
                    if p.phase == "submitting" { "في تقديم لسه شغال أو نتيجته مش معروفة" }
                    else { "في تقديم نتيجته مش معروفة" }
                }
                p { "{p.draft.summary_ar()} — بدأ {p.started_at}" }
                p { class: "small",
                    "ممكن يكون وصل للبوابة وممكن لأ. ما تقدّمش نفس الطلب تاني قبل ما تتأكد: "
                    "زامن الطلبات من هنا أو افتح قائمة البوابة وشوفه بنفسك."
                }
                button {
                    class: "btn",
                    disabled: busy,
                    onclick: move |_| {
                        let job_id = send_request_job("requests_sync", RequestKind::BusinessTrip, None, None, None);
                        req_job.set(job_id);
                        req_busy.set("sync".to_string());
                    },
                    "زامن الطلبات للتحقق"
                }
                if !can_ack {
                    p { class: "small",
                        "زر التأكيد هيتفتح بعد مزامنة كاملة مثبتة للطلبات وانت مش في نص عملية — عشان ما نقرّش بنتيجة مجهولة من غير ما نشوف القائمة."
                    }
                }
                button {
                    class: "btn ghost",
                    disabled: !can_ack,
                    onclick: move |_| {
                        // No force-Idle: both the guard and the
                        // persisted pending must accept the ack, and
                        // the save must succeed (critique 5/7).
                        let mut g = guard();
                        if let Err(e) = g.acknowledge_unknown_busy(busy) {
                            message.set(e);
                            return;
                        }
                        let store = AppStore::device();
                        let mut req = store.load_requests();
                        if let Err(e) =
                            req.acknowledge_unknown_submit(busy, guard().list_synced_after_unknown)
                        {
                            message.set(e);
                            return;
                        }
                        if let Err(e) = store.save_requests(&req) {
                            message.set(save_error_ar("إقرار نتيجة التقديم", &e));
                            return;
                        }
                        guard.set(g);
                        review.set(None);
                        message.set("تمام — اتشال تنبيه النتيجة المجهولة بعد تأكيدك".to_string());
                        data.set(load_data());
                    },
                    "اتأكدت من القائمة بنفسي"
                }
            }
        }

        if let Some(pc) = pending_cancel.clone() {
            div { class: "card bad",
                h2 { "في إلغاء نتيجته مش معروفة" }
                p { class: "small",
                    "إلغاء طلب {pc.kind.label_ar()} بدأ {pc.started_at} ونتيجته لسه مش محسومة. "
                    "الدوس على إلغاء مش معناه إنه اتلغى — زامن الطلبات واتأكد من حالة الطلب في القائمة قبل أي محاولة إلغاء تانية."
                }
                button {
                    class: "btn",
                    disabled: busy,
                    onclick: move |_| {
                        let job_id = send_request_job("requests_sync", RequestKind::BusinessTrip, None, None, None);
                        req_job.set(job_id);
                        req_busy.set("sync".to_string());
                    },
                    "زامن الطلبات للتحقق من الإلغاء"
                }
            }
        }

        if busy && req_busy() != "sync" {
            div { class: "card",
                p { " {req_busy()}" }
                if guard().phase != SubmitPhase::Submitting && pending_cancel.is_none() {
                    button {
                        class: "btn ghost",
                        onclick: move |_| {
                            req_busy.set(String::new());
                            req_job.set(String::new());
                            let mut g = guard();
                            g.cancel_prepared();
                            guard.set(g);
                            review.set(None);
                            message.set("اتلغى الانتظار — لو البوابة لسه مفتوحة ارجع منها".to_string());
                        },
                        "إلغاء الانتظار"
                    }
                }
            }
        }

        div { class: "card",
            h2 { "أرصدتك" }
            if !d.requests.last_error.is_empty() {
                p { class: "alert warn", "{d.requests.last_error}" }
                if !d.requests.last_error_details.is_empty() {
                    details { class: "diag-details",
                        summary { "تفاصيل" }
                        p { class: "small", "{d.requests.last_error_details}" }
                        button {
                            class: "btn ghost",
                            onclick: {
                                let details = d.requests.last_error_details.clone();
                                move |_| {
                                    let details = details.clone();
                                    spawn(async move {
                                        let js = format!(
                                            "try {{ await navigator.clipboard.writeText({}); }} catch (e) {{}} return 1;",
                                            Value::Str(details).to_string_compact()
                                        );
                                        let _ = dioxus::document::eval(&js).await;
                                    });
                                }
                            },
                            "انسخ التفاصيل"
                        }
                    }
                }
            }
            if d.requests.balances.is_empty() {
                div { class: "empty-state",
                    div { class: "es-ic", NavIcon { name: "refresh" } }
                    h3 { "لسه مفيش أرصدة متزامنة" }
                    p { "دوس أيقونة المزامنة فوق وهنقرا قوائم المأموريات والإجازات والأذونات وأرصدتها من البوابة." }
                }
            } else {
                for b in d.requests.balances.clone() {
                    div { class: "dayrow",
                        div {
                            div { class: "d1", "{b.label_ar()}" }
                            div { class: "d2",
                                "من أصل {fmt_days_ar(b.total)}"
                                if b.pending > 0 { " • قيد المراجعة {b.pending}" }
                                if b.approved > 0 { " • معتمد {b.approved}" }
                            }
                        }
                        span {
                            class: if b.available > 0 { "tag ok" } else { "tag bad" },
                            "متبقي {b.available}"
                        }
                    }
                }
            }
            p { class: "small",
                match d.state.session_hint.as_str() {
                    "alive" => "جلسة البوابة شغالة",
                    "login" => "جلسة البوابة انتهت — المزامنة هتطلب تسجيل دخولك في صفحة الجامعة",
                    _ => "كلمة السر بتتكتب في صفحة الجامعة نفسها — التطبيق ما بيستلمهاش ولا بيحفظها",
                }
            }
        }

        if show_form() {
        div { class: "card",
            h2 { "طلب جديد" }
            p { class: "small",
                "أذونات الفترة دي: استخدمت {perm_used} من {perm_total} — فاضلك {perm_remaining}"
            }
            if perm_remaining <= 0 {
                p { class: "alert warn", role: "alert",
                    "مفيش أذونات متبقية في الفترة دي حسب حساب بصمتي — راجع تسويتك قبل ما تقدّم إذن جديد."
                }
            }
            if prefill.is_some() {
                p { class: "small", "اتعبّى كبداية من الناقص/التسوية — راجعه وعدّل براحتك قبل المراجعة." }
            }
            div { class: "seg",
                for (k, label) in [
                    (RequestKind::BusinessTrip, "مأمورية"),
                    (RequestKind::Leave, "إجازة"),
                    (RequestKind::TimeOff, "إذن راحة"),
                ] {
                    button {
                        class: if kind() == k { "sel" } else { "" },
                        aria_pressed: if kind() == k { "true" } else { "false" },
                        onclick: move |_| {
                            kind.set(k);
                            attendance.set(match k {
                                RequestKind::BusinessTrip => "يوم".to_string(),
                                RequestKind::TimeOff => "بصمة دخول".to_string(),
                                RequestKind::Leave => String::new(),
                            });
                            req_prefill.set(None);
                        },
                        "{label}"
                    }
                }
            }
            match kind() {
                RequestKind::BusinessTrip => rsx! {
                    div { class: "f", "حالة الحضور" }
                    div { class: "kinds",
                        for a in ATTENDANCE_BT {
                            button {
                                class: if attendance() == a { "sel" } else { "" },
                                aria_pressed: if attendance() == a { "true" } else { "false" },
                                onclick: move |_| attendance.set(a.to_string()),
                                "{a}"
                            }
                        }
                    }
                    p { class: "small", "«يوم» = المدة بالأيام، وبصمة دخول/خروج = المدة بالساعات." }
                },
                RequestKind::Leave => rsx! {
                    div { class: "f", "نوع الإجازة" }
                    div { class: "kinds",
                        for (en, ar) in LEAVE_TYPES {
                            button {
                                class: if leave_type() == en { "sel" } else { "" },
                                aria_pressed: if leave_type() == en { "true" } else { "false" },
                                onclick: move |_| leave_type.set(en.to_string()),
                                "{ar}"
                            }
                        }
                    }
                },
                RequestKind::TimeOff => rsx! {
                    div { class: "f", "الإذن على بصمة" }
                    div { class: "kinds",
                        for a in ATTENDANCE_TO {
                            button {
                                class: if attendance() == a { "sel" } else { "" },
                                aria_pressed: if attendance() == a { "true" } else { "false" },
                                onclick: move |_| attendance.set(a.to_string()),
                                "{a}"
                            }
                        }
                    }
                    p { class: "small", "الإذن ساعتين على البصمة، والحد إذنان في الشهر — مفيش حقول وقت في البوابة." }
                },
            }
            label { class: "f", r#for: "req-date",
                if kind() == RequestKind::Leave { "تاريخ البداية" } else { "التاريخ" }
            }
            DatePicker { id: "req-date", value: date, today, placeholder: "اختار التاريخ", allow_clear: false }
            div { class: "kinds",
                button { onclick: move |_| date.set(today.add_days(-1).to_string()), "امبارح" }
                button { onclick: move |_| date.set(today.to_string()), "النهاردة" }
                button { onclick: move |_| date.set(today.add_days(1).to_string()), "بكرة" }
            }
            if kind() == RequestKind::Leave {
                label { class: "f", r#for: "req-date-to", "تاريخ النهاية (سيبه فاضي لو يوم واحد)" }
                DatePicker { id: "req-date-to", value: date_to, today, placeholder: "يوم واحد — من غير نهاية", allow_clear: true }
                if let Some(days) = draft.leave_days() {
                    if days > 0 { p { class: "small", "المدة: {fmt_days_ar(days)}" } }
                }
            }
            if kind() == RequestKind::BusinessTrip {
                label { class: "f", r#for: "req-duration",
                    if attendance() == "يوم" { "المدة (أيام)" } else { "المدة (ساعات)" }
                }
                input { id: "req-duration", r#type: "number", value: "{duration()}",
                    oninput: move |e| duration.set(e.value()) }
                label { class: "f", r#for: "req-location", "روحت فين؟ (المكان — مطلوب)" }
                input { id: "req-location", class: "rtl", r#type: "text", value: "{location()}",
                    placeholder: "مثال: معهد الحوكمة",
                    oninput: move |e| location.set(e.value()) }
            } else {
                label { class: "f", r#for: "req-reason", "السبب (اختياري)" }
                input { id: "req-reason", class: "rtl", r#type: "text", value: "{reason()}",
                    oninput: move |e| reason.set(e.value()) }
            }
            for err in validation.errors.clone() {
                p { class: "alert bad", role: "alert", "{err}" }
            }
            for warn in validation.warnings.clone() {
                p { class: "alert warn", "{warn}" }
            }
            button {
                class: "btn",
                disabled: !can_prepare,
                onclick: move |_| {
                    review.set(Some(ReviewState {
                        draft: draft.clone(),
                        outcome: PrepareOutcome::default(),
                        expected: Value::Null,
                        ready: false,
                    }));
                    req_prefill.set(None);
                    let job_id = send_request_job(
                        "prepare",
                        draft.kind,
                        Some(draft.payload()),
                        None,
                        None,
                    );
                    req_job.set(job_id);
                    req_busy.set("بنفحص النموذج في البوابة ونملاه للمراجعة…".to_string());
                },
                "فحص ومراجعة قبل التقديم ←"
            }
            p { class: "small",
                "الخطوة دي بتفحص نموذج البوابة وتملى وتقرا راجع بس — التقديم الفعلي بعد مراجعتك وتأكيدك الصريح."
            }
            button {
                class: "btn ghost",
                onclick: move |_| {
                    let store = AppStore::device();
                    let mut q = basmety::pro::DraftQueue::from_json_string(&store.load_drafts_raw())
                        .unwrap_or_default();
                    if q.add(draft_for_save.clone()) {
                        match store.save_drafts_raw(&q.to_json_string()) {
                            Ok(()) => {
                                haptic();
                                message.set(if d.online {
                                    "اتحفظت مسودة الطلب على جهازك — ابعته وقت ما تحب من قائمة المسودات".to_string()
                                } else {
                                    "أنت أوفلاين — اتحفظت المسودة، ولما النت يرجع ابعتها بتأكيدك من قائمة المسودات".to_string()
                                });
                                data.set(load_data());
                            }
                            Err(e) => message.set(save_error_ar("مسودة الطلب", &e)),
                        }
                    } else {
                        message.set("المسودة دي محفوظة قبل كده بنفس البيانات".to_string());
                    }
                },
                "احفظ كمسودة (تشتغل أوفلاين)"
            }
        }

        }

        if !drafts_queue.is_empty() {
            div { class: "card",
                h2 { "مسودات محفوظة ({drafts_queue.len()})" }
                p { class: "small",
                    "المسودات دي على جهازك بس ولسه ما اتبعتتش للبوابة. "
                    if d.online { "النت شغال — تقدر تبعت أي مسودة دلوقتي بعد مراجعتها." }
                    else { "أنت أوفلاين — هتفضل محفوظة لحد ما النت يرجع وتبعتها بتأكيدك." }
                }
                for (idx, dr) in drafts_queue.drafts.clone().into_iter().enumerate() {
                    div { class: "dayrow",
                        div {
                            div { class: "d1", "{dr.summary_ar()}" }
                            div { class: "d2", "مسودة — لسه ما اتقدمتش" }
                        }
                        span { class: "tag dim", "مسودة" }
                    }
                    div { class: "btnrow",
                        button {
                            class: "btn ghost",
                            onclick: move |_| {
                                kind.set(dr.kind);
                                if dr.kind == RequestKind::Leave { leave_type.set(dr.type_text.clone()); }
                                attendance.set(dr.attendance.clone());
                                date.set(dr.date.clone());
                                date_to.set(dr.date_to.clone());
                                duration.set(if dr.duration.is_empty() { "1".to_string() } else { dr.duration.clone() });
                                location.set(dr.location.clone());
                                reason.set(dr.reason.clone());
                                show_form.set(true);
                                message.set("اتفتحت المسودة في النموذج — راجعها وبعدين فحص ومراجعة قبل التقديم".to_string());
                            },
                            "افتح وراجع وابعت"
                        }
                        button {
                            class: "btn danger",
                            onclick: move |_| {
                                let store = AppStore::device();
                                let mut q = basmety::pro::DraftQueue::from_json_string(&store.load_drafts_raw())
                                    .unwrap_or_default();
                                q.remove(idx);
                                match store.save_drafts_raw(&q.to_json_string()) {
                                    Ok(()) => { message.set("اتمسحت المسودة".to_string()); data.set(load_data()); }
                                    Err(e) => message.set(save_error_ar("مسح المسودة", &e)),
                                }
                            },
                            "مسح المسودة"
                        }
                    }
                }
            }
        }

        div { class: "card",
            h2 { "طلباتي ({d.requests.requests.len()}) — المفتوح {open_count}" }
            input { class: "search-box rtl", r#type: "search", value: "{req_search()}",
                placeholder: "دوّر في طلباتك (نوع، مكان، سبب، تاريخ، حالة)…",
                aria_label: "بحث في الطلبات",
                oninput: move |e| req_search.set(e.value()) }
            div { class: "kinds",
                for (v, label) in [(0, "كل الأنواع"), (1, "مأموريات"), (2, "إجازات"), (3, "أذونات")] {
                    button {
                        class: if req_kind_filter() == v { "sel" } else { "" },
                        aria_pressed: if req_kind_filter() == v { "true" } else { "false" },
                        onclick: move |_| req_kind_filter.set(v),
                        "{label}"
                    }
                }
            }
            div { class: "kinds",
                button {
                    class: if !open_only() { "sel" } else { "" },
                    onclick: move |_| open_only.set(false),
                    "الكل"
                }
                button {
                    class: if open_only() { "sel" } else { "" },
                    onclick: move |_| open_only.set(true),
                    "المفتوحة بس ({open_count})"
                }
            }
            if rows.is_empty() {
                div { class: "empty-state",
                    div { class: "es-ic", NavIcon { name: "doc" } }
                    h3 { "مفيش طلبات هنا" }
                    p {
                        if d.requests.requests.is_empty() {
                            "لسه مفيش طلبات متزامنة — دوس أيقونة المزامنة فوق وهنقرا طلباتك من البوابة."
                        } else {
                            "مفيش طلبات مطابقة للبحث أو الفلتر ده — جرّب كلمة تانية أو امسح الفلاتر."
                        }
                    }
                }
            }
            for row in rows {
                {
                    let (_raw_label, tag_class) = request_status_tag(&row.status);
                    let tag_label = status_display_ar(&row.status);
                    let raw_status = row.status.trim().to_string();
                    let is_open = is_open_status(&row.status);
                    let age = today.to_epoch_days() - row.age_basis(today).to_epoch_days();
                    let key = row.key();
                    let confirming = confirm_cancel_key() == key;
                    let row_kind = row.kind;
                    let row_for_cancel = row.clone();
                    let cancel_blocked = busy || pending_cancel.is_some();
                    rsx! {
                        div { class: "card",
                            div { class: "dayrow",
                                div {
                                    div { class: "d1", "{row.title_ar()}"
                                        if !row.attendance.is_empty() { " — {row.attendance}" }
                                    }
                                    div { class: "d2",
                                        if let Some(dt) = row.date { "{date_label_ar(dt)} ({dt})" }
                                        if let Some(dt2) = row.date_to { "إلى {dt2}" }
                                        if !row.duration.is_empty() { " • المدة {row.duration}" }
                                        if !row.detail.is_empty() { " • {row.detail}" }
                                    }
                                    if is_open {
                                        div { class: "d2",
                                            "حالة البوابة: {raw_status}"
                                            if age > 0 { " • مفتوح من {fmt_days_ar(age)}" }
                                        }
                                    }
                                }
                                span { class: "tag {tag_class}", "{tag_label}" }
                            }
                            if is_open && row.has_cancel && !confirming {
                                button {
                                    class: "btn danger",
                                    disabled: cancel_blocked,
                                    onclick: move |_| confirm_cancel_key.set(key.clone()),
                                    "إلغاء الطلب ده"
                                }
                            }
                            if is_open && row.has_cancel && confirming {
                                p { "متأكد إنك عايز تلغي الطلب ده من البوابة؟" }
                                div { class: "btnrow",
                                    button {
                                        class: "btn danger",
                                        disabled: cancel_blocked,
                                        onclick: move |_| {
                                            confirm_cancel_key.set(String::new());
                                            // Critique 6 order: job_id first,
                                            // begin_cancel + CHECKED save,
                                            // only then the portal trip with
                                            // the SAME id and the full-row
                                            // match payload. A failed
                                            // begin/save sends nothing.
                                            let job_id = new_job_id();
                                            let (_, _, stamp) = today_now();
                                            let store = AppStore::device();
                                            let mut req = store.load_requests();
                                            if let Err(e) = req.begin_cancel(
                                                &job_id,
                                                &row_for_cancel,
                                                &stamp,
                                            ) {
                                                message.set(e);
                                                return;
                                            }
                                            if let Err(e) = store.save_requests(&req) {
                                                message.set(format!(
                                                    "{} — الإلغاء ما اتبعتش، جرّب تاني",
                                                    save_error_ar("حالة الإلغاء قبل الإرسال", &e)
                                                ));
                                                return;
                                            }
                                            send_request_job_with_id(
                                                &job_id,
                                                "cancel",
                                                row_kind,
                                                None,
                                                None,
                                                Some(row_for_cancel.cancel_match_payload()),
                                            );
                                            req_job.set(job_id);
                                            req_busy.set("بنلغي الطلب من قائمة البوابة وبنتحقق…".to_string());
                                            data.set(load_data());
                                        },
                                        "أيوه، إلغاء الطلب"
                                    }
                                    button {
                                        class: "btn ghost",
                                        onclick: move |_| confirm_cancel_key.set(String::new()),
                                        "لأ، خليه"
                                    }
                                }
                            }
                            if is_open && !row.has_cancel {
                                p { class: "small", "الإلغاء مش ظاهر كزر في قائمة البوابة للطلب ده." }
                                button {
                                    class: "btn ghost",
                                    onclick: move |_| send_cmd("open_portal", vec![
                                        ("mode", Value::Str("browse".to_string())),
                                        ("url", Value::Str(row_kind.list_url())),
                                    ]),
                                    "افتح قائمة البوابة (بيفتح برّه التطبيق)"
                                }
                            }
                        }
                    }
                }
            }
        }

        div { class: "card",
            h2 { "تذكير الطلبات المفتوحة" }
            p { class: "small",
                "لو طلب فضل «فتح»/قيد الانتظار أكتر من عدد الأيام ده، هنبعتلك تنبيه "
                "(من غير تكرار، وبنحترم ساعات الهدوء)."
            }
            div { class: "row2",
                div {
                    label { class: "f", r#for: "req-threshold", "بعد (أيام)" }
                    input { id: "req-threshold", r#type: "number", value: "{threshold()}",
                        aria_invalid: if threshold().trim().parse::<i32>().map(|v| !(1..=60).contains(&v)).unwrap_or(true) { "true" } else { "false" },
                        oninput: move |e| threshold.set(e.value()) }
                    if threshold().trim().parse::<i32>().map(|v| !(1..=60).contains(&v)).unwrap_or(true) {
                        p { class: "field-err", role: "alert", "عدد أيام من 1 لحد 60" }
                    }
                }
                div {
                    div { class: "f", " " }
                    button {
                        class: "btn ghost",
                        disabled: threshold().trim().parse::<i32>().map(|v| !(1..=60).contains(&v)).unwrap_or(true),
                        onclick: move |_| {
                            let Ok(days) = threshold().trim().parse::<i32>() else {
                                message.set("مقدرناش نحفظ — اكتب عدد أيام من 1 لحد 60".to_string());
                                return;
                            };
                            let store = AppStore::device();
                            let mut s = store.load_settings();
                            s.open_request_days = days.clamp(1, 60);
                            if let Err(e) = store.save_settings(&s) {
                                message.set(save_error_ar("إعداد تذكير الطلبات", &e));
                                return;
                            }
                            message.set(format!("هيوصلك تنبيه لو طلب فضل قيد المراجعة أكتر من {}", fmt_days_ar(s.open_request_days as i64)));
                            data.set(load_data());
                            if let Some(e) = fire_open_reminders(&data()) {
                                let cur = message();
                                message.set(format!("{cur} — {e}"));
                            }
                        },
                        "حفظ"
                    }
                }
            }
        }
    }
}

// ------------------------------------------------------------ Salary (Phase 4)

#[cfg(target_os = "android")]
#[component]
fn SalaryTab(data: Signal<AppData>, mut message: Signal<String>, mut salary_revealed: Signal<bool>) -> Element {
    let d = data();
    let (today, _, _) = today_now();
    let period = period_containing(today, &d.settings);
    let mut selected = use_signal(|| String::new());
    let slips = &d.salary.slips;
    // Default display = latest CONFIRMED-period slip (critique 13);
    // an unknown-period slip is shown only if explicitly picked from
    // history, and never bases prev/diff/estimate.
    let latest_confirmed = d.salary.latest_confirmed().cloned();
    let current_idx = slips
        .iter()
        .position(|s| s.period_key == selected())
        .or_else(|| {
            latest_confirmed
                .as_ref()
                .and_then(|l| slips.iter().position(|s| s.period_key == l.period_key))
        })
        .unwrap_or(0);
    let current = slips.get(current_idx).cloned();
    let previous = current.as_ref().and_then(|c| {
        if !c.period_known {
            return None;
        }
        slips
            .iter()
            .filter(|s| s.period_known && s.period_key < c.period_key)
            .max_by(|a, b| a.period_key.cmp(&b.period_key))
            .cloned()
    });
    let confirmed_slips: Vec<SalarySlip> =
        slips.iter().filter(|s| s.period_known).cloned().collect();
    let history_svg = svg_salary_history(&confirmed_slips);
    let export_share = d.clone();
    let export_save = d.clone();
    let export_pdf_share = d.clone();
    let export_pdf_save = d.clone();
    let has_slips = !d.salary.slips.is_empty();
    let hidden = !salary_revealed();
    let eye_icon: &'static str = if hidden { "eye-off" } else { "eye" };
    let eye_title: &'static str = if hidden { "إظهار المرتب" } else { "إخفاء المرتب" };
    // Masked or plain money, number only (currency shown once in label).
    let money = |v: Option<i64>| -> String {
        if hidden {
            "••••••".to_string()
        } else {
            v.map(|x| fmt_money(x).replace(" جنيه", ""))
                .unwrap_or_else(|| "—".to_string())
        }
    };
    let money_diff = |v: i64| -> String {
        if hidden {
            "••••••".to_string()
        } else {
            fmt_money_diff(v).replace(" جنيه", "")
        }
    };
    let mut export_confirm = use_signal(String::new);
    // Month arrows move among confirmed periods only.
    let confirmed_idx = current.as_ref().and_then(|c| {
        if c.period_known {
            confirmed_slips.iter().position(|s| s.period_key == c.period_key)
        } else {
            None
        }
    });
    let prev_key = confirmed_idx
        .and_then(|i| confirmed_slips.get(i + 1))
        .map(|s| s.period_key.clone());
    let next_key = confirmed_idx
        .and_then(|i| if i > 0 { confirmed_slips.get(i - 1) } else { None })
        .map(|s| s.period_key.clone());

    rsx! {
        div { class: "page-head",
            div {
                h1 { "المرتب" }
                div { class: "sub",
                    if d.salary.last_sync.is_empty() {
                        "لسه ما اتزامنش من البوابة"
                    } else {
                        "آخر مزامنة: {fmt_last_sync_ar(&d.salary.last_sync)}"
                    }
                }
            }
            div { class: "head-actions",
                button {
                    class: "icon-btn",
                    title: "زامن المرتب من البوابة", aria_label: "زامن المرتب من البوابة",
                    onclick: move |_| {
                        // Silent sync — «آخر مزامنة» updates only.
                        cmd_open_portal("salary_sync");
                    },
                    NavIcon { name: "refresh" }
                }
            }
        }
        if !d.salary.last_error.is_empty() {
            div { class: "card bad", p { "{d.salary.last_error}" } }
        }

        if slips.is_empty() {
            div { class: "card empty-state",
                div { class: "es-ic", NavIcon { name: "wallet" } }
                h3 { "مفيش قسائم مرتب لسه" }
                p { "دوس أيقونة المزامنة فوق وسجّل دخولك في صفحة الجامعة لو طلبت — هنقرا القسيمة ونعرض بنودها وصافيها هنا، ونحفظها في سجل الشهور. كلمة السر ما بتعديش على التطبيق، والقسائم بتتحفظ على جهازك بس." }
            }
        }

        if let Some(slip) = current.clone() {
            if slips.len() > 1 {
                div { class: "month-selector",
                    button {
                        class: "icon-btn",
                        title: "الشهر اللي قبله", aria_label: "الشهر اللي قبله",
                        disabled: prev_key.is_none(),
                        onclick: move |_| {
                            if let Some(k) = &prev_key { selected.set(k.clone()); }
                        },
                        NavIcon { name: "chev-r" }
                    }
                    div { class: "label", "{slip.period_label}" }
                    button {
                        class: "icon-btn",
                        title: "الشهر اللي بعده", aria_label: "الشهر اللي بعده",
                        disabled: next_key.is_none(),
                        onclick: move |_| {
                            if let Some(k) = &next_key { selected.set(k.clone()); }
                        },
                        NavIcon { name: "chev-l" }
                    }
                }
            }
            if slips.len() > 1 {
                select { class: "period-select", aria_label: "اختيار شهر المرتب",
                    onchange: move |e| selected.set(e.value()),
                    for s in slips.iter() {
                        option { value: "{s.period_key}", selected: s.period_key == slip.period_key, "{s.period_label}" }
                    }
                }
            }
            div { class: "card salary",
                div { class: "salary-top",
                    div {
                        span { class: "pill", "قسيمة {slip.period_label}" }
                        p { class: "small", "صافي المرتب" }
                        div { class: "bigmoney",
                            span { class: "num", "{money(slip.net)}" }
                            if !hidden && slip.net.is_some() {
                                " "
                                span { class: "cur", "جنيه" }
                            }
                        }
                        if slip.net.is_none() {
                            p { class: "small", "الصافي مش واضح في صفحة البوابة" }
                        }
                        if let Some(prev) = &previous {
                            if let (Some(n), Some(pn)) = (slip.net, prev.net) {
                                p { class: "small",
                                    "الفرق عن {prev.period_label}: "
                                    span { class: "num", "{money_diff(n - pn)}" }
                                    if !hidden { " جنيه" }
                                }
                            }
                        }
                        if hidden {
                            p { class: "small", "المرتب والاسم والرقم الوظيفي مخفيين — دوس العين عشان تظهرهم، وهيتخفوا تاني لما تسيب الشاشة." }
                        } else if !slip.employee_name.is_empty() || !slip.employee_id.is_empty() {
                            p { class: "small",
                                "{slip.employee_name}"
                                if !slip.employee_id.is_empty() { " ({slip.employee_id})" }
                                if !slip.department.is_empty() { " — {slip.department}" }
                                if !slip.job_title.is_empty() { " — {slip.job_title}" }
                            }
                        }
                        if !slip.period_known {
                            p { class: "small", "الشهر مش مكتوب بوضوح في صفحة البوابة — القسيمة محفوظة بتاريخ المزامنة." }
                        }
                    }
                    button {
                        class: "eye-btn",
                        title: "{eye_title}", aria_label: "{eye_title}",
                        onclick: move |_| salary_revealed.set(!salary_revealed()),
                        NavIcon { name: eye_icon }
                    }
                }
            }

            div { class: "card",
                h2 { "الاستحقاقات" }
                if slip.earnings().is_empty() {
                    p { class: "small", "مفيش بنود استحقاق مقروءة في القسيمة دي." }
                }
                for line in slip.earnings() {
                    div { class: "money-row",
                        span { class: "lbl", "{line.label}" }
                        span { class: "amt", "{money(line.amount)}" }
                    }
                }
                if slip.total_earnings.is_some() {
                    div { class: "money-row total",
                        span { class: "lbl", "إجمالي الاستحقاقات" }
                        span { class: "amt", "{money(slip.total_earnings)}" }
                    }
                }
                h3 { "الخصومات" }
                if slip.deductions().is_empty() {
                    p { class: "small", "مفيش بنود خصم مقروءة في القسيمة دي." }
                }
                for line in slip.deductions() {
                    div { class: "money-row",
                        span { class: "lbl", "{line.label}" }
                        span { class: "amt neg", "{money(line.amount.map(|a| -a.abs()))}" }
                    }
                }
                if slip.total_deductions.is_some() {
                    div { class: "money-row total",
                        span { class: "lbl", "إجمالي الخصومات" }
                        span { class: "amt neg", "{money(slip.total_deductions.map(|a| -a.abs()))}" }
                    }
                }
            }

            if let Some(prev) = previous.clone() {
                {
                    let diff = diff_slips(&slip, &prev);
                    rsx! {
                        div { class: "card",
                            h2 { "الفرق عن {prev.period_label}" }
                            div { class: "money-row",
                                span { class: "lbl", "الصافي" }
                                span { class: "amt", "{diff.net_diff.map(|v| money_diff(v)).unwrap_or_else(|| \"مش معروف\".to_string())}" }
                            }
                            if let Some(e) = diff.earnings_diff {
                                div { class: "money-row",
                                    span { class: "lbl", "الاستحقاقات" }
                                    span { class: "amt pos", "{money_diff(e)}" }
                                }
                            }
                            if let Some(x) = diff.deductions_diff {
                                div { class: "money-row",
                                    span { class: "lbl", "الخصومات" }
                                    span { class: "amt neg", "{money_diff(x)}" }
                                }
                            }
                            for (label, kind, delta) in diff.line_diffs.iter().take(8) {
                                div { class: "money-row",
                                    span { class: "lbl", "{label} ({kind.label_ar()})" }
                                    span {
                                        class: if *delta > 0 { "amt pos" } else { "amt neg" },
                                        "{money_diff(*delta)}"
                                    }
                                }
                            }
                            if diff.line_diffs.is_empty() {
                                p { class: "small", "البنود زي الشهر اللي قبله بالظبط." }
                            }
                        }
                    }
                }
            }
        }

        if !slips.is_empty() && latest_confirmed.is_none() {
            div { class: "card warn",
                span { class: "pill", "تقدير الفترة الحالية" }
                p { "القسيمة المحفوظة شهرها مش مؤكد من صفحة البوابة، فمش هنبني عليها تقدير ولا مقارنة — زامِن المرتب من صفحة القسيمة نفسها عشان الشهر يتأكد." }
            }
        }
        if let Some(latest) = latest_confirmed.clone() {
            {
                match estimate_current(&latest, &d.days, &d.settlements, &d.settings, period, today) {
                    EstimateResult::Estimate(est) => rsx! {
                        div { class: "card warn",
                            span { class: "pill", "تقدير — مش رقم رسمي" }
                            h2 { "تقدير صافي الفترة الحالية" }
                            div { class: "bigmoney",
                                span { class: "num", "{money(Some(est.estimated_net))}" }
                                if !hidden { " " span { class: "cur", "جنيه" } }
                            }
                            p { class: "small",
                                "الأساس صافي {est.base_label} = {money(Some(est.base_net))}، "
                                "معدّل بحضورك المحلي في فترة {period_label_ar(period)} لحد النهاردة."
                            }
                            for adj in est.adjustments.iter() {
                                div { class: "money-row",
                                    span { class: "lbl", "{adj.label}" }
                                    span {
                                        class: if adj.amount >= 0 { "amt pos" } else { "amt neg" },
                                        "{money_diff(adj.amount)}"
                                    }
                                }
                            }
                            if est.adjustments.is_empty() {
                                p { class: "small", "مفيش تعديلات حضور معروفة لحد دلوقتي في الفترة دي." }
                            }
                            h3 { "افتراضات التقدير" }
                            for a in est.assumptions.iter() {
                                p { class: "small", "• {a}" }
                            }
                            for w in est.warnings.iter() {
                                p { class: "alert warn", "{w}" }
                            }
                        }
                    },
                    EstimateResult::Insufficient(why) => rsx! {
                        div { class: "card warn",
                            span { class: "pill", "تقدير الفترة الحالية" }
                            p { "{why}" }
                        }
                    },
                }
            }
        }

        if slips.len() > 1 {
            div { class: "card",
                h2 { "سجل الشهور" }
                if !history_svg.is_empty() && !hidden {
                    div { class: "chart", dangerous_inner_html: "{history_svg}" }
                }
                for slip in slips.iter() {
                    {
                        let key = slip.period_key.clone();
                        let is_sel = current.as_ref().map(|c| c.period_key == key).unwrap_or(false);
                        rsx! {
                            button {
                                class: "dayrow",
                                aria_label: "عرض قسيمة {slip.period_label}",
                                onclick: move |_| selected.set(key.clone()),
                                div {
                                    div { class: "d1", "{slip.period_label}"
                                        if is_sel { " — مختار" }
                                    }
                                    div { class: "d2", "اتزامنت {fmt_last_sync_ar(&slip.synced_at)}" }
                                }
                                span {
                                    class: if is_sel { "tag ok" } else { "tag dim" },
                                    span { class: "num", "{money(slip.net)}" }
                                }
                            }
                        }
                    }
                }
                p { class: "small", "دوس على أي شهر عشان تشوف قسيمته فوق." }
            }
        }

        div { class: "card",
            h2 { "تصدير الفترة" }
            if export_confirm().is_empty() {
                div { class: "btnrow",
                    button {
                        class: "btn ghost",
                        onclick: move |_| {
                            if !has_slips {
                                do_export(&export_share, period, "share", &mut message);
                            } else {
                                export_confirm.set("share".to_string());
                            }
                        },
                        "شارك إكسل الفترة"
                    }
                    button {
                        class: "btn ghost",
                        onclick: move |_| {
                            if !has_slips {
                                do_export(&export_save, period, "save", &mut message);
                            } else {
                                export_confirm.set("save".to_string());
                            }
                        },
                        "احفظ إكسل الفترة"
                    }
                }
                p { class: "small",
                    "أو صدّر PDF للحضور والتسوية بس — من غير أي بيانات مرتب، فمش محتاج تأكيد المرتب."
                }
                div { class: "btnrow",
                    button {
                        class: "btn ghost",
                        onclick: move |_| do_export_pdf(&export_pdf_share, period, "share", &mut message),
                        "تصدير PDF (مشاركة)"
                    }
                    button {
                        class: "btn ghost",
                        onclick: move |_| do_export_pdf(&export_pdf_save, period, "save", &mut message),
                        "تصدير PDF (حفظ)"
                    }
                }
            } else {
                p { class: "alert warn", role: "alert",
                    if hidden {
                        "تنبيه: المرتب مخفي على الشاشة، بس ملف الإكسل هيشمل قسائم المرتب كاملة بصافيها وبنودها. متأكد إنك عايز تصدّره؟"
                    } else {
                        "تنبيه: ملف الإكسل هيشمل قسائم المرتب كاملة بصافيها وبنودها. متأكد إنك عايز تصدّره؟"
                    }
                }
                div { class: "btnrow",
                    button {
                        class: "btn",
                        onclick: move |_| {
                            let mode = export_confirm();
                            export_confirm.set(String::new());
                            do_export(&export_share, period, &mode, &mut message);
                        },
                        "أيوه، صدّر شامل المرتب"
                    }
                    button {
                        class: "btn ghost",
                        onclick: move |_| export_confirm.set(String::new()),
                        "لأ، إلغاء"
                    }
                }
            }
        }
    }
}

// ------------------------------------------------------------ v2.9 backup

/// Encrypted backup export: bundle whitelisted data files (never
/// ERP credentials/cookies), encrypt with Ahmed's password
/// (pro::backup_encrypt), write to exports/ and hand to shell
/// share/save. Salt/nonce from time+counter hash.
#[cfg(target_os = "android")]
fn do_backup_export(password: &str, mode: &str, message: &mut Signal<String>) {
    if password.chars().count() < 6 {
        message.set("كلمة سر النسخة الاحتياطية لازم 6 حروف على الأقل".to_string());
        return;
    }
    let store = AppStore::device();
    let files = store.backup_bundle();
    if files.is_empty() {
        message.set("مفيش بيانات لسه عشان نعمل نسخة احتياطية".to_string());
        return;
    }
    let bundle = Value::obj(vec![
        ("app", Value::Str("basmety".to_string())),
        ("versionCode", Value::Num(VERSION_CODE as f64)),
        (
            "files",
            Value::Obj(
                files
                    .into_iter()
                    .map(|(n, c)| (n, Value::Str(c)))
                    .collect(),
            ),
        ),
    ]);
    let seed = format!("{}-{}", epoch_ms_now(), CMD_COUNTER.fetch_add(1, Ordering::SeqCst));
    let h = basmety::pro::sha256(seed.as_bytes());
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&h[..16]);
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&h[16..28]);
    let cipher = basmety::pro::backup_encrypt(
        password,
        bundle.to_string_compact().as_bytes(),
        &salt,
        &nonce,
    );
    let (today, _, _) = today_now();
    let filename = format!("Basmety-backup-{today}.basmety-backup");
    let dir = store.exports_dir();
    if std::fs::create_dir_all(&dir).is_err()
        || std::fs::write(dir.join(&filename), &cipher).is_err()
    {
        message.set("مقدرناش نكتب ملف النسخة الاحتياطية على الجهاز".to_string());
        return;
    }
    haptic();
    send_cmd(
        "export_file",
        vec![
            ("filename", Value::Str(filename)),
            ("mime", Value::Str("application/octet-stream".to_string())),
            ("mode", Value::Str(mode.to_string())),
        ],
    );
    message.set("اتعملت نسخة احتياطية مشفرة — اختار هتحفظها فين، واحفظ كلمة سرها في مكان أمين".to_string());
}

/// Restore from files/import_backup.bin (picked via shell SAF).
#[cfg(target_os = "android")]
fn do_backup_restore(password: &str, data: &mut Signal<AppData>, message: &mut Signal<String>) {
    let store = AppStore::device();
    let path = store.base.join("import_backup.bin");
    let Ok(bytes) = std::fs::read(&path) else {
        message.set("اختار ملف النسخة الاحتياطية الأول من زر «اختيار ملف الاسترجاع»".to_string());
        return;
    };
    match basmety::pro::backup_decrypt(password, &bytes) {
        Ok(plain) => {
            let Some(v) = std::str::from_utf8(&plain)
                .ok()
                .and_then(basmety::json::parse)
            else {
                message.set("النسخة الاحتياطية دي مش سليمة".to_string());
                return;
            };
            if v.str_or("app", "") != "basmety" {
                message.set("الملف ده مش نسخة بصمتي الاحتياطية".to_string());
                return;
            }
            let files: Vec<(String, String)> = match v.get("files") {
                Some(Value::Obj(map)) => map
                    .iter()
                    .filter_map(|(n, c)| c.as_str().map(|s| (n.clone(), s.to_string())))
                    .collect(),
                _ => Vec::new(),
            };
            match store.restore_bundle(&files) {
                Ok(n) => {
                    let _ = std::fs::remove_file(&path);
                    haptic();
                    data.set(load_data());
                    message.set(format!(
                        "اتسترجعت النسخة الاحتياطية بنجاح ({n} ملف) — بياناتك وإعداداتك رجعت زي ما كانت"
                    ));
                }
                Err(e) => message.set(e),
            }
        }
        Err(e) => message.set(e),
    }
}

// ------------------------------------------------------------ Settings

#[cfg(target_os = "android")]
#[component]
fn SettingsTab(
    mut data: Signal<AppData>,
    mut message: Signal<String>,
    update: Signal<Option<UpdateInfo>>,
    progress: Signal<String>,
    perm: Signal<PermStatus>,
    mut update_manual: Signal<bool>,
) -> Element {
    let d = data();
    let s0 = d.settings.clone();
    let (today, _, _) = today_now();
    let mut shift_start = use_signal(|| fmt_hm(s0.shift_start));
    let mut latest_entry = use_signal(|| fmt_hm(s0.latest_entry));
    let mut req_hours = use_signal(|| s0.required_hours.to_string());
    let mut saturday = use_signal(|| s0.saturday_weekend);
    let mut month_start = use_signal(|| s0.month_start_day.to_string());
    let mut month_end = use_signal(|| s0.month_end_day.to_string());
    let mut quiet_start = use_signal(|| fmt_hm(s0.quiet_start));
    let mut quiet_end = use_signal(|| fmt_hm(s0.quiet_end));
    let mut reminder_on = use_signal(|| s0.reminder_enabled);
    let mut reminder_lead = use_signal(|| s0.reminder_lead_min.to_string());
    let mut auto_sync = use_signal(|| s0.auto_sync);
    let mut bg_sync = use_signal(|| s0.bg_sync_enabled);
    let mut forgotten_alert = use_signal(|| s0.forgotten_alert_enabled);
    let mut monthly_summary_on = use_signal(|| s0.monthly_summary_enabled);
    let mut theme_auto = use_signal(|| s0.theme_auto);
    let mut app_lock = use_signal(|| s0.app_lock_enabled);
    let mut display_name = use_signal(|| s0.display_name.clone());
    let mut work_start = use_signal(|| d.state.work_start_date.clone());
    let mut show_holidays = use_signal(|| false);
    let mut show_diag = use_signal(|| false);
    let mut confirm_clear = use_signal(|| false);
    // v2.8.2 saved portal login (Ahmed: «يحفظ الباسورد واليوزر
    // ويدخل لوحده»): entered once here, stored encrypted by the
    // shell (Android Keystore), never persisted in Rust/settings.
    let mut cred_user = use_signal(String::new);
    let mut cred_pass = use_signal(String::new);
    let mut confirm_clear_creds = use_signal(|| false);
    let mut backup_pass = use_signal(String::new);
    let mut restore_pass = use_signal(String::new);
    let mut confirm_restore = use_signal(|| false);
    let saved_cred_user = std::fs::read_to_string(
        AppStore::device().bridge_dir().join("creds_status.json"),
    )
    .ok()
    .and_then(|t| basmety::json::parse(&t))
    .and_then(|v| {
        if v.bool_or("saved", false) {
            Some(v.str_or("username", "").to_string())
        } else {
            None
        }
    });
    let (holiday_source, holiday_updated) = AppStore::device().holiday_meta();
    let full_sync_label = fmt_last_sync_ar(if d.state.last_full_sync.is_empty() {
        &d.state.last_sync
    } else {
        &d.state.last_full_sync
    });
    let p = perm();
    // v2.7: app lock can only be enabled with an enrolled
    // biometric/device credential — otherwise Ahmed could be
    // locked out of his own data.
    let biometric_blocked = p.known && !p.biometric;
    // Item 22: per-field validation, shown under the field; invalid
    // values block the save instead of being silently kept.
    let err_shift = parse_hm(shift_start().trim()).is_none();
    let err_latest = parse_hm(latest_entry().trim()).is_none();
    let err_req = req_hours().trim().parse::<i32>().map(|v| !(1..=16).contains(&v)).unwrap_or(true);
    let err_ms = month_start().trim().parse::<u32>().map(|v| !(1..=31).contains(&v)).unwrap_or(true);
    let err_me = month_end().trim().parse::<u32>().map(|v| !(1..=31).contains(&v)).unwrap_or(true);
    // v2.8.3: start/end must agree (end = day before next start);
    // a mismatched end used to be silently ignored.
    let period_err: Option<String> = match (
        month_start().trim().parse::<u32>(),
        month_end().trim().parse::<u32>(),
    ) {
        (Ok(a), Ok(b)) if !err_ms && !err_me => period_days_error_ar(a, b),
        _ => None,
    };
    let period_preview: Option<String> = match month_start().trim().parse::<u32>() {
        Ok(a) if (1..=31).contains(&a) => {
            let (today, _, _) = today_now();
            let preview_settings = Settings {
                month_start_day: a,
                month_end_day: derived_end_day(a),
                ..s0.clone()
            };
            Some(period_label_ar(period_containing(today, &preview_settings)))
        }
        _ => None,
    };
    let err_lead = reminder_lead().trim().parse::<i32>().map(|v| !(0..=240).contains(&v)).unwrap_or(true);
    let err_qs = parse_hm(quiet_start().trim()).is_none();
    let err_qe = parse_hm(quiet_end().trim()).is_none();
    // Work start date: empty (unset) or a real YYYY-MM-DD date.
    let err_work_start = !work_start().trim().is_empty()
        && Date::parse(work_start().trim()).is_none();
    let any_err = err_shift || err_latest || err_req || err_ms || err_me || period_err.is_some() || err_lead || err_qs || err_qe || err_work_start;

    rsx! {
        div { class: "page-head", div { h1 { "الإعدادات" } } }
        div { class: "card",
            h2 { "المظهر" }
            p { class: "small", "اختار الثيم اللي يعجبك — بيتحفظ وبيتطبق على طول." }
            div { class: "theme-grid",
                for (tid, tname, grad) in [
                    ("purple", "البنفسجي الملكي", "linear-gradient(135deg,#6d28d9,#2563eb)"),
                    ("green", "الأخضر الحيوي", "linear-gradient(135deg,#16a34a,#22c55e)"),
                    ("night", "الليلي", "linear-gradient(135deg,#0f172a,#06b6d4)"),
                    ("gold", "المؤسسي الذهبي", "linear-gradient(135deg,#0b2a4a,#c9a227)"),
                    ("copper", "الدافئ النحاسي", "linear-gradient(135deg,#b45309,#e8a06a)"),
                ] {
                    button {
                        class: if d.settings.theme_id == tid { "theme-opt sel" } else { "theme-opt" },
                        aria_label: "ثيم {tname}",
                        aria_pressed: if d.settings.theme_id == tid { "true" } else { "false" },
                        onclick: move |_| {
                            let store = AppStore::device();
                            let mut cur = store.load_settings();
                            cur.theme_id = tid.to_string();
                            if let Err(e) = store.save_settings(&cur) {
                                message.set(save_error_ar("الثيم", &e));
                                return;
                            }
                            data.set(load_data());
                        },
                        div { class: "sw", style: "background: {grad}" }
                        div { class: "tn", "{tname}" if d.settings.theme_id == tid { " — مختار" } }
                    }
                }
            }
            label { class: "f", "الوضع الليلي التلقائي حسب الموبايل" }
            button {
                class: "btn ghost",
                aria_pressed: if theme_auto() { "true" } else { "false" },
                onclick: move |_| {
                    // Applies + saves immediately, like the theme picker.
                    let new_val = !theme_auto();
                    let store = AppStore::device();
                    let mut cur = store.load_settings();
                    cur.theme_auto = new_val;
                    if let Err(e) = store.save_settings(&cur) {
                        message.set(save_error_ar("الوضع الليلي التلقائي", &e));
                        return;
                    }
                    theme_auto.set(new_val);
                    data.set(load_data());
                },
                if theme_auto() { "شغال" } else { "مقفول" }
            }
            p { class: "small",
                "لما يكون شغال والموبايل في الوضع الليلي، بصمتي بيستخدم ألوان ليلية تلقائيًا "
                "والثيم المختار فوق بيفضل هو الأساس — تقدر تغيّره في أي وقت."
            }
        }

        div { class: "card",
            h2 { "الاسم المعروض" }
            p { class: "small",
                if d.settings.portal_name.is_empty() {
                    "الاسم بييجي من حسابك في البوابة بعد أول مزامنة مرتب، أو اكتبه هنا بنفسك. لو فاضي، التحية بتظهر من غير اسم."
                } else {
                    "اسمك من البوابة: {d.settings.portal_name}. اكتب هنا اسم مختلف لو عايز التحية تستخدمه."
                }
            }
            label { class: "f", r#for: "set-name", "الاسم المعروض (اختياري)" }
            input { id: "set-name", class: "rtl", r#type: "text", value: "{display_name()}",
                placeholder: "سيبه فاضي لاستخدام اسم البوابة",
                oninput: move |e| display_name.set(e.value()) }
        }

        div { class: "card",
            h2 { "قواعد الشغل" }
            div { class: "row2",
                div {
                    label { class: "f", r#for: "set-shift", "بداية الدوام" }
                    input { id: "set-shift", r#type: "text", value: "{shift_start()}", placeholder: "07:30", inputmode: "numeric", aria_invalid: if err_shift { "true" } else { "false" }, oninput: move |e| shift_start.set(e.value()) }
                    if err_shift { p { class: "field-err", role: "alert", "اكتب وقت زي 07:30" } }
                }
                div {
                    label { class: "f", r#for: "set-latest", "آخر ميعاد دخول" }
                    input { id: "set-latest", r#type: "text", value: "{latest_entry()}", placeholder: "10:30", inputmode: "numeric", aria_invalid: if err_latest { "true" } else { "false" }, oninput: move |e| latest_entry.set(e.value()) }
                    if err_latest { p { class: "field-err", role: "alert", "اكتب وقت زي 10:30" } }
                }
            }
            p { class: "small", "الدخول بين بداية الدوام وآخر ميعاد دخول مرن ومش تأخير. التأخير = الدخول − آخر ميعاد دخول، وعدّاد الساعات بيبدأ من دخولك الفعلي." }
            div { class: "row2",
                div {
                    label { class: "f", r#for: "set-req", "ساعات الشغل المطلوبة" }
                    input { id: "set-req", r#type: "number", value: "{req_hours()}", aria_invalid: if err_req { "true" } else { "false" }, oninput: move |e| req_hours.set(e.value()) }
                    if err_req { p { class: "field-err", role: "alert", "عدد ساعات من 1 لحد 16" } }
                }
                div {
                    label { class: "f", "السبت يوم راحة (مع الجمعة)" }
                    button { class: "btn ghost", aria_pressed: if saturday() { "true" } else { "false" }, onclick: move |_| saturday.set(!saturday()),
                        if saturday() { "أيوه" } else { "لأ" } }
                }
            }
            h3 { "فترة الشهر" }
            p { class: "small",
                "كل موظف فترة شهره مختلفة: اكتب يوم بداية فترتك ويوم نهايتها زي ما هي عندك في الجامعة "
                "(مثال بداية 21 ونهاية 20 = من 21 نوفمبر لحد 20 ديسمبر). النهاية لازم تكون اليوم اللي قبل بداية الفترة اللي بعدها، "
                "وبصمتي هيظبطها لك تلقائيًا وانت بتكتب البداية. الافتراضي 1–31 هو الشهر الميلادي."
            }
            if !s0.period_set {
                p { class: "alert warn", role: "alert",
                    "لسه ما ظبطتش فترة شهرك — الحسابات ماشية بالشهر الميلادي لحد ما تحفظ هنا."
                }
            }
            div { class: "row2",
                div {
                    label { class: "f", r#for: "set-ms", "يوم بداية الشهر" }
                    select { id: "set-ms", aria_invalid: if err_ms { "true" } else { "false" }, onchange: move |e| {
                        let v = e.value();
                        if let Ok(a) = v.trim().parse::<u32>() {
                            if (1..=31).contains(&a) {
                                month_end.set(derived_end_day(a).to_string());
                            }
                        }
                        month_start.set(v);
                    },
                        for day in 1..=31u32 {
                            option { value: "{day}", selected: month_start() == day.to_string(), "يوم {day}" }
                        }
                    }
                    if err_ms { p { class: "field-err", role: "alert", "يوم من 1 لحد 31" } }
                }
                div {
                    label { class: "f", r#for: "set-me", "يوم نهاية الشهر" }
                    select { id: "set-me", aria_invalid: if err_me { "true" } else { "false" }, onchange: move |e| month_end.set(e.value()),
                        for day in 1..=31u32 {
                            option { value: "{day}", selected: month_end() == day.to_string(), "يوم {day}" }
                        }
                    }
                    if err_me { p { class: "field-err", role: "alert", "يوم من 1 لحد 31" } }
                }
            }
            if let Some(e) = &period_err {
                p { class: "field-err", role: "alert", "{e}" }
            } else if let Some(prev) = &period_preview {
                p { class: "small", "فترتك الحالية هتبقى: {prev} — وكل الحسابات (ملخص الفترة، الأذونات، الويدجت، الـPDF) هتمشي عليها." }
            }
            h3 { "تاريخ بداية الشغل" }
            p { class: "small",
                "الأيام اللي قبل التاريخ ده عمرها ما هتتعلّم «بدون بصمة» في المزامنة أو الشهر. سيبه فاضي لو مش عايز حد بداية."
            }
            label { class: "f", r#for: "set-work-start", "تاريخ بداية الشغل (اختياري)" }
            DatePicker { id: "set-work-start", value: work_start, today, placeholder: "من غير حد بداية", allow_clear: true }
            if err_work_start { p { class: "field-err", role: "alert", "اختار تاريخ حقيقي من التقويم أو سيبه فاضي" } }
            h3 { "التنبيهات والتذكير" }
            div { class: "row2",
                div {
                    label { class: "f", "تذكير الانصراف" }
                    button { class: "btn ghost", aria_pressed: if reminder_on() { "true" } else { "false" }, onclick: move |_| reminder_on.set(!reminder_on()),
                        if reminder_on() { "شغال" } else { "مقفول" } }
                }
                div {
                    label { class: "f", r#for: "set-lead", "قبل الانصراف بـ (دقيقة)" }
                    input { id: "set-lead", r#type: "number", value: "{reminder_lead()}", aria_invalid: if err_lead { "true" } else { "false" }, oninput: move |e| reminder_lead.set(e.value()) }
                    if err_lead { p { class: "field-err", role: "alert", "عدد دقائق من 0 لحد 240" } }
                }
            }
            div { class: "row2",
                div {
                    label { class: "f", r#for: "set-qs", "ساعات الهدوء من" }
                    input { id: "set-qs", r#type: "text", value: "{quiet_start()}", placeholder: "23:00", inputmode: "numeric", aria_invalid: if err_qs { "true" } else { "false" }, oninput: move |e| quiet_start.set(e.value()) }
                    if err_qs { p { class: "field-err", role: "alert", "اكتب وقت زي 23:00" } }
                }
                div {
                    label { class: "f", r#for: "set-qe", "ساعات الهدوء لحد" }
                    input { id: "set-qe", r#type: "text", value: "{quiet_end()}", placeholder: "06:00", inputmode: "numeric", aria_invalid: if err_qe { "true" } else { "false" }, oninput: move |e| quiet_end.set(e.value()) }
                    if err_qe { p { class: "field-err", role: "alert", "اكتب وقت زي 06:00" } }
                }
            }
            p { class: "small", "في ساعات الهدوء مفيش أي تنبيهات من بصمتي." }
            label { class: "f", "مزامنة تلقائية عند فتح التطبيق (لو جلسة البوابة شغالة)" }
            button { class: "btn ghost", aria_pressed: if auto_sync() { "true" } else { "false" }, onclick: move |_| auto_sync.set(!auto_sync()),
                if auto_sync() { "شغالة" } else { "مقفولة" } }
            label { class: "f", "مزامنة صامتة كل ساعة في الخلفية" }
            button { class: "btn ghost", aria_pressed: if bg_sync() { "true" } else { "false" }, onclick: move |_| bg_sync.set(!bg_sync()),
                if bg_sync() { "شغالة" } else { "مقفولة" } }
            p { class: "small", "المزامنة في الخلفية صامتة تمامًا — مفيش نوافذ ولا رسائل، البيانات بتتحدّث في مكانها بس." }
            label { class: "f", "تنبيه نسيان بصمة الخروج" }
            button { class: "btn ghost", aria_pressed: if forgotten_alert() { "true" } else { "false" }, onclick: move |_| forgotten_alert.set(!forgotten_alert()),
                if forgotten_alert() { "شغال" } else { "مقفول" } }
            p { class: "small", "لو بصمت دخول وعدّى ميعاد انصرافك من غير بصمة خروج، هننبّهك — وبيحترم ساعات الهدوء." }
            label { class: "f", "ملخص شهري في أول الفترة" }
            button { class: "btn ghost", aria_pressed: if monthly_summary_on() { "true" } else { "false" }, onclick: move |_| monthly_summary_on.set(!monthly_summary_on()),
                if monthly_summary_on() { "شغال" } else { "مقفول" } }
            p { class: "small", "في أول يوم من الفترة الجديدة الساعة 9 الصبح، ملخص الفترة اللي خلصت: حضور وتأخير وأذونات ومأموريات وإجازات." }
            h3 { "قفل التطبيق" }
            label { class: "f", "قفل التطبيق بالبصمة" }
            button {
                class: "btn ghost",
                aria_pressed: if app_lock() { "true" } else { "false" },
                onclick: move |_| {
                    if !app_lock() && biometric_blocked {
                        message.set("جهازك مش مفعّل بصمة/رمز قفل — فعّله من إعدادات الموبايل الأول".to_string());
                        return;
                    }
                    app_lock.set(!app_lock());
                },
                if app_lock() { "شغال" } else { "مقفول" }
            }
            if biometric_blocked {
                p { class: "alert warn", role: "alert",
                    "جهازك مش مفعّل بصمة/رمز قفل — فعّله من إعدادات الموبايل الأول"
                }
            }
            p { class: "small",
                "لما يكون شغال، بصمتي بيفتح على شاشة قفل وبيطلب بصمتك أو رمز قفل الموبايل قبل ما يعرض أي بيانات. "
                "بيتفعّل من أول مرة تفتح التطبيق بعد الحفظ."
            }
            if any_err {
                p { class: "alert bad", role: "alert", "في قيم مش صالحة متعلم عليها فوق — صلّحها الأول، الحفظ مش هيتم بيها." }
            }
            button {
                class: "btn",
                disabled: any_err,
                onclick: move |_| {
                    if any_err {
                        message.set("مقدرناش نحفظ الإعدادات — في قيم مش صالحة متعلم عليها".to_string());
                        return;
                    }
                    let store = AppStore::device();
                    let cur = store.load_settings();
                    let s = Settings {
                        shift_start: parse_hm(shift_start().trim()).unwrap_or(cur.shift_start),
                        latest_entry: parse_hm(latest_entry().trim()).unwrap_or(cur.latest_entry),
                        required_hours: req_hours().trim().parse().unwrap_or(cur.required_hours),
                        saturday_weekend: saturday(),
                        month_start_day: month_start().trim().parse::<u32>().unwrap_or(1).clamp(1, 31),
                        month_end_day: month_end().trim().parse::<u32>().unwrap_or(31).clamp(1, 31),
                        period_set: true,
                        quiet_start: parse_hm(quiet_start().trim()).unwrap_or(cur.quiet_start),
                        quiet_end: parse_hm(quiet_end().trim()).unwrap_or(cur.quiet_end),
                        reminder_enabled: reminder_on(),
                        reminder_lead_min: reminder_lead().trim().parse().unwrap_or(cur.reminder_lead_min),
                        auto_sync: auto_sync(),
                        open_request_days: cur.open_request_days,
                        theme_id: cur.theme_id.clone(),
                        hide_salary: cur.hide_salary,
                        display_name: display_name().trim().to_string(),
                        portal_name: cur.portal_name.clone(),
                        bg_sync_enabled: bg_sync(),
                        forgotten_alert_enabled: forgotten_alert(),
                        monthly_summary_enabled: monthly_summary_on(),
                        theme_auto: theme_auto(),
                        // Never persist an enabled lock the device
                        // cannot open (no enrolled biometric).
                        app_lock_enabled: app_lock() && !biometric_blocked,
                    };
                    if let Err(e) = store.save_settings(&s) {
                        message.set(save_error_ar("الإعدادات", &e));
                        return;
                    }
                    // Work start date lives in AppState (critique 12).
                    let mut st = store.load_state();
                    st.work_start_date = work_start().trim().to_string();
                    if let Err(e) = store.save_state(&st) {
                        message.set(save_error_ar("تاريخ بداية الشغل", &e));
                        data.set(load_data());
                        return;
                    }
                    // re-enrich + persist days under the new rules
                    let fresh = load_data();
                    if let Err(e) = store.save_days(&fresh.days) {
                        message.set(save_error_ar("الأيام بعد إعادة الحساب", &e));
                        data.set(fresh);
                        return;
                    }
                    data.set(fresh);
                    send_cmd(
                        "schedule_bg_sync",
                        vec![("enabled", Value::Bool(s.bg_sync_enabled))],
                    );
                    if let Some(e) = refresh_reminder(&data()) {
                        message.set(e);
                        return;
                    }
                    if let Some(e) = refresh_v27(&data()) {
                        message.set(e);
                        return;
                    }
                    message.set("اتحفظت الإعدادات واتعاد حساب الأيام بالقواعد الجديدة".to_string());
                },
                "حفظ الإعدادات"
            }
        }

        div { class: "card",
            h2 { "إذن التنبيهات" }
            if p.known && p.notifications {
                p { "التنبيهات مسموحة — تذكير الانصراف وتنبيه الأيام بدون بصمة هيوصلوك." }
            } else {
                p { "عشان تذكير الانصراف وتنبيه الأيام بدون بصمة يوصلوك، اسمح لبصمتي يبعت تنبيهات." }
                button {
                    class: "btn",
                    onclick: move |_| {
                        send_cmd("request_notifications", vec![]);
                        send_cmd("perm_status", vec![]);
                    },
                    "اسمح بالتنبيهات"
                }
            }
            if p.known && !p.exact_alarm {
                p { class: "small", "تنبيه: إذن المنبهات الدقيقة مقفول — تذكير الانصراف ممكن يتأخر شوية. تقدر تفتحه من إعدادات النظام." }
                button {
                    class: "btn ghost",
                    onclick: move |_| send_cmd("open_exact_alarm_settings", vec![]),
                    "افتح إعدادات المنبهات الدقيقة"
                }
            }
            button {
                class: "btn ghost",
                onclick: move |_| send_cmd("perm_status", vec![]),
                "تحديث حالة الأذونات"
            }
        }

        div { class: "card",
            h2 { "بوابة الموظف (ERP)" }
            h3 { "الدخول التلقائي" }
            if let Some(saved_user) = &saved_cred_user {
                p { "بيانات الدخول محفوظة لـ {saved_user} — لو جلسة البوابة انتهت، بصمتي هيدخل لوحده (في المزامنة الصامتة كمان)، ولو طلب أكدته وقف على صفحة الدخول هيعيد تقديمه مرة واحدة بعد الدخول." }
                p { class: "small", "محفوظة مشفرة على موبايلك بس بمفتاح نظام أندرويد، ومش بتطلع في نسخ احتياطي ولا بتتبعت لأي حتة غير صفحة دخول البوابة نفسها." }
                if !confirm_clear_creds() {
                    button {
                        class: "btn danger",
                        onclick: move |_| confirm_clear_creds.set(true),
                        "مسح بيانات الدخول المحفوظة"
                    }
                } else {
                    p { "هتمسح اليوزر والباسورد المحفوظين وترجع تسجّل دخول يدوي كل ما الجلسة تنتهي — متأكد؟" }
                    div { class: "btnrow",
                        button {
                            class: "btn danger",
                            onclick: move |_| {
                                send_cmd("clear_creds", vec![]);
                                confirm_clear_creds.set(false);
                                message.set("اتمسحت بيانات الدخول المحفوظة".to_string());
                            },
                            "أيوه، امسحها"
                        }
                        button { class: "btn ghost", onclick: move |_| confirm_clear_creds.set(false), "لأ، خليها" }
                    }
                }
            } else {
                p { class: "small",
                    "اكتب يوزر وباسورد البوابة مرة واحدة هنا، وبصمتي هيحفظهم مشفرين على موبايلك بس "
                    "(مفتاح نظام أندرويد، من غير نسخ احتياطي) ويدخل لوحده كل ما جلسة البوابة تنتهي — "
                    "في المزامنة الصامتة كمان. مش بيتبعتوا لأي حتة غير صفحة دخول البوابة نفسها."
                }
                label { class: "f", r#for: "cred-user", "يوزر البوابة (إيميل الـ ERP)" }
                input { id: "cred-user", r#type: "text", value: "{cred_user()}", autocomplete: "username",
                    oninput: move |e| cred_user.set(e.value()) }
                label { class: "f", r#for: "cred-pass", "باسورد البوابة" }
                input { id: "cred-pass", r#type: "password", value: "{cred_pass()}", autocomplete: "current-password",
                    oninput: move |e| cred_pass.set(e.value()) }
                button {
                    class: "btn",
                    disabled: cred_user().trim().is_empty() || cred_pass().is_empty(),
                    onclick: move |_| {
                        send_cmd("save_creds", vec![
                            ("username", Value::Str(cred_user().trim().to_string())),
                            ("password", Value::Str(cred_pass())),
                        ]);
                        cred_pass.set(String::new());
                        message.set("اتحفظت بيانات الدخول مشفرة على موبايلك — من هنا ورايح الدخول تلقائي".to_string());
                    },
                    "احفظ وفعّل الدخول التلقائي"
                }
            }
            p { class: "small",
                "تسجيل الدخول نفسه بيتم في صفحة الجامعة جوه التطبيق، وكوكي الجلسة بيتحفظ على جهازك ومش بيطلع في نسخ احتياطي."
            }
            div { class: "btnrow",
                button { class: "btn ghost", onclick: move |_| cmd_open_portal("login"), "تسجيل دخول البوابة" }
                button { class: "btn ghost", onclick: move |_| cmd_open_portal("sync"), "مزامنة البصمات" }
            }
            if !confirm_clear() {
                button {
                    class: "btn danger",
                    onclick: move |_| confirm_clear.set(true),
                    "جلسة جديدة (تسجيل خروج من البوابة)"
                }
            } else {
                p { "هتسجّل خروج من البوابة جوه التطبيق وهتحتاج تسجّل دخول من جديد — متأكد؟" }
                div { class: "btnrow",
                    button {
                        class: "btn danger",
                        onclick: move |_| {
                            send_cmd("clear_session", vec![]);
                            confirm_clear.set(false);
                            message.set("اتمسحت جلسة البوابة — سجّل دخولك من جديد لما تزَامِن".to_string());
                        },
                        "أيوه، جلسة جديدة"
                    }
                    button { class: "btn ghost", onclick: move |_| confirm_clear.set(false), "لأ، خليها" }
                }
            }
        }

        div { class: "card",
            h2 { "الإجازات الرسمية" }
            p { class: "small", "المصدر: {holiday_source}"
                if !holiday_updated.is_empty() { " • آخر تحديث {holiday_updated}" }
            }
            p { class: "small", "أيام الإجازة وأيام الراحة عمرها ما بتتحسب ناقصة ولا بدون بصمة." }
            div { class: "btnrow",
                button {
                    class: "btn ghost",
                    onclick: move |_| {
                        message.set("بنحدّث الإجازات من الموقع الرسمي لرئاسة الجمهورية…".to_string());
                        send_cmd("refresh_holidays", vec![("url", Value::Str(HOLIDAYS_URL.to_string()))]);
                    },
                    "تحديث من الموقع الرسمي"
                }
                button {
                    class: "btn ghost",
                    onclick: move |_| show_holidays.set(!show_holidays()),
                    if show_holidays() { "إخفاء القائمة" } else { "شوف القائمة ({d.holidays.len()})" }
                }
            }
            if show_holidays() {
                for h in d.holidays.iter() {
                    div { class: "dayrow",
                        div {
                            div { class: "d1", "{h.name}" }
                            div { class: "d2", "{date_label_ar(h.date)}"
                                if !h.note.is_empty() { " — {h.note}" }
                            }
                        }
                    }
                }
            }
        }

        div { class: "card",
            h2 { "التحديثات" }
            p { class: "small", "النسخة الحالية: {VERSION_NAME} (كود {VERSION_CODE}) — التحديث اختياري دايمًا، عمره ما هيتفرض عليك." }
            if let Some(u) = update() {
                p { "في نسخة أحدث: {u.version_name}"
                    if !u.notes.is_empty() { " — {u.notes}" }
                }
                if !progress().is_empty() {
                    p { "{progress()}" }
                }
                button {
                    class: "btn",
                    onclick: move |_| {
                        send_cmd("download_update", vec![("url", Value::Str(u.apk_url.clone()))]);
                        message.set("بيتنزّل التحديث جوه التطبيق…".to_string());
                    },
                    "حدّث دلوقتي"
                }
            }
            button {
                class: "btn ghost",
                onclick: move |_| {
                    update_manual.set(true);
                    message.set("بنتحقق من وجود تحديث…".to_string());
                    request_update_check(true);
                },
                "البحث عن آخر تحديث"
            }
        }

        div { class: "card",
            h2 { "نسخة احتياطية مشفرة" }
            p { class: "small",
                "ملف واحد مشفر بكلمة سر من اختيارك فيه بصماتك وإعداداتك وطلباتك ومرتبك ومسوداتك. "
                "كلمة سر البوابة وكوكي الجلسة مش داخلين أبدًا. لو نسيت كلمة سر النسخة، محدش يقدر يفتحها."
            }
            label { class: "f", r#for: "backup-pass", "كلمة سر النسخة الاحتياطية (6 حروف على الأقل)" }
            input { id: "backup-pass", r#type: "password", value: "{backup_pass()}",
                autocomplete: "new-password",
                oninput: move |e| backup_pass.set(e.value()) }
            div { class: "btnrow",
                button { class: "btn", onclick: move |_| do_backup_export(&backup_pass(), "save", &mut message),
                    "احفظ نسخة احتياطية" }
                button { class: "btn ghost", onclick: move |_| do_backup_export(&backup_pass(), "share", &mut message),
                    "شارك نسخة احتياطية" }
            }
            h3 { "استرجاع نسخة احتياطية" }
            p { class: "small", "الاسترجاع هيبدّل بيانات التطبيق الحالية باللي في النسخة (القديم بيتحفظ كنسخة .bak على الجهاز)." }
            button { class: "btn ghost", onclick: move |_| send_cmd("import_backup", vec![]),
                "اختيار ملف الاسترجاع" }
            label { class: "f", r#for: "restore-pass", "كلمة سر النسخة اللي هتسترجعها" }
            input { id: "restore-pass", r#type: "password", value: "{restore_pass()}",
                autocomplete: "current-password",
                oninput: move |e| restore_pass.set(e.value()) }
            if !confirm_restore() {
                button { class: "btn danger", onclick: move |_| confirm_restore.set(true),
                    "استرجاع النسخة دي" }
            } else {
                p { "متأكد؟ بياناتك الحالية هتتبدل باللي في النسخة الاحتياطية." }
                div { class: "btnrow",
                    button { class: "btn danger", onclick: move |_| {
                        confirm_restore.set(false);
                        do_backup_restore(&restore_pass(), &mut data, &mut message);
                    }, "أيوه، استرجع" }
                    button { class: "btn ghost", onclick: move |_| confirm_restore.set(false), "لأ، إلغاء" }
                }
            }
        }

        div { class: "card",
            h2 { "سجل المزامنة والتشخيص" }
            p { class: "small",
                "آخر مزامنة كاملة: {full_sync_label}"
            }
            if d.state.last_sync_status == "partial" {
                p { class: "small",
                    "آخر محاولة كانت مزامنة جزئية ({fmt_last_sync_ar(&d.state.last_partial_sync)}) — مش محسوبة مزامنة كاملة."
                }
            }
            if !d.state.coverage_from.is_empty() {
                p { class: "small",
                    "فترة التقييم المثبتة لكشف الأيام بدون بصمة: {d.state.coverage_from} لحد {d.state.coverage_to}"
                }
            }
            if !d.state.last_sync_error.is_empty() {
                p { " {d.state.last_sync_error}" }
            }
            p { class: "small",
                if d.state.last_sync_error.is_empty() {
                    "آخر مزامنة عدّت من غير مشاكل."
                } else {
                    "آخر مشكلة: البيانات القديمة محفوظة زي ما هي، والمزامنة هتتحاول تاني لوحدها."
                }
            }
            button {
                class: "btn ghost",
                onclick: {
                    let diag_text = d.diag.iter().rev().take(30)
                        .map(|e| format!("{} | {} | {} | {}", e.time, e.endpoint, if e.ok { "ناجحة" } else { "فاشلة" }, e.detail))
                        .collect::<Vec<_>>().join("\n");
                    move |_| send_cmd("copy_text", vec![("text", Value::Str(diag_text.clone()))])
                },
                "انسخ سجل التشخيص"
            }
            button {
                class: "btn ghost",
                onclick: move |_| show_diag.set(!show_diag()),
                if show_diag() { "إخفاء السجل" } else { "شوف السجل" }
            }
            if show_diag() {
                for e in d.diag.iter().rev().take(30) {
                    div { class: "diag",
                        if e.ok { "ناجحة — " } else { "فاشلة — " }
                        b { "{e.endpoint}" }
                        " — {e.time}"
                        br {}
                        "{e.detail}"
                    }
                }
            }
        }

        if let Some(mig) = d.migration.clone() {
            div { class: "card",
                h2 { "ترحيل بيانات النسخة القديمة" }
                p { class: "small", "اتعمل مرة واحدة في {fmt_last_sync_ar(&mig.done_at)}، والملفات الأصلية فضلت زي ما هي ما اتمسحتش." }
                if !mig.employee_name.is_empty() || !mig.employee_id.is_empty() {
                    p { class: "small", "الموظف: {mig.employee_name} ({mig.employee_id})" }
                }
                for item in mig.imported.iter() {
                    p { class: "small", " {item}" }
                }
                for item in mig.skipped.iter() {
                    p { class: "small", " {item}" }
                }
            }
        }

        div { class: "card",
            h2 { "عن التطبيق" }
            p { class: "small",
                "بصمتي — الإصدار {VERSION_NAME}: "
                "مزامنة بصمات وطلبات ومرتب من بوابة الجامعة، تقديم طلبات بمراجعة وتأكيد صريح، "
                "تسوية ونقص وأوفر تايم، رسوم بيانية، تصدير Excel وPDF، "
                "وترحيل بيانات النسخة القديمة. كلمة سر البوابة بتتكتب في صفحة الجامعة نفسها "
                "ومش بتتحفظ في التطبيق أبدًا. تقدير المرتب تقدير بس، مش رقم رسمي."
            }
            div { class: "btnrow",
                button {
                    class: "btn ghost",
                    onclick: move |_| send_cmd("open_portal", vec![
                        ("mode", Value::Str("browse".to_string())),
                        ("url", Value::Str("https://erp.hu.edu.eg/hri/en/time_off_application".to_string())),
                    ]),
                    "قدّم إذن من البوابة (بيفتح برّه التطبيق)"
                }
                button {
                    class: "btn ghost",
                    onclick: move |_| send_cmd("open_portal", vec![
                        ("mode", Value::Str("browse".to_string())),
                        ("url", Value::Str("https://erp.hu.edu.eg/hri/en/leave_application".to_string())),
                    ]),
                    "قدّم إجازة من البوابة (بيفتح برّه التطبيق)"
                }
            }
        }
    }
}
