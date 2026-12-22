//! Basmety core attendance logic — Rust port of the Kotlin app's rules
//! (sync/SyncManager.kt DayCalc, Periods.kt, Settlement.kt, data/Models.kt).
//!
//! Rules (Ahmed, 2026-11-16):
//! - Flexible entry window 07:30–10:30 is NOT late.
//! - late = max(0, in − latest_entry[10:30]) only.
//! - The day is 8h from actual entry: early = max(0, (in + 8h) − out).
//! - overtime = max(0, worked − required); deficit = max(0, required − worked).
//! - Weekend = Friday (+ Saturday when configured); holidays/ERP leave zero the deficit.
//! - A past workday with no check-in evidence is "missing".
//! - Permissions bank: 2 per period, each covering up to 120 minutes of one part.
//! - Month period is start-anchored and configurable (Periods.kt).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};

/// One-shot launch claim. Android can recreate the NativeActivity in
/// the same process (uiMode/fontScale/density change, "don't keep
/// activities"), which re-enters Rust main(); dioxus/tao then calls
/// ndk_context::initialize_android_context a second time and panics
/// (previous.is_none assertion, seen on Ahmed's realme, v2.8.1).
/// Only the first entry may launch; later entries must not.
static LAUNCH_CLAIMED: AtomicBool = AtomicBool::new(false);

pub fn claim_app_launch() -> bool {
    LAUNCH_CLAIMED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
}

/// Minutes since midnight.
pub type Minutes = i32;

pub fn parse_hm(s: &str) -> Option<Minutes> {
    let s = s.trim();
    // Accept "HH:mm", "HH:mm:ss", "yyyy-MM-dd HH:mm:ss", ISO with T.
    let time_part = s.rsplit([' ', 'T']).next()?;
    let mut it = time_part.split(':');
    let h: i32 = it.next()?.parse().ok()?;
    let m: i32 = it.next()?.parse().ok()?;
    if !(0..24).contains(&h) || !(0..60).contains(&m) {
        return None;
    }
    Some(h * 60 + m)
}

pub fn fmt_hm(mins: Minutes) -> String {
    let mins = mins.rem_euclid(24 * 60);
    format!("{:02}:{:02}", mins / 60, mins % 60)
}

/// 12-hour clock for DISPLAY (Ahmed, 21 Dec 2026: «خلي الوقت ١٢
/// ساعه مش ٢٤»): «08:56 ص» / «05:56 م», wrapped in Unicode
/// directional isolates (FSI…PDI) so RTL text never reverses the
/// digits. Machine/storage formats keep 24h `fmt_hm`.
pub fn fmt_hm12(mins: Minutes) -> String {
    format!("\u{2066}{}\u{2069}", fmt_hm12_plain(mins))
}

/// Same 12-hour clock without isolates, for PDF/XLSX exports whose
/// text engines handle bidi themselves.
pub fn fmt_hm12_plain(mins: Minutes) -> String {
    let mins = mins.rem_euclid(24 * 60);
    let h24 = mins / 60;
    let h12 = match h24 % 12 { 0 => 12, h => h };
    let marker = if h24 < 12 { "ص" } else { "م" };
    format!("{:02}:{:02} {}", h12, mins % 60, marker)
}

/// Arabic count with correct plural agreement (critique 71/72):
/// 1 = «ساعة» (singular, no numeral), 2 = «ساعتين» (dual),
/// 3–10 = «3 ساعات» (few plural), 11+ = «15 ساعة» (singular accusative
/// form as used in the app's Egyptian Arabic). `forms` is
/// (singular, dual, few_plural, many). Zero takes the many form with
/// the numeral («0 يوم») so an explicit zero stays visible.
pub fn fmt_count_ar(n: i64, forms: (&str, &str, &str, &str)) -> String {
    let (one, two, few, many) = forms;
    match n {
        1 => one.to_string(),
        2 => two.to_string(),
        3..=10 => format!("{n} {few}"),
        _ => format!("{n} {many}"),
    }
}

/// «يوم / يومين / 5 أيام / 15 يوم» (critique 72).
pub fn fmt_days_ar(n: i64) -> String {
    fmt_count_ar(n, ("يوم", "يومين", "أيام", "يوم"))
}

/// «طلب / طلبين / 5 طلبات / 15 طلب».
pub fn fmt_requests_ar(n: i64) -> String {
    fmt_count_ar(n, ("طلب", "طلبين", "طلبات", "طلب"))
}

/// Arabic duration with plural agreement and zero parts dropped
/// (critique 71): 60 = «ساعة», 120 = «ساعتين», 180 = «3 ساعات»,
/// 90 = «ساعة و30 دقيقة», 45 = «45 دقيقة», 0 = «0 دقيقة».
pub fn fmt_minutes_ar(m: i32) -> String {
    let sign = if m < 0 { "-" } else { "" };
    let a = m.abs();
    let (h, mm) = (a / 60, a % 60);
    let hours = fmt_count_ar(h as i64, ("ساعة", "ساعتين", "ساعات", "ساعة"));
    let minutes = fmt_count_ar(mm as i64, ("دقيقة", "دقيقتين", "دقائق", "دقيقة"));
    match (h > 0, mm > 0) {
        (true, true) => format!("{sign}{hours} و{minutes}"),
        (true, false) => format!("{sign}{hours}"),
        (false, true) => format!("{sign}{minutes}"),
        (false, false) => format!("{sign}0 دقيقة"),
    }
}

// ---------------------------------------------------------------- dates

/// A civil date with proleptic-Gregorian arithmetic (no external deps).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Date {
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        if !(1..=12).contains(&month) || day < 1 || day > Self::days_in_month(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    pub fn parse(s: &str) -> Option<Date> {
        let s = s.trim();
        let date_part = s.split([' ', 'T']).next()?;
        let mut it = date_part.split('-');
        let y: i32 = it.next()?.parse().ok()?;
        let m: u32 = it.next()?.parse().ok()?;
        let d: u32 = it.next()?.parse().ok()?;
        Date::new(y, m, d)
    }

    pub fn days_in_month(year: i32, month: u32) -> u32 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => {
                if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                    29
                } else {
                    28
                }
            }
            _ => 0,
        }
    }

    /// Days since 1970-01-01 (Howard Hinnant's civil algorithm).
    pub fn to_epoch_days(self) -> i64 {
        let y = if self.month <= 2 { self.year - 1 } else { self.year } as i64;
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = ((self.month + 9) % 12) as i64;
        let doy = (153 * mp + 2) / 5 + self.day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    pub fn from_epoch_days(z: i64) -> Date {
        let z = z + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        Date {
            year: (y + if m <= 2 { 1 } else { 0 }) as i32,
            month: m,
            day: d,
        }
    }

    pub fn add_days(self, n: i64) -> Date {
        Date::from_epoch_days(self.to_epoch_days() + n)
    }

    /// 0 = Monday … 6 = Sunday (1970-01-01 was a Thursday).
    pub fn weekday(self) -> u32 {
        (self.to_epoch_days() + 3).rem_euclid(7) as u32
    }

    pub fn is_friday(self) -> bool {
        self.weekday() == 4
    }
    pub fn is_saturday(self) -> bool {
        self.weekday() == 5
    }

    fn first_of_month(self) -> Date {
        Date { year: self.year, month: self.month, day: 1 }
    }

    fn add_months(self, n: i32) -> Date {
        let total = self.year * 12 + (self.month as i32 - 1) + n;
        let year = total.div_euclid(12);
        let month = (total.rem_euclid(12) + 1) as u32;
        let day = self.day.min(Self::days_in_month(year, month));
        Date { year, month, day }
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

pub const MONTHS_AR: [&str; 12] = [
    "يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو",
    "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر",
];

// ---------------------------------------------------------------- settings / records

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub shift_start: Minutes,   // 07:30
    pub latest_entry: Minutes,  // 10:30
    pub required_hours: i32,    // 8
    pub saturday_weekend: bool, // true
    pub month_start_day: u32,   // 1
    pub month_end_day: u32,     // 31 (derived: day before next start)
    // v2.8.3: has the user explicitly set their month period?
    // HU employees each have a different period start/end; until
    // set, calendar month applies and Home shows a gentle prompt.
    pub period_set: bool,       // default false
    // Phase 2: notifications / reminder / auto-sync (Kotlin had no quiet
    // hours; defaults are conservative and editable in Settings).
    pub quiet_start: Minutes,   // 23:00 — no notifications from here…
    pub quiet_end: Minutes,     // 06:00 — …until here (wraps midnight)
    pub reminder_enabled: bool, // checkout reminder
    pub reminder_lead_min: i32, // remind this many minutes before target out
    pub auto_sync: bool,        // auto-sync on app open if session alive
    // Phase 3: remind when a request stays «فتح»/pending this many days.
    pub open_request_days: i32, // default 3
    // v2.4 redesign: one of purple/green/night/gold/copper.
    pub theme_id: String, // default "purple" (royal purple)
    // v2.5: hide salary amounts behind eye toggle (persisted choice).
    // Critique 16: hidden by default — a fresh install (or a settings
    // file with no hideSalary key) must never show salary amounts.
    pub hide_salary: bool, // default true
    // v2.6: greeting name — NEVER hardcoded. display_name is the user's
    // own override from Settings («الاسم المعروض»); portal_name is
    // derived from the signed-in portal profile (salary slip employee
    // name / migrated employeeName) during sync. Both default "".
    pub display_name: String,
    pub portal_name: String,
    // v2.7 feature toggles (all migration-safe: absent keys in an
    // older settings.json fall back to these defaults in store.rs).
    pub bg_sync_enabled: bool,          // default true — periodic background sync
    pub forgotten_alert_enabled: bool,  // default true — «لسه ما بصمتش خروج» alert
    pub monthly_summary_enabled: bool,  // default true — period-start summary notification
    pub theme_auto: bool,               // default true — follow system light/dark
    pub app_lock_enabled: bool,         // default false — biometric/PIN app lock
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            shift_start: 7 * 60 + 30,
            latest_entry: 10 * 60 + 30,
            required_hours: 8,
            saturday_weekend: true,
            month_start_day: 1,
            month_end_day: 31,
            period_set: false,
            quiet_start: 23 * 60,
            quiet_end: 6 * 60,
            reminder_enabled: true,
            reminder_lead_min: 10,
            auto_sync: true,
            open_request_days: 3,
            theme_id: "purple".to_string(),
            hide_salary: true,
            display_name: String::new(),
            portal_name: String::new(),
            bg_sync_enabled: true,
            forgotten_alert_enabled: true,
            monthly_summary_enabled: false, // v2.9 smart-notifications only
            theme_auto: true,
            app_lock_enabled: false,
        }
    }
}

impl Settings {
    pub fn required_minutes(&self) -> i32 {
        self.required_hours * 60
    }
    /// Nominal shift end from the official start (07:30 + 8h = 15:30).
    pub fn shift_end(&self) -> Minutes {
        self.shift_start + self.required_minutes()
    }
}

/// First name for the small secondary greeting line: the user's own
/// Settings override wins, else the portal-derived name, else None
/// (greeting then carries no name at all). Never hardcoded.
pub fn greeting_first_name(s: &Settings) -> Option<String> {
    for cand in [&s.display_name, &s.portal_name] {
        if let Some(first) = cand.split_whitespace().next() {
            if !first.is_empty() {
                return Some(first.to_string());
            }
        }
    }
    None
}

/// Basmety-identity home headline (v2.6, Ahmed: «اعمل ترحيب مختلف
/// بهوية بصمتي»): status-driven, fingerprint-centred, no generic
/// «صباح الخير، <name>». Returns the headline for today's state.
#[allow(clippy::too_many_arguments)]
pub fn home_headline(
    status: Option<DayStatus>,
    has_in: bool,
    has_out: bool,
    worked_minutes: i32,
    required_minutes: i32,
    is_weekend: bool,
    is_holiday: bool,
    has_any_data: bool,
) -> &'static str {
    if is_holiday || status == Some(DayStatus::Holiday) {
        return "إجازة رسمية — بصمتك مستريحة النهارده";
    }
    if is_weekend || status == Some(DayStatus::Weekend) {
        return "ويك إند — مفيش بصمة النهارده";
    }
    match status {
        Some(DayStatus::Leave) => return "إجازة النهارده — يومك متسجل من غير بصمة",
        Some(DayStatus::Mission) => return "مأمورية النهارده — بصمتك برّه المكتب",
        Some(DayStatus::Classified) => return "يومك متصنّف — بصمتك متغطية",
        _ => {}
    }
    if has_out && !has_in {
        return "بصمة خروج من غير دخول — راجع يومك";
    }
    if has_out {
        if worked_minutes >= required_minutes {
            return "يومك اكتمل — بصمتك في مكانها";
        }
        return "بصمة خروجك اتسجلت — لسه في نقص النهارده";
    }
    if has_in {
        if required_minutes - worked_minutes <= 30 {
            return "قربت تكمّل يومك";
        }
        return "بصمتك اتسجلت — يومك بدأ";
    }
    if !has_any_data {
        return "لسه مفيش بصمات — زامِن من البوابة وابدأ";
    }
    "بصمتك لسه ما اتسجلتش النهارده"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayStatus {
    Work,
    Holiday,
    Weekend,
    Leave,
    Mission,
    Missing,
    Classified,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayRecord {
    pub date: Date,
    pub in_time: Option<Minutes>,
    pub out_time: Option<Minutes>,
    pub worked_minutes: i32,
    pub late_minutes: i32,
    pub early_minutes: i32,
    pub deficit_minutes: i32,
    pub overtime_minutes: i32,
    pub after_latest_entry: bool,
    pub status: DayStatus,
    pub classification_type: Option<String>,
    pub classification_note: Option<String>,
    /// Legacy permission use: entry / exit parts settled with an إذن.
    pub permission_entry: bool,
    pub permission_exit: bool,
    pub closed: bool,
    pub manual_entry: bool,
    /// Per-field manual provenance (critique 2): a manual entry must
    /// not block a portal exit and vice versa. `manual_entry` stays
    /// as the any-manual summary for older UI/JSON.
    pub manual_in: bool,
    pub manual_out: bool,
    /// Derived by enrich() (critique 8): exit punch with no entry.
    pub missing_checkin: bool,
    /// Derived by enrich() (critique 8): past entry with no exit.
    /// Such a day is NOT complete and NOT a plain absence.
    pub missing_checkout: bool,
}

impl DayRecord {
    pub fn new(date: Date) -> Self {
        DayRecord {
            date,
            in_time: None,
            out_time: None,
            worked_minutes: 0,
            late_minutes: 0,
            early_minutes: 0,
            deficit_minutes: 0,
            overtime_minutes: 0,
            after_latest_entry: false,
            status: DayStatus::Work,
            classification_type: None,
            classification_note: None,
            permission_entry: false,
            permission_exit: false,
            closed: false,
            manual_entry: false,
            manual_in: false,
            manual_out: false,
            missing_checkin: false,
            missing_checkout: false,
        }
    }

    /// Both punches present — the only "complete" shape (critique 8).
    pub fn has_both_punches(&self) -> bool {
        self.in_time.is_some() && self.out_time.is_some()
    }
}

/// Punch completeness of a day (critique 8). Distinct from DayStatus:
/// an exit-only day is MissingCheckIn, never Missing (absence); a
/// past entry-only day is MissingCheckOut, never complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PunchState {
    Complete,
    InProgress,      // entry today, exit still expected
    MissingCheckIn,  // exit only
    MissingCheckOut, // past entry only
    NoPunch,
    NotRequired, // weekend / holiday / leave / classified
}

/// THE single "attendance-required day" definition (critique 11):
/// a workday that is not a weekend, not an official holiday, not an
/// ERP leave day and not classified (إجازة/مأمورية/…). Deficit,
/// settlement, bank and summary all gate on this — a holiday or
/// classified day can never accrue late/early/deficit.
pub fn attendance_required(
    date: Date,
    classification_type: Option<&str>,
    s: &Settings,
    holidays: &BTreeSet<Date>,
    erp_leaves: &BTreeSet<Date>,
) -> bool {
    let is_weekend = date.is_friday() || (s.saturday_weekend && date.is_saturday());
    !is_weekend
        && !holidays.contains(&date)
        && !erp_leaves.contains(&date)
        && classification_type.map(|c| c.trim().is_empty()).unwrap_or(true)
}

/// Status-based required check for already-enriched records (summary /
/// settlement / bank, which do not all carry the holiday set).
pub fn status_attendance_required(d: &DayRecord) -> bool {
    d.classification_type
        .as_deref()
        .map(|c| c.trim().is_empty())
        .unwrap_or(true)
        && matches!(d.status, DayStatus::Work | DayStatus::Missing)
}

pub fn punch_state(
    d: &DayRecord,
    s: &Settings,
    holidays: &BTreeSet<Date>,
    erp_leaves: &BTreeSet<Date>,
    today: Date,
) -> PunchState {
    if !attendance_required(d.date, d.classification_type.as_deref(), s, holidays, erp_leaves) {
        return PunchState::NotRequired;
    }
    match (d.in_time, d.out_time) {
        (Some(_), Some(_)) => PunchState::Complete,
        (Some(_), None) => {
            if d.date < today {
                PunchState::MissingCheckOut
            } else {
                PunchState::InProgress
            }
        }
        (None, Some(_)) => PunchState::MissingCheckIn,
        (None, None) => PunchState::NoPunch,
    }
}

/// Absolute exit minute on the entry day's timeline: an exit earlier
/// than the entry is next-morning (22:00 → 06:00 = 1800), never a
/// negative or 1440-minute early (critique 9).
pub fn absolute_out(in_t: Minutes, out_t: Minutes) -> Minutes {
    if out_t < in_t {
        out_t + 24 * 60
    } else {
        out_t
    }
}

/// Deterministic re-derivation from raw facts only (critique 10).
/// Raw inputs: date, in/out punches, classification (+note),
/// permission flags, manual provenance, and a duration-only
/// `worked_minutes` when the day has NO punches at all. Everything
/// else (worked/late/early/deficit/overtime/closed/status/
/// missing_checkin/missing_checkout/after_latest_entry) is recomputed
/// from scratch on every call — stale derived values never survive
/// the disappearance of their cause. `today` is injected for tests.
pub fn enrich(
    d: &mut DayRecord,
    s: &Settings,
    holidays: &BTreeSet<Date>,
    erp_leaves: &BTreeSet<Date>,
    today: Date,
) {
    // A stale ERP-derived classification is not raw evidence: if the
    // ERP leave set no longer contains the day, it must not live on.
    if !erp_leaves.contains(&d.date) {
        if let Some(cls) = &d.classification_type {
            if cls.starts_with("إجازة (من ERP)") {
                d.classification_type = None;
                d.classification_note = None;
            }
        }
    }
    // Legacy manual flag (whole-day) -> per-field provenance for the
    // punches that exist. Merge sets the per-field flags explicitly,
    // so a portal-filled field is never re-marked manual here.
    if d.manual_entry && !d.manual_in && !d.manual_out {
        d.manual_in = d.in_time.is_some();
        d.manual_out = d.out_time.is_some();
    }
    d.manual_entry = d.manual_in || d.manual_out;

    let is_weekend = d.date.is_friday() || (s.saturday_weekend && d.date.is_saturday());
    let is_holiday = holidays.contains(&d.date);
    let is_erp_leave = erp_leaves.contains(&d.date);
    let required_day = attendance_required(
        d.date,
        d.classification_type.as_deref(),
        s,
        holidays,
        erp_leaves,
    );
    let (in_t, out_t) = (d.in_time, d.out_time);
    let required = s.required_minutes();

    // --- worked / closed: both punches or it is not closed (8).
    let duration_only_worked = if in_t.is_none() && out_t.is_none() {
        d.worked_minutes.max(0)
    } else {
        0
    };
    d.closed = in_t.is_some() && out_t.is_some();
    d.worked_minutes = match (in_t, out_t) {
        (Some(i), Some(o)) => absolute_out(i, o) - i,
        _ => duration_only_worked,
    };

    // --- late / early / deficit / overtime (9, 11).
    // Overnight shift (evening entry, next-morning exit): the morning
    // latest-entry window does not apply — 22:00->06:00 is a full
    // night, not 690 late + 1440 early.
    let overnight = match (in_t, out_t) {
        (Some(i), Some(o)) => o < i && i >= 12 * 60,
        _ => false,
    };
    d.after_latest_entry = required_day
        && !overnight
        && in_t.map(|t| t > s.latest_entry).unwrap_or(false);
    d.late_minutes = if required_day && !overnight {
        in_t.map(|i| (i - s.latest_entry).max(0)).unwrap_or(0)
    } else {
        0
    };
    d.early_minutes = if required_day {
        match (in_t, out_t) {
            (Some(i), Some(o)) => (i + required - absolute_out(i, o)).max(0),
            _ => 0,
        }
    } else {
        0
    };
    d.deficit_minutes = if required_day && d.closed {
        (required - d.worked_minutes).max(0)
    } else {
        0
    };
    // Overtime is real extra work even on a holiday/weekend; only
    // deficit-side figures are gated by attendance-required.
    d.overtime_minutes = if d.closed {
        (d.worked_minutes - required).max(0)
    } else {
        0
    };

    // --- missing-punch states (8): exit-only != absence,
    // entry-only past != complete.
    d.missing_checkin = required_day && in_t.is_none() && out_t.is_some();
    d.missing_checkout = required_day && in_t.is_some() && out_t.is_none() && d.date < today;

    // --- status, fully re-derived.
    d.status = if let Some(cls) = &d.classification_type {
        if cls.trim() == "مأمورية" {
            DayStatus::Mission
        } else {
            DayStatus::Classified
        }
    } else if is_holiday {
        DayStatus::Holiday
    } else if is_weekend {
        DayStatus::Weekend
    } else if is_erp_leave {
        DayStatus::Leave
    } else if required_day
        && in_t.is_none()
        && out_t.is_none()
        && d.worked_minutes == 0
        && d.date < today
    {
        DayStatus::Missing
    } else {
        DayStatus::Work
    };
}

// ---------------------------------------------------------------- periods (Periods.kt)

fn clamp_day(month_first: Date, day: u32) -> Date {
    let dim = Date::days_in_month(month_first.year, month_first.month);
    Date { day: day.clamp(1, 31).min(dim), ..month_first }
}

/// The [start, end] period containing `date` under the settings.
/// Start-anchored: guarantees a partition, no gaps/overlaps.
pub fn period_containing(date: Date, s: &Settings) -> (Date, Date) {
    let sd = s.month_start_day.clamp(1, 31);
    let first = date.first_of_month();
    let mut start = clamp_day(first, sd);
    if date < start {
        start = clamp_day(first.add_months(-1), sd);
    }
    let next_start = clamp_day(start.first_of_month().add_months(1), sd);
    (start, next_start.add_days(-1))
}

pub fn period_previous(period: (Date, Date), s: &Settings) -> (Date, Date) {
    period_containing(period.0.add_days(-1), s)
}

pub fn period_next(period: (Date, Date), s: &Settings) -> (Date, Date) {
    period_containing(period.1.add_days(1), s)
}

pub fn period_contains(period: (Date, Date), date: Date) -> bool {
    date >= period.0 && date <= period.1
}

/// End day derived from a start day: the day before the next
/// period starts (start 21 -> end 20; start 1 -> end 31, the
/// calendar month). Membership is start-anchored, so this is the
/// only end day consistent with a gapless partition.
pub fn derived_end_day(start_day: u32) -> u32 {
    let sd = start_day.clamp(1, 31);
    if sd == 1 { 31 } else { sd - 1 }
}

/// Validate a user-entered (start, end) pair. Both inputs are
/// supported, but they must agree with the start-anchored rule —
/// a mismatched end is rejected with an explanation instead of
/// being silently ignored (the pre-v2.8.3 behaviour).
pub fn period_days_error_ar(start_day: u32, end_day: u32) -> Option<String> {
    if !(1..=31).contains(&start_day) || !(1..=31).contains(&end_day) {
        return Some("يوم البداية والنهاية لازم يكونوا من 1 لحد 31".to_string());
    }
    let derived = derived_end_day(start_day);
    if end_day != derived {
        return Some(format!(
            "نهاية الفترة لازم تكون اليوم اللي قبل بداية الفترة اللي بعدها: بداية {start_day} يعني نهاية {derived} — عدّل النهاية لـ{derived} أو غيّر البداية"
        ));
    }
    None
}

/// «26 أكتوبر – 25 نوفمبر 2026» (year once, on the end; shown on
/// both sides when the period crosses a year boundary).
pub fn period_label_ar(period: (Date, Date)) -> String {
    let (a, b) = period;
    if a.year != b.year {
        return format!(
            "{} {} {} – {} {} {}",
            a.day,
            MONTHS_AR[(a.month - 1) as usize],
            a.year,
            b.day,
            MONTHS_AR[(b.month - 1) as usize],
            b.year
        );
    }
    format!(
        "{} {} – {} {} {}",
        a.day,
        MONTHS_AR[(a.month - 1) as usize],
        b.day,
        MONTHS_AR[(b.month - 1) as usize],
        b.year
    )
}

// ---------------------------------------------------------------- settlement (Settlement.kt basics)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instrument {
    Pending,
    Permission, // إذن
    Mission,    // مأمورية
}

#[derive(Clone, Debug, PartialEq)]
pub struct DaySettlement {
    pub date: Date,
    pub morning: Instrument,
    pub evening: Instrument,
    pub whole_day_leave: bool,
    pub entered_on_system: bool,
}

impl DaySettlement {
    pub fn new(date: Date) -> Self {
        DaySettlement {
            date,
            morning: Instrument::Pending,
            evening: Instrument::Pending,
            whole_day_leave: false,
            entered_on_system: false,
        }
    }
}

/// Per-part needs from raw times, gated by the single
/// attendance-required definition (critique 11): holiday / weekend /
/// leave / classified days need nothing. Morning = late (known as
/// soon as the entry exists, including a past entry-only day);
/// evening = early shortfall on an absolute timeline, so an
/// after-midnight exit is sane (critique 9). A missing punch is an
/// unknown need, surfaced via SettleEntry flags — never invented
/// minutes.
pub fn settlement_needs(d: &DayRecord, s: &Settings) -> (i32, i32) {
    if !status_attendance_required(d) {
        return (0, 0);
    }
    let overnight = match (d.in_time, d.out_time) {
        (Some(i), Some(o)) => o < i && i >= 12 * 60,
        _ => false,
    };
    let morning = if overnight {
        0
    } else {
        d.in_time.map(|i| (i - s.latest_entry).max(0)).unwrap_or(0)
    };
    let evening = match (d.in_time, d.out_time) {
        (Some(i), Some(o)) => (i + s.required_minutes() - absolute_out(i, o)).max(0),
        _ => 0,
    };
    (morning, evening)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Morning,
    Evening,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartState {
    Pending,
    Permission,
    Mission,
    Leave,
}

/// The one resolver of how a part is settled (explicit choice wins,
/// whole-day leave overrides, legacy permissionUse applies otherwise).
pub fn part_state(
    date: Date,
    part: Part,
    days: &BTreeMap<Date, DayRecord>,
    settlements: &BTreeMap<Date, DaySettlement>,
) -> PartState {
    if let Some(st) = settlements.get(&date) {
        if st.whole_day_leave {
            return PartState::Leave;
        }
        match if part == Part::Morning { st.morning } else { st.evening } {
            Instrument::Permission => return PartState::Permission,
            Instrument::Mission => return PartState::Mission,
            Instrument::Pending => {}
        }
    }
    match days.get(&date) {
        Some(d) => {
            let legacy = if part == Part::Morning {
                d.permission_entry
            } else {
                d.permission_exit
            };
            if legacy {
                PartState::Permission
            } else {
                PartState::Pending
            }
        }
        None => PartState::Pending,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BankState {
    pub used: i32,
    pub covered_minutes: i32,
}

impl BankState {
    pub fn remaining(&self) -> i32 {
        (2 - self.used).max(0)
    }
}

/// Permissions bank for a period: 2 per period, each covering up to
/// 120 minutes of one part of one day.
pub fn month_bank(
    days: &BTreeMap<Date, DayRecord>,
    settlements: &BTreeMap<Date, DaySettlement>,
    settings: &Settings,
    period: (Date, Date),
) -> BankState {
    let (mut used, mut covered) = (0, 0);
    for d in days.values() {
        if !period_contains(period, d.date) || !status_attendance_required(d) {
            continue; // holiday/weekend/classified never burn the bank (11)
        }
        let (m_need, e_need) = settlement_needs(d, settings);
        if (m_need > 0 || d.missing_checkin)
            && part_state(d.date, Part::Morning, days, settlements) == PartState::Permission
        {
            used += 1;
            covered += m_need.min(120);
        }
        if (e_need > 0 || d.missing_checkout)
            && part_state(d.date, Part::Evening, days, settlements) == PartState::Permission
        {
            used += 1;
            covered += e_need.min(120);
        }
    }
    BankState { used, covered_minutes: covered }
}

/// Minutes of a part still unsettled (إذن covers only its 120 cap).
pub fn part_pending_minutes(state: PartState, need: i32) -> i32 {
    match state {
        PartState::Pending => need,
        PartState::Permission => (need - 120).max(0),
        _ => 0,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettleEntry {
    pub date: Date,
    pub morning_need: i32,
    pub evening_need: i32,
    pub is_missing: bool,
    pub fully_settled: bool,
    pub morning_pending: i32,
    pub evening_pending: i32,
    /// Exit-only day: morning need is unknown, not zero-settled (8).
    pub missing_checkin: bool,
    /// Past entry-only day: evening need is unknown (8).
    pub missing_checkout: bool,
}

/// The settlement list for a period: deficit days + unclassified
/// missing days + missing-punch days. Non-required days (holiday /
/// weekend / leave / classified) never appear (critique 11).
pub fn settle_entries(
    days: &BTreeMap<Date, DayRecord>,
    settlements: &BTreeMap<Date, DaySettlement>,
    settings: &Settings,
    period: (Date, Date),
) -> Vec<SettleEntry> {
    let mut out = Vec::new();
    for d in days.values().filter(|d| period_contains(period, d.date)) {
        if !status_attendance_required(d) {
            continue;
        }
        let is_missing = d.status == DayStatus::Missing
            && d.classification_type.is_none()
            && d.in_time.is_none()
            && d.out_time.is_none();
        if is_missing {
            let st = settlements.get(&d.date);
            let settled = st.map(|s| s.whole_day_leave).unwrap_or(false)
                || st
                    .map(|s| s.morning == Instrument::Mission && s.evening == Instrument::Mission)
                    .unwrap_or(false);
            out.push(SettleEntry {
                date: d.date,
                morning_need: 0,
                evening_need: 0,
                is_missing: true,
                fully_settled: settled,
                morning_pending: 0,
                evening_pending: 0,
                missing_checkin: false,
                missing_checkout: false,
            });
            continue;
        }
        let (m_need, e_need) = settlement_needs(d, settings);
        if m_need <= 0 && e_need <= 0 && !d.missing_checkin && !d.missing_checkout {
            continue;
        }
        let m_state = part_state(d.date, Part::Morning, days, settlements);
        let e_state = part_state(d.date, Part::Evening, days, settlements);
        let m_pend = part_pending_minutes(m_state, m_need);
        let e_pend = part_pending_minutes(e_state, e_need);
        // An unknown missing-punch need is settled only by an explicit
        // instrument on that part — never by the zero minutes.
        let checkin_settled = !d.missing_checkin || m_state != PartState::Pending;
        let checkout_settled = !d.missing_checkout || e_state != PartState::Pending;
        out.push(SettleEntry {
            date: d.date,
            morning_need: m_need,
            evening_need: e_need,
            is_missing: false,
            fully_settled: m_pend == 0 && e_pend == 0 && checkin_settled && checkout_settled,
            morning_pending: m_pend,
            evening_pending: e_pend,
            missing_checkin: d.missing_checkin,
            missing_checkout: d.missing_checkout,
        });
    }
    out
}

// ---------------------------------------------------------------- month summary

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MonthSummary {
    pub worked_minutes: i32,
    pub overtime_minutes: i32,
    /// Attendance-required closed days only: late + early (11).
    pub deficit_minutes: i32,
    pub complete_days: i32,
    pub missing_days: i32,
    pub missing_checkin_days: i32,
    pub missing_checkout_days: i32,
}

/// Summary over enriched records. Deficit/complete/missing counts
/// gate on the single attendance-required definition via the
/// enriched status + classification (critique 11); an entry-only or
/// exit-only day is never "complete" (critique 8).
pub fn month_summary(days: &BTreeMap<Date, DayRecord>, period: (Date, Date)) -> MonthSummary {
    let mut s = MonthSummary::default();
    for d in days.values().filter(|d| period_contains(period, d.date)) {
        s.worked_minutes += d.worked_minutes;
        s.overtime_minutes += d.overtime_minutes;
        if status_attendance_required(d) && d.closed && d.has_both_punches() {
            s.deficit_minutes += d.late_minutes + d.early_minutes;
            if d.late_minutes + d.early_minutes == 0 {
                s.complete_days += 1;
            }
        }
        if d.status == DayStatus::Missing && status_attendance_required(d) {
            s.missing_days += 1;
        }
        if d.missing_checkin {
            s.missing_checkin_days += 1;
        }
        if d.missing_checkout {
            s.missing_checkout_days += 1;
        }
    }
    s
}

/// Summary that re-derives every record first (critique 10/11), for
/// callers holding possibly-stale stored records.
pub fn month_summary_checked(
    days: &BTreeMap<Date, DayRecord>,
    settings: &Settings,
    holidays: &BTreeSet<Date>,
    erp_leaves: &BTreeSet<Date>,
    period: (Date, Date),
    today: Date,
) -> MonthSummary {
    let fresh: BTreeMap<Date, DayRecord> = days
        .iter()
        .map(|(date, d)| {
            let mut d = d.clone();
            enrich(&mut d, settings, holidays, erp_leaves, today);
            (*date, d)
        })
        .collect();
    month_summary(&fresh, period)
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_claimed_only_once() {
        // Regression: activity recreate in same process re-enters
        // main(); second launch panicked in ndk-context init.
        assert!(claim_app_launch());
        assert!(!claim_app_launch());
        assert!(!claim_app_launch());
    }

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y, m, day).unwrap()
    }
    fn hm(h: i32, m: i32) -> Minutes {
        h * 60 + m
    }
    fn day(date: Date, i: Option<Minutes>, o: Option<Minutes>) -> DayRecord {
        let mut r = DayRecord::new(date);
        r.in_time = i;
        r.out_time = o;
        r
    }
    fn enrich_default(r: &mut DayRecord) {
        enrich(r, &Settings::default(), &BTreeSet::new(), &BTreeSet::new(), d(2026, 12, 20));
    }

    #[test]
    fn date_roundtrip_and_weekday() {
        // 2026-12-20 is a Sunday; 2026-12-18 a Friday.
        assert_eq!(d(2026, 12, 20).weekday(), 6);
        assert!(d(2026, 12, 18).is_friday());
        assert!(d(2026, 12, 19).is_saturday());
        for date in [d(1970, 1, 1), d(2024, 2, 29), d(2026, 12, 20), d(2099, 12, 31)] {
            assert_eq!(Date::from_epoch_days(date.to_epoch_days()), date);
        }
        assert_eq!(Date::parse("2026-12-20"), Some(d(2026, 12, 20)));
        assert_eq!(Date::parse("2026-02-30"), None);
    }

    #[test]
    fn flexible_entry_is_not_late() {
        // In 09:45 (inside 07:30–10:30), out 17:45 = full 8h from entry.
        let mut r = day(d(2026, 12, 14), Some(hm(9, 45)), Some(hm(17, 45)));
        enrich_default(&mut r);
        assert_eq!(r.late_minutes, 0);
        assert_eq!(r.early_minutes, 0);
        assert_eq!(r.worked_minutes, 480);
        assert_eq!(r.deficit_minutes, 0);
        assert_eq!(r.overtime_minutes, 0);
        assert!(!r.after_latest_entry);
    }

    #[test]
    fn late_only_after_latest_entry() {
        // In 11:10 → 40 min late; out 19:10 → full 8h, no early.
        let mut r = day(d(2026, 12, 14), Some(hm(11, 10)), Some(hm(19, 10)));
        enrich_default(&mut r);
        assert_eq!(r.late_minutes, 40);
        assert!(r.after_latest_entry);
        assert_eq!(r.early_minutes, 0);
    }

    #[test]
    fn early_is_shortfall_from_own_8h() {
        // In 08:00, out 15:00 → target 16:00, early 60, deficit 60.
        let mut r = day(d(2026, 12, 14), Some(hm(8, 0)), Some(hm(15, 0)));
        enrich_default(&mut r);
        assert_eq!(r.early_minutes, 60);
        assert_eq!(r.deficit_minutes, 60);
        assert_eq!(r.worked_minutes, 420);
    }

    #[test]
    fn overtime_beyond_8h() {
        let mut r = day(d(2026, 12, 14), Some(hm(7, 30)), Some(hm(17, 0)));
        enrich_default(&mut r);
        assert_eq!(r.overtime_minutes, 90);
        assert_eq!(r.deficit_minutes, 0);
    }

    #[test]
    fn missing_past_workday() {
        let mut r = day(d(2026, 12, 14), None, None); // Monday
        enrich_default(&mut r);
        assert_eq!(r.status, DayStatus::Missing);
        // Weekend with no punches is not missing.
        let mut w = day(d(2026, 12, 18), None, None); // Friday
        enrich_default(&mut w);
        assert_eq!(w.status, DayStatus::Weekend);
        // Today with no punch yet is not missing.
        let mut t = day(d(2026, 12, 20), None, None);
        enrich_default(&mut t);
        assert_ne!(t.status, DayStatus::Missing);
    }

    #[test]
    fn holiday_zeroes_deficit() {
        let mut holidays = BTreeSet::new();
        holidays.insert(d(2026, 12, 14));
        let mut r = day(d(2026, 12, 14), Some(hm(8, 0)), Some(hm(12, 0)));
        enrich(&mut r, &Settings::default(), &holidays, &BTreeSet::new(), d(2026, 12, 20));
        assert_eq!(r.status, DayStatus::Holiday);
        assert_eq!(r.deficit_minutes, 0);
    }

    #[test]
    fn period_calendar_month_default() {
        let s = Settings::default();
        assert_eq!(period_containing(d(2026, 12, 20), &s), (d(2026, 12, 1), d(2026, 12, 31)));
        assert_eq!(period_containing(d(2026, 2, 10), &s), (d(2026, 2, 1), d(2026, 2, 28)));
    }

    #[test]
    fn period_cross_month_26_to_25() {
        let s = Settings { month_start_day: 26, month_end_day: 25, ..Settings::default() };
        assert_eq!(period_containing(d(2026, 11, 20), &s), (d(2026, 10, 26), d(2026, 11, 25)));
        assert_eq!(period_containing(d(2026, 11, 26), &s), (d(2026, 11, 26), d(2026, 12, 25)));
        let p = period_containing(d(2026, 11, 20), &s);
        assert_eq!(period_next(p, &s), (d(2026, 11, 26), d(2026, 12, 25)));
        assert_eq!(period_previous(p, &s), (d(2026, 9, 26), d(2026, 10, 25)));
        assert_eq!(period_label_ar(p), "26 أكتوبر – 25 نوفمبر 2026");
    }

    #[test]
    fn period_start_21_and_validation() {
        // Ahmed's example shape: 21 Nov – 20 Dec.
        let s = Settings { month_start_day: 21, month_end_day: 20, ..Settings::default() };
        assert_eq!(period_containing(d(2026, 12, 20), &s), (d(2026, 11, 21), d(2026, 12, 20)));
        assert_eq!(period_containing(d(2026, 12, 21), &s), (d(2026, 12, 21), d(2027, 1, 20)));
        assert_eq!(period_label_ar(period_containing(d(2026, 12, 20), &s)),
                   "21 نوفمبر – 20 ديسمبر 2026");
        // Year rollover label shows both years.
        assert_eq!(period_label_ar(period_containing(d(2026, 12, 21), &s)),
                   "21 ديسمبر 2026 – 20 يناير 2027");
        // Derived end + validation: mismatch is an error, never ignored.
        assert_eq!(derived_end_day(21), 20);
        assert_eq!(derived_end_day(1), 31);
        assert_eq!(derived_end_day(31), 30);
        assert!(period_days_error_ar(21, 20).is_none());
        assert!(period_days_error_ar(1, 31).is_none());
        assert!(period_days_error_ar(21, 25).is_some());
        assert!(period_days_error_ar(0, 31).is_some());
        assert!(period_days_error_ar(21, 32).is_some());
    }

    #[test]
    fn period_feb_clamp_start_31() {
        // Feb 2026 has 28 days: start clamps to 28 Feb, partition
        // stays gapless (31 Jan–27 Feb, then 28 Feb–30 Mar).
        let s = Settings { month_start_day: 31, month_end_day: 30, ..Settings::default() };
        assert_eq!(period_containing(d(2026, 2, 27), &s), (d(2026, 1, 31), d(2026, 2, 27)));
        assert_eq!(period_containing(d(2026, 2, 28), &s), (d(2026, 2, 28), d(2026, 3, 30)));
        assert_eq!(period_containing(d(2026, 3, 31), &s), (d(2026, 3, 31), d(2026, 4, 29)));
        // Leap year Feb 2028: 29 days.
        assert_eq!(period_containing(d(2028, 2, 29), &s), (d(2028, 2, 29), d(2028, 3, 30)));
    }

    #[test]
    fn settlement_needs_and_bank() {
        let s = Settings::default();
        // Late 40 (in 11:10), early 30 (out 18:40 vs target 19:10).
        let mut r = day(d(2026, 12, 14), Some(hm(11, 10)), Some(hm(18, 40)));
        enrich_default(&mut r);
        assert_eq!(settlement_needs(&r, &s), (40, 30));

        let mut days = BTreeMap::new();
        days.insert(r.date, r);
        let mut settlements = BTreeMap::new();
        let mut st = DaySettlement::new(d(2026, 12, 14));
        st.morning = Instrument::Permission;
        settlements.insert(st.date, st);

        let period = period_containing(d(2026, 12, 14), &s);
        let bank = month_bank(&days, &settlements, &s, period);
        assert_eq!(bank.used, 1);
        assert_eq!(bank.covered_minutes, 40);
        assert_eq!(bank.remaining(), 1);

        let entries = settle_entries(&days, &settlements, &s, period);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].morning_pending, 0); // covered by إذن
        assert_eq!(entries[0].evening_pending, 30); // still pending
        assert!(!entries[0].fully_settled);
    }

    #[test]
    fn permission_cap_120() {
        assert_eq!(part_pending_minutes(PartState::Permission, 150), 30);
        assert_eq!(part_pending_minutes(PartState::Permission, 90), 0);
        assert_eq!(part_pending_minutes(PartState::Mission, 150), 0);
        assert_eq!(part_pending_minutes(PartState::Pending, 150), 150);
    }

    #[test]
    fn parse_and_format() {
        assert_eq!(parse_hm("07:30"), Some(450));
        assert_eq!(parse_hm("2026-12-14 11:10:05"), Some(670));
        assert_eq!(parse_hm("25:00"), None);
        assert_eq!(fmt_hm(670), "11:10");
        assert_eq!(fmt_hm12_plain(536), "08:56 ص");
        assert_eq!(fmt_hm12_plain(1076), "05:56 م");
        assert_eq!(fmt_hm12_plain(0), "12:00 ص");
        assert_eq!(fmt_hm12_plain(720), "12:00 م");
        assert!(fmt_hm12(1076).starts_with('\u{2066}'));
        assert_eq!(fmt_minutes_ar(90), "ساعة و30 دقيقة");
        assert_eq!(fmt_minutes_ar(45), "45 دقيقة");
    }

    #[test]
    fn arabic_duration_and_count_plurals() {
        // Critique 71: plurals + zero parts dropped.
        assert_eq!(fmt_minutes_ar(0), "0 دقيقة");
        assert_eq!(fmt_minutes_ar(1), "دقيقة");
        assert_eq!(fmt_minutes_ar(2), "دقيقتين");
        assert_eq!(fmt_minutes_ar(5), "5 دقائق");
        assert_eq!(fmt_minutes_ar(15), "15 دقيقة");
        assert_eq!(fmt_minutes_ar(60), "ساعة");
        assert_eq!(fmt_minutes_ar(120), "ساعتين");
        assert_eq!(fmt_minutes_ar(180), "3 ساعات");
        assert_eq!(fmt_minutes_ar(600), "10 ساعات");
        assert_eq!(fmt_minutes_ar(660), "11 ساعة");
        assert_eq!(fmt_minutes_ar(61), "ساعة ودقيقة");
        assert_eq!(fmt_minutes_ar(122), "ساعتين ودقيقتين");
        assert_eq!(fmt_minutes_ar(185), "3 ساعات و5 دقائق");
        assert_eq!(fmt_minutes_ar(-90), "-ساعة و30 دقيقة");
        // Critique 72: count helper.
        assert_eq!(fmt_days_ar(1), "يوم");
        assert_eq!(fmt_days_ar(2), "يومين");
        assert_eq!(fmt_days_ar(5), "5 أيام");
        assert_eq!(fmt_days_ar(15), "15 يوم");
        assert_eq!(fmt_requests_ar(3), "3 طلبات");
    }

    #[test]
    fn hide_salary_defaults_true() {
        assert!(Settings::default().hide_salary);
    }

    #[test]
    fn entry_only_past_is_missing_checkout_not_complete() {
        // Critique 8: دخول بس في يوم فات != مكتمل بعجز صفر.
        let s = Settings::default();
        let mut r = day(d(2026, 12, 14), Some(hm(8, 0)), None); // Monday, past
        enrich_default(&mut r);
        assert!(r.missing_checkout);
        assert!(!r.missing_checkin);
        assert!(!r.closed, "entry-only must not be closed/complete");
        assert_ne!(r.status, DayStatus::Missing);
        assert_eq!(
            punch_state(&r, &s, &BTreeSet::new(), &BTreeSet::new(), d(2026, 12, 20)),
            PunchState::MissingCheckOut
        );
        // Settlement surfaces the evening need as unknown, not settled.
        let mut days = BTreeMap::new();
        days.insert(r.date, r);
        let period = period_containing(d(2026, 12, 14), &s);
        let entries = settle_entries(&days, &BTreeMap::new(), &s, period);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].missing_checkout);
        assert!(!entries[0].fully_settled);
        let sum = month_summary(&days, period);
        assert_eq!(sum.complete_days, 0);
        assert_eq!(sum.missing_checkout_days, 1);
        assert_eq!(sum.missing_days, 0);
    }

    #[test]
    fn exit_only_is_missing_checkin_not_absence() {
        // Critique 8: خروج بس != Missing.
        let s = Settings::default();
        let mut r = day(d(2026, 12, 14), None, Some(hm(16, 0)));
        enrich_default(&mut r);
        assert!(r.missing_checkin);
        assert_ne!(r.status, DayStatus::Missing);
        assert_eq!(
            punch_state(&r, &s, &BTreeSet::new(), &BTreeSet::new(), d(2026, 12, 20)),
            PunchState::MissingCheckIn
        );
        let mut days = BTreeMap::new();
        days.insert(r.date, r);
        let period = period_containing(d(2026, 12, 14), &s);
        let entries = settle_entries(&days, &BTreeMap::new(), &s, period);
        assert_eq!(entries.len(), 1);
        assert!(entries[0].missing_checkin && !entries[0].is_missing);
        assert!(!entries[0].fully_settled);
        assert_eq!(month_summary(&days, period).missing_days, 0);
    }

    #[test]
    fn after_midnight_exit_is_sane() {
        // Critique 9: 22:00 -> 06:00 = full night, no 690/1440 blowup.
        let mut r = day(d(2026, 12, 14), Some(hm(22, 0)), Some(hm(6, 0)));
        enrich_default(&mut r);
        assert_eq!(r.worked_minutes, 480);
        assert_eq!(r.late_minutes, 0);
        assert_eq!(r.early_minutes, 0);
        assert_eq!(r.deficit_minutes, 0);
        assert_eq!(r.overtime_minutes, 0);
        assert!(r.closed && !r.after_latest_entry);
        assert_eq!(settlement_needs(&r, &Settings::default()), (0, 0));
        // Short night: 22:00 -> 04:00 = 360 worked, 120 early/deficit.
        let mut r2 = day(d(2026, 12, 15), Some(hm(22, 0)), Some(hm(4, 0)));
        enrich_default(&mut r2);
        assert_eq!((r2.worked_minutes, r2.early_minutes, r2.deficit_minutes), (360, 120, 120));
        // Day worker leaving after midnight keeps the real late:
        // 11:00 -> 01:00 = 840 worked, late 30, early 0.
        let mut r3 = day(d(2026, 12, 16), Some(hm(11, 0)), Some(hm(1, 0)));
        enrich_default(&mut r3);
        assert_eq!((r3.worked_minutes, r3.late_minutes, r3.early_minutes), (840, 30, 0));
    }

    #[test]
    fn enrich_rederives_from_raw_no_stale_values() {
        // Critique 10: poison every derived field, enrich must reset.
        let mut r = day(d(2026, 12, 14), Some(hm(8, 0)), Some(hm(16, 0)));
        r.worked_minutes = 999;
        r.late_minutes = 500;
        r.early_minutes = 400;
        r.deficit_minutes = 300;
        r.overtime_minutes = 200;
        r.closed = false;
        r.status = DayStatus::Missing;
        r.after_latest_entry = true;
        r.missing_checkin = true;
        r.missing_checkout = true;
        enrich_default(&mut r);
        assert_eq!(r.worked_minutes, 480);
        assert_eq!((r.late_minutes, r.early_minutes, r.deficit_minutes, r.overtime_minutes), (0, 0, 0, 0));
        assert!(r.closed && !r.after_latest_entry);
        assert_eq!(r.status, DayStatus::Work);
        assert!(!r.missing_checkin && !r.missing_checkout);
        // Stale holiday status dies when the holiday is removed.
        let mut h = day(d(2026, 12, 14), Some(hm(8, 0)), Some(hm(12, 0)));
        let mut holidays = BTreeSet::new();
        holidays.insert(d(2026, 12, 14));
        enrich(&mut h, &Settings::default(), &holidays, &BTreeSet::new(), d(2026, 12, 20));
        assert_eq!(h.status, DayStatus::Holiday);
        assert_eq!(h.deficit_minutes, 0);
        enrich_default(&mut h); // holiday gone
        assert_eq!(h.status, DayStatus::Work);
        assert_eq!(h.deficit_minutes, 240);
        // Stale ERP-leave classification dies with its cause.
        let mut lv = day(d(2026, 12, 15), None, None);
        let mut leaves = BTreeSet::new();
        leaves.insert(d(2026, 12, 15));
        enrich(&mut lv, &Settings::default(), &BTreeSet::new(), &leaves, d(2026, 12, 20));
        assert_eq!(lv.status, DayStatus::Leave);
        enrich_default(&mut lv);
        assert_eq!(lv.status, DayStatus::Missing);
        assert!(lv.classification_type.is_none());
    }

    #[test]
    fn holiday_weekend_classified_excluded_from_deficit_settlement() {
        // Critique 11: one attendance-required definition everywhere.
        let s = Settings::default();
        let mut holidays = BTreeSet::new();
        holidays.insert(d(2026, 12, 14)); // Monday holiday, short day
        let mut hol = day(d(2026, 12, 14), Some(hm(11, 0)), Some(hm(12, 0)));
        enrich(&mut hol, &s, &holidays, &BTreeSet::new(), d(2026, 12, 20));
        let mut we = day(d(2026, 12, 18), Some(hm(11, 0)), Some(hm(12, 0))); // Friday
        enrich_default(&mut we);
        let mut cls = day(d(2026, 12, 15), Some(hm(11, 0)), Some(hm(12, 0)));
        cls.classification_type = Some("إجازة سنوية".into());
        enrich_default(&mut cls);
        for r in [&hol, &we, &cls] {
            assert_eq!((r.late_minutes, r.early_minutes, r.deficit_minutes), (0, 0, 0), "{r:?}");
            assert_eq!(settlement_needs(r, &s), (0, 0));
        }
        let mut days = BTreeMap::new();
        for r in [hol, we, cls] {
            days.insert(r.date, r);
        }
        // Even with a permission instrument chosen, bank/settlement ignore them.
        let mut settlements = BTreeMap::new();
        for date in [d(2026, 12, 14), d(2026, 12, 15), d(2026, 12, 18)] {
            let mut st = DaySettlement::new(date);
            st.morning = Instrument::Permission;
            st.evening = Instrument::Permission;
            settlements.insert(date, st);
        }
        let period = period_containing(d(2026, 12, 14), &s);
        assert!(settle_entries(&days, &settlements, &s, period).is_empty());
        assert_eq!(month_bank(&days, &settlements, &s, period).used, 0);
        assert_eq!(month_summary(&days, period).deficit_minutes, 0);
    }

    #[test]
    fn greeting_name_never_hardcoded() {
        let mut s = Settings::default();
        assert_eq!(greeting_first_name(&s), None);
        s.portal_name = "Mona Samy".into();
        assert_eq!(greeting_first_name(&s).as_deref(), Some("Mona"));
        s.display_name = "  منى  ".into();
        assert_eq!(greeting_first_name(&s).as_deref(), Some("منى"));
    }

    #[test]
    fn home_headline_by_state() {
        let h = |st, i, o, w, we, ho, data| home_headline(st, i, o, w, 480, we, ho, data);
        assert!(h(None, false, false, 0, false, false, false).contains("زامِن"));
        assert!(h(None, false, false, 0, false, false, true).contains("لسه ما اتسجلتش"));
        assert!(h(Some(DayStatus::Work), true, false, 120, false, false, true).contains("يومك بدأ"));
        assert!(h(Some(DayStatus::Work), true, false, 470, false, false, true).contains("قربت"));
        assert!(h(Some(DayStatus::Work), true, true, 480, false, false, true).contains("اكتمل"));
        assert!(h(Some(DayStatus::Work), true, true, 300, false, false, true).contains("نقص"));
        assert!(h(None, false, false, 0, true, false, true).contains("ويك إند"));
        assert!(h(None, false, false, 0, false, true, true).contains("إجازة رسمية"));
        assert!(h(Some(DayStatus::Leave), false, false, 0, false, false, true).contains("إجازة النهارده"));
        assert!(h(Some(DayStatus::Mission), false, false, 0, false, false, true).contains("مأمورية"));
    }
}
