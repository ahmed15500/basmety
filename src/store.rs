//! Local storage (Rust) in the app files dir.
//!
//! File shapes deliberately match the Kotlin app's Store.kt
//! (days.json / settlements.json / holidays.json / diag.json in the
//! files-dir root) so installing the Rust build over the Kotlin app
//! keeps Ahmed's existing data, and a downgrade would still read it.
//! Settings/state are Rust-owned JSON files (Kotlin kept settings in
//! SharedPreferences, which Rust cannot read directly).
//! Writes are atomic (unique tmp + fsync + rename) with a `.bak`
//! copy of the previous file taken BEFORE any overwrite; a corrupt
//! file is quarantined (`<name>.corrupt-<stamp>`, never silently
//! emptied) and the `.bak` is recovered when it parses (critique 7).
//! Load problems are surfaced via `Store::take_warnings()`.

use crate::core::*;
use crate::json::{self, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Bundled official holidays (same file the Kotlin app shipped).
pub const BUNDLED_HOLIDAYS_JSON: &str = include_str!("../assets/egypt_holidays.json");

#[derive(Clone, Debug, PartialEq)]
pub struct Holiday {
    pub date: Date,
    pub name: String,
    pub note: String,
}

/// A notification deferred by quiet hours (critique 25): persisted,
/// deduped by `dedupe_key`, delivered after quiet hours end instead
/// of being swallowed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeferredNotification {
    pub id: i32,
    pub title: String,
    pub body: String,
    pub dedupe_key: String,
    /// "yyyy-MM-dd HH:mm" earliest delivery (quiet-hours end).
    pub deliver_after: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppState {
    /// Last COMPLETE sync stamp (critique 1). A partial sync never
    /// touches this — the UI label is «آخر مزامنة ناجحة».
    pub last_sync: String,        // "yyyy-MM-dd HH:mm:ss" or ""
    pub last_full_sync: String,   // same stamp, explicit name
    pub last_partial_sync: String,
    /// "complete" | "partial" | "failed" | "" (never synced)
    pub last_sync_status: String,
    pub last_sync_error: String,  // "" = last sync fine
    /// Proven-complete punch coverage [from, to] (critique 12):
    /// missing-day detection may only flag inside this range.
    pub coverage_from: String,
    pub coverage_to: String,
    /// Work start date "yyyy-MM-dd" or "" (critique 12): days before
    /// it are never flagged missing.
    pub work_start_date: String,
    pub session_hint: String,     // "alive" | "login" | "" (from portal shell)
    pub session_hint_at: String,
    pub update_checked_at: String,
    pub update_dismissed_code: i64,
    /// "available" | "latest" | "failed" | "" (critique 26) — a
    /// failed check is never recorded as «أحدث نسخة».
    pub update_last_result: String,
    pub update_last_error: String,
    pub missing_notified_on: String, // date of last missing-days notification
    pub late_notified_on: String,    // date of last late-entry notification (25)
    pub deferred_notifications: Vec<DeferredNotification>,
    pub reminder_for_date: String,   // date the checkout reminder targets
    pub reminder_epoch_ms: i64,
    /// v2.7: date ("yyyy-MM-dd") the forgotten-checkout alert last
    /// fired/was scheduled for, so it never double-fires in a day.
    pub forgotten_notified_on: String,
    /// v2.7: period-start date ("yyyy-MM-dd") the monthly-summary
    /// notification is currently scheduled for (dedupe on reschedule).
    pub monthly_summary_scheduled_for: String,
    /// v2.9: last versionCode whose «ما الجديد» screen was shown.
    pub last_seen_version_code: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiagEntry {
    pub time: String,
    pub endpoint: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Clone)]
pub struct Store {
    pub base: PathBuf,
    warnings: Arc<Mutex<Vec<String>>>,
}

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_suffix() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!(
        "{}-{}-{}",
        std::process::id(),
        TMP_COUNTER.fetch_add(1, Ordering::SeqCst),
        nanos
    )
}

#[cfg(unix)]
fn fsync_dir(dir: &std::path::Path) {
    if let Ok(f) = std::fs::File::open(dir) {
        let _ = f.sync_all();
    }
}
#[cfg(not(unix))]
fn fsync_dir(_dir: &std::path::Path) {}

impl Store {
    pub fn new(base: PathBuf) -> Store {
        Store { base, warnings: Arc::new(Mutex::new(Vec::new())) }
    }

    fn warn(&self, msg: String) {
        if let Ok(mut w) = self.warnings.lock() {
            if !w.contains(&msg) {
                w.push(msg);
            }
        }
    }

    /// Arabic load/save warnings accumulated since the last take
    /// (corrupt-file quarantine, backup recovery…). The UI must
    /// surface these — data problems are never silent (critique 7).
    pub fn take_warnings(&self) -> Vec<String> {
        self.warnings
            .lock()
            .map(|mut w| std::mem::take(&mut *w))
            .unwrap_or_default()
    }
    pub fn peek_warnings(&self) -> Vec<String> {
        self.warnings.lock().map(|w| w.clone()).unwrap_or_default()
    }

    /// On-device files dir (package-private; allowBackup=false).
    pub fn device() -> Store {
        Store::new(PathBuf::from("/data/data/com.ahmed.basmety/files"))
    }

    pub fn bridge_dir(&self) -> PathBuf {
        self.base.join("bridge")
    }

    pub(crate) fn read(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.base.join(name)).ok()
    }

    /// Move a corrupt file aside, preserving it for inspection.
    /// Returns the quarantine file name when the rename succeeded.
    pub fn quarantine_file(&self, name: &str) -> Option<String> {
        let src = self.base.join(name);
        if !src.exists() {
            return None;
        }
        let qname = format!("{name}.corrupt-{}", unique_suffix());
        match std::fs::rename(&src, self.base.join(&qname)) {
            Ok(()) => {
                fsync_dir(&self.base);
                self.warn(format!(
                    "ملف بيانات «{name}» كان تالف — اتحفظ على جنب باسم {qname} ومتمسحش"
                ));
                Some(qname)
            }
            Err(e) => {
                self.warn(format!(
                    "ملف بيانات «{name}» تالف ومقدرناش ننقله على جنب ({e}) — مش هنكتب فوقه من غير نسخة"
                ));
                None
            }
        }
    }

    /// Read + parse a JSON file with an expected top-level shape.
    /// Missing file = None (fresh install). Present but unparseable
    /// or wrong-shaped = quarantine + recover from `<name>.bak` when
    /// it parses; never silently "empty data" (critique 7).
    pub(crate) fn read_json(&self, name: &str, expect_arr: bool) -> Option<Value> {
        let shape_ok = |v: &Value| {
            if expect_arr {
                matches!(v, Value::Arr(_))
            } else {
                matches!(v, Value::Obj(_))
            }
        };
        let text = self.read(name)?;
        if let Some(v) = json::parse(&text) {
            if shape_ok(&v) {
                return Some(v);
            }
        }
        // Corrupt: preserve the original, then try the backup.
        self.quarantine_file(name);
        let bak = format!("{name}.bak");
        if let Some(btext) = self.read(&bak) {
            if let Some(v) = json::parse(&btext) {
                if shape_ok(&v) {
                    self.warn(format!(
                        "رجعنا لآخر نسخة احتياطية سليمة من «{name}» — راجع بياناتك"
                    ));
                    return Some(v);
                }
            }
        }
        self.warn(format!(
            "مفيش نسخة احتياطية سليمة من «{name}» — هنبدأ الملف ده من جديد والنسخة التالفة محفوظة"
        ));
        None
    }

    /// Atomic durable write (critique 7): back up the previous file
    /// to `<name>.bak` BEFORE overwriting (aborting the save if the
    /// backup fails), write a uniquely-named tmp, fsync it, rename,
    /// fsync the directory. No fixed tmp name, no direct-write
    /// fallback that would destroy the original on rename failure.
    pub(crate) fn write_atomic(&self, name: &str, text: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.base)?;
        let dest = self.base.join(name);
        if let Ok(existing) = std::fs::read_to_string(&dest) {
            if existing == text {
                return Ok(()); // idempotent: nothing to change or back up
            }
            // Backup before overwrite.
            let bak_tmp = self.base.join(format!("{name}.bak.tmp-{}", unique_suffix()));
            let backup = (|| -> std::io::Result<()> {
                let mut f = std::fs::File::create(&bak_tmp)?;
                f.write_all(existing.as_bytes())?;
                f.sync_all()?;
                drop(f);
                std::fs::rename(&bak_tmp, self.base.join(format!("{name}.bak")))?;
                Ok(())
            })();
            if let Err(e) = backup {
                let _ = std::fs::remove_file(&bak_tmp);
                return Err(std::io::Error::new(
                    e.kind(),
                    format!("مقدرناش ناخد نسخة احتياطية من {name} قبل الكتابة: {e}"),
                ));
            }
        }
        let tmp = self.base.join(format!("{name}.tmp-{}", unique_suffix()));
        let write = (|| -> std::io::Result<()> {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&tmp, &dest)?;
            Ok(())
        })();
        if let Err(e) = write {
            let _ = std::fs::remove_file(&tmp);
            return Err(std::io::Error::new(
                e.kind(),
                format!("مقدرناش نحفظ {name}: {e}"),
            ));
        }
        fsync_dir(&self.base);
        Ok(())
    }

    // ------------------------------------------------------------ days

    pub fn load_days(&self) -> BTreeMap<Date, DayRecord> {
        let mut map = BTreeMap::new();
        let Some(v) = self.read_json("days.json", true) else { return map };
        let Some(arr) = v.as_arr() else { return map };
        for o in arr {
            if let Some(d) = day_from_json(o) {
                map.insert(d.date, d);
            }
        }
        map
    }

    pub fn save_days(&self, days: &BTreeMap<Date, DayRecord>) -> std::io::Result<()> {
        let arr: Vec<Value> = days.values().map(day_to_json).collect();
        self.write_atomic("days.json", &Value::Arr(arr).to_string_compact())
    }

    // ------------------------------------------------------------ settlements

    pub fn load_settlements(&self) -> BTreeMap<Date, DaySettlement> {
        let mut map = BTreeMap::new();
        let Some(v) = self.read_json("settlements.json", true) else { return map };
        let Some(arr) = v.as_arr() else { return map };
        for o in arr {
            let Some(date) = Date::parse(o.str_or("date", "")) else { continue };
            map.insert(
                date,
                DaySettlement {
                    date,
                    morning: instrument_from_str(o.str_or("morning", "pending")),
                    evening: instrument_from_str(o.str_or("evening", "pending")),
                    whole_day_leave: o.bool_or("wholeDayLeave", false),
                    entered_on_system: o.bool_or("enteredOnSystem", false),
                },
            );
        }
        map
    }

    pub fn save_settlements(&self, map: &BTreeMap<Date, DaySettlement>) -> std::io::Result<()> {
        let arr: Vec<Value> = map
            .values()
            .map(|s| {
                Value::obj(vec![
                    ("date", Value::Str(s.date.to_string())),
                    ("morning", Value::Str(instrument_to_str(s.morning).to_string())),
                    ("evening", Value::Str(instrument_to_str(s.evening).to_string())),
                    ("wholeDayLeave", Value::Bool(s.whole_day_leave)),
                    ("enteredOnSystem", Value::Bool(s.entered_on_system)),
                ])
            })
            .collect();
        self.write_atomic("settlements.json", &Value::Arr(arr).to_string_compact())
    }

    // ------------------------------------------------------------ settings

    pub fn load_settings(&self) -> Settings {
        let d = Settings::default();
        let Some(v) = self.read_json("settings.json", false) else { return d };
        Settings {
            shift_start: parse_hm(v.str_or("shiftStart", "")).unwrap_or(d.shift_start),
            latest_entry: parse_hm(v.str_or("latestEntry", "")).unwrap_or(d.latest_entry),
            required_hours: (v.i64_or("requiredHours", d.required_hours as i64) as i32).clamp(1, 16),
            saturday_weekend: v.bool_or("saturdayWeekend", d.saturday_weekend),
            month_start_day: (v.i64_or("monthStartDay", 1) as u32).clamp(1, 31),
            month_end_day: (v.i64_or("monthEndDay", 31) as u32).clamp(1, 31),
            // v2.8.3: absent key (older settings) counts as set only
            // when a custom period was already stored/migrated.
            period_set: v.bool_or(
                "periodSet",
                v.i64_or("monthStartDay", 1) != 1 || v.i64_or("monthEndDay", 31) != 31,
            ),
            quiet_start: parse_hm(v.str_or("quietStart", "")).unwrap_or(d.quiet_start),
            quiet_end: parse_hm(v.str_or("quietEnd", "")).unwrap_or(d.quiet_end),
            reminder_enabled: v.bool_or("reminderEnabled", d.reminder_enabled),
            reminder_lead_min: (v.i64_or("reminderLeadMin", d.reminder_lead_min as i64) as i32).clamp(0, 120),
            auto_sync: v.bool_or("autoSync", d.auto_sync),
            open_request_days: (v.i64_or("openRequestDays", d.open_request_days as i64) as i32).clamp(1, 60),
            theme_id: match v.str_or("themeId", "purple") { t @ ("purple"|"green"|"night"|"gold"|"copper") => t.to_string(), _ => "purple".to_string() },
            hide_salary: v.bool_or("hideSalary", d.hide_salary),
            display_name: v.str_or("displayName", "").to_string(),
            portal_name: v.str_or("portalName", "").to_string(),
            // v2.7 toggles: absent in older settings.json -> defaults.
            bg_sync_enabled: v.bool_or("bgSyncEnabled", d.bg_sync_enabled),
            forgotten_alert_enabled: v.bool_or("forgottenAlertEnabled", d.forgotten_alert_enabled),
            monthly_summary_enabled: v.bool_or("monthlySummaryEnabled", d.monthly_summary_enabled),
            theme_auto: v.bool_or("themeAuto", d.theme_auto),
            app_lock_enabled: v.bool_or("appLockEnabled", d.app_lock_enabled),
        }
    }

    pub fn save_settings(&self, s: &Settings) -> std::io::Result<()> {
        let v = Value::obj(vec![
            ("shiftStart", Value::Str(fmt_hm(s.shift_start))),
            ("latestEntry", Value::Str(fmt_hm(s.latest_entry))),
            ("requiredHours", Value::Num(s.required_hours as f64)),
            ("saturdayWeekend", Value::Bool(s.saturday_weekend)),
            ("monthStartDay", Value::Num(s.month_start_day as f64)),
            ("monthEndDay", Value::Num(s.month_end_day as f64)),
            ("periodSet", Value::Bool(s.period_set)),
            ("quietStart", Value::Str(fmt_hm(s.quiet_start))),
            ("quietEnd", Value::Str(fmt_hm(s.quiet_end))),
            ("reminderEnabled", Value::Bool(s.reminder_enabled)),
            ("reminderLeadMin", Value::Num(s.reminder_lead_min as f64)),
            ("autoSync", Value::Bool(s.auto_sync)),
            ("openRequestDays", Value::Num(s.open_request_days as f64)),
            ("themeId", Value::Str(s.theme_id.clone())),
            ("hideSalary", Value::Bool(s.hide_salary)),
            ("displayName", Value::Str(s.display_name.clone())),
            ("portalName", Value::Str(s.portal_name.clone())),
            ("bgSyncEnabled", Value::Bool(s.bg_sync_enabled)),
            ("forgottenAlertEnabled", Value::Bool(s.forgotten_alert_enabled)),
            ("monthlySummaryEnabled", Value::Bool(s.monthly_summary_enabled)),
            ("themeAuto", Value::Bool(s.theme_auto)),
            ("appLockEnabled", Value::Bool(s.app_lock_enabled)),
        ]);
        self.write_atomic("settings.json", &v.to_string_compact())
    }

    /// Holiday source label lives with settings in Kotlin; keep it in state file sidecar.
    pub fn holiday_meta(&self) -> (String, String) {
        let Some(v) = self.read_json("holiday_meta.json", false) else {
            return ("قائمة مدمجة موثقة من رئاسة الجمهورية (احتياطية)".to_string(), String::new());
        };
        (
            v.str_or("source", "قائمة مدمجة موثقة من رئاسة الجمهورية (احتياطية)").to_string(),
            v.str_or("updated", "").to_string(),
        )
    }

    pub fn save_holiday_meta(&self, source: &str, updated: &str) -> std::io::Result<()> {
        let v = Value::obj(vec![
            ("source", Value::Str(source.to_string())),
            ("updated", Value::Str(updated.to_string())),
        ]);
        self.write_atomic("holiday_meta.json", &v.to_string_compact())
    }

    // ------------------------------------------------------------ state + diag

    pub fn load_state(&self) -> AppState {
        let mut st = AppState::default();
        let Some(v) = self.read_json("state.json", false) else { return st };
        st.last_sync = v.str_or("lastSync", "").to_string();
        st.last_full_sync = v.str_or("lastFullSync", "").to_string();
        st.last_partial_sync = v.str_or("lastPartialSync", "").to_string();
        st.last_sync_status = v.str_or("lastSyncStatus", "").to_string();
        st.last_sync_error = v.str_or("lastSyncError", "").to_string();
        st.coverage_from = v.str_or("coverageFrom", "").to_string();
        st.coverage_to = v.str_or("coverageTo", "").to_string();
        st.work_start_date = v.str_or("workStartDate", "").to_string();
        st.session_hint = v.str_or("sessionHint", "").to_string();
        st.session_hint_at = v.str_or("sessionHintAt", "").to_string();
        st.update_checked_at = v.str_or("updateCheckedAt", "").to_string();
        st.update_dismissed_code = v.i64_or("updateDismissedCode", 0);
        st.update_last_result = v.str_or("updateLastResult", "").to_string();
        st.update_last_error = v.str_or("updateLastError", "").to_string();
        st.missing_notified_on = v.str_or("missingNotifiedOn", "").to_string();
        st.late_notified_on = v.str_or("lateNotifiedOn", "").to_string();
        st.deferred_notifications = v
            .get("deferredNotifications")
            .and_then(|a| a.as_arr())
            .map(|arr| {
                arr.iter()
                    .map(|o| DeferredNotification {
                        id: o.i64_or("id", 0) as i32,
                        title: o.str_or("title", "").to_string(),
                        body: o.str_or("body", "").to_string(),
                        dedupe_key: o.str_or("dedupeKey", "").to_string(),
                        deliver_after: o.str_or("deliverAfter", "").to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        st.reminder_for_date = v.str_or("reminderForDate", "").to_string();
        st.reminder_epoch_ms = v.i64_or("reminderEpochMs", 0);
        st.forgotten_notified_on = v.str_or("forgottenNotifiedOn", "").to_string();
        st.monthly_summary_scheduled_for =
            v.str_or("monthlySummaryScheduledFor", "").to_string();
        st.last_seen_version_code = v.i64_or("lastSeenVersionCode", 0);
        // Legacy state: lastSync was only ever stamped on success, so
        // it is the last full sync until a status says otherwise.
        if st.last_full_sync.is_empty() && !st.last_sync.is_empty() {
            st.last_full_sync = st.last_sync.clone();
        }
        if st.last_sync.is_empty() && !st.last_full_sync.is_empty() {
            st.last_sync = st.last_full_sync.clone();
        }
        st
    }

    pub fn save_state(&self, st: &AppState) -> std::io::Result<()> {
        let v = Value::obj(vec![
            ("lastSync", Value::Str(st.last_sync.clone())),
            ("lastFullSync", Value::Str(st.last_full_sync.clone())),
            ("lastPartialSync", Value::Str(st.last_partial_sync.clone())),
            ("lastSyncStatus", Value::Str(st.last_sync_status.clone())),
            ("lastSyncError", Value::Str(st.last_sync_error.clone())),
            ("coverageFrom", Value::Str(st.coverage_from.clone())),
            ("coverageTo", Value::Str(st.coverage_to.clone())),
            ("workStartDate", Value::Str(st.work_start_date.clone())),
            ("sessionHint", Value::Str(st.session_hint.clone())),
            ("sessionHintAt", Value::Str(st.session_hint_at.clone())),
            ("updateCheckedAt", Value::Str(st.update_checked_at.clone())),
            ("updateDismissedCode", Value::Num(st.update_dismissed_code as f64)),
            ("updateLastResult", Value::Str(st.update_last_result.clone())),
            ("updateLastError", Value::Str(st.update_last_error.clone())),
            ("missingNotifiedOn", Value::Str(st.missing_notified_on.clone())),
            ("lateNotifiedOn", Value::Str(st.late_notified_on.clone())),
            (
                "deferredNotifications",
                Value::Arr(
                    st.deferred_notifications
                        .iter()
                        .map(|n| {
                            Value::obj(vec![
                                ("id", Value::Num(n.id as f64)),
                                ("title", Value::Str(n.title.clone())),
                                ("body", Value::Str(n.body.clone())),
                                ("dedupeKey", Value::Str(n.dedupe_key.clone())),
                                ("deliverAfter", Value::Str(n.deliver_after.clone())),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("reminderForDate", Value::Str(st.reminder_for_date.clone())),
            ("reminderEpochMs", Value::Num(st.reminder_epoch_ms as f64)),
            ("forgottenNotifiedOn", Value::Str(st.forgotten_notified_on.clone())),
            (
                "monthlySummaryScheduledFor",
                Value::Str(st.monthly_summary_scheduled_for.clone()),
            ),
            (
                "lastSeenVersionCode",
                Value::Num(st.last_seen_version_code as f64),
            ),
        ]);
        self.write_atomic("state.json", &v.to_string_compact())
    }

    pub fn load_diag(&self) -> Vec<DiagEntry> {
        let Some(v) = self.read_json("diag.json", true) else { return Vec::new() };
        let Some(arr) = v.as_arr() else { return Vec::new() };
        arr.iter()
            .map(|o| DiagEntry {
                time: o.str_or("time", "").to_string(),
                endpoint: o.str_or("endpoint", "").to_string(),
                ok: o.bool_or("ok", false),
                detail: o.str_or("detail", "").to_string(),
            })
            .collect()
    }

    pub fn add_diag(&self, entry: DiagEntry) {
        let mut list = self.load_diag();
        list.push(entry);
        if list.len() > 100 {
            list = list.split_off(list.len() - 100);
        }
        let arr: Vec<Value> = list
            .iter()
            .map(|e| {
                Value::obj(vec![
                    ("time", Value::Str(e.time.clone())),
                    ("endpoint", Value::Str(e.endpoint.clone())),
                    ("ok", Value::Bool(e.ok)),
                    ("detail", Value::Str(e.detail.chars().take(400).collect())),
                ])
            })
            .collect();
        let _ = self.write_atomic("diag.json", &Value::Arr(arr).to_string_compact());
    }

    // ------------------------------------------------------------ holidays

    /// Cached/imported holidays first (Kotlin holidays.json), else bundled.
    pub fn load_holidays(&self) -> Vec<Holiday> {
        if let Some(v) = self.read_json("holidays.json", true) {
            if let Some(arr) = v.as_arr() {
                let list: Vec<Holiday> = arr.iter().filter_map(holiday_from_json).collect();
                if list.len() >= 5 {
                    return list;
                }
            }
        }
        bundled_holidays()
    }

    pub fn save_holidays(&self, list: &[Holiday]) -> std::io::Result<()> {
        let arr: Vec<Value> = list
            .iter()
            .map(|h| {
                Value::obj(vec![
                    ("date", Value::Str(h.date.to_string())),
                    ("name", Value::Str(h.name.clone())),
                    ("note", Value::Str(h.note.clone())),
                ])
            })
            .collect();
        self.write_atomic("holidays.json", &Value::Arr(arr).to_string_compact())
    }

    pub fn holiday_dates(&self) -> BTreeSet<Date> {
        self.load_holidays().iter().map(|h| h.date).collect()
    }

    // ------------------------------------------------------------ requests (Phase 3)

    pub fn load_requests(&self) -> crate::requests::RequestsData {
        let Some(v) = self.read_json("requests.json", false) else {
            return crate::requests::RequestsData::default();
        };
        crate::requests::RequestsData::from_json(&v)
    }

    pub fn save_requests(
        &self,
        data: &crate::requests::RequestsData,
    ) -> std::io::Result<()> {
        self.write_atomic("requests.json", &data.to_json().to_string_compact())
    }

    // ------------------------------------------------------------ salary (Phase 4)

    pub fn load_salary(&self) -> crate::salary::SalaryData {
        let Some(v) = self.read_json("salary.json", false) else {
            return crate::salary::SalaryData::default();
        };
        crate::salary::SalaryData::from_json(&v)
    }

    pub fn save_salary(&self, data: &crate::salary::SalaryData) -> std::io::Result<()> {
        self.write_atomic("salary.json", &data.to_json().to_string_compact())
    }

    // ------------------------------------------------------------ migration (Phase 4)

    pub fn load_migration(&self) -> Option<crate::migrate::MigrationReport> {
        let v = self.read_json("migration.json", false)?;
        crate::migrate::MigrationReport::from_json(&v)
    }

    pub fn save_migration(
        &self,
        report: &crate::migrate::MigrationReport,
    ) -> std::io::Result<()> {
        self.write_atomic("migration.json", &report.to_json().to_string_compact())
    }

    // ------------------------------------------------------------ v2.9 drafts + backup

    /// Offline request drafts (JSON text owned by pro::DraftQueue).
    pub fn load_drafts_raw(&self) -> String {
        std::fs::read_to_string(self.base.join("drafts.json")).unwrap_or_default()
    }
    pub fn save_drafts_raw(&self, text: &str) -> std::io::Result<()> {
        self.write_atomic("drafts.json", text)
    }

    /// Files included in an encrypted backup. NEVER credentials:
    /// the ERP password lives in the Android Keystore (shell) and
    /// session cookies in WebView storage — neither is a file here.
    pub const BACKUP_FILES: [&'static str; 9] = [
        "days.json", "settlements.json", "settings.json", "state.json",
        "requests.json", "salary.json", "holidays.json", "drafts.json",
        "diag.json",
    ];

    /// (name, contents) for every backup file that exists.
    pub fn backup_bundle(&self) -> Vec<(String, String)> {
        Self::BACKUP_FILES
            .iter()
            .filter_map(|n| {
                std::fs::read_to_string(self.base.join(n))
                    .ok()
                    .map(|c| (n.to_string(), c))
            })
            .collect()
    }

    /// Restore a backup bundle: only whitelisted names, each must
    /// parse as JSON; written atomically (previous kept as .bak).
    pub fn restore_bundle(&self, files: &[(String, String)]) -> Result<usize, String> {
        let mut n = 0;
        for (name, content) in files {
            if !Self::BACKUP_FILES.contains(&name.as_str()) {
                continue;
            }
            if json::parse(content).is_none() {
                return Err(format!("ملف {name} في النسخة الاحتياطية مش سليم — ما استرجعناش حاجة"));
            }
        }
        for (name, content) in files {
            if !Self::BACKUP_FILES.contains(&name.as_str()) {
                continue;
            }
            self.write_atomic(name, content)
                .map_err(|e| format!("مقدرناش نكتب {name}: {e}"))?;
            n += 1;
        }
        Ok(n)
    }

    /// Directory Rust writes generated exports into (shell shares/saves
    /// them via FileProvider / Storage Access Framework).
    pub fn exports_dir(&self) -> PathBuf {
        self.base.join("exports")
    }
}

pub fn bundled_holidays() -> Vec<Holiday> {
    let Some(v) = json::parse(BUNDLED_HOLIDAYS_JSON) else { return Vec::new() };
    let Some(arr) = v.get("holidays").and_then(|h| h.as_arr()) else { return Vec::new() };
    arr.iter().filter_map(holiday_from_json).collect()
}

fn holiday_from_json(o: &Value) -> Option<Holiday> {
    Some(Holiday {
        date: Date::parse(o.str_or("date", ""))?,
        name: o.str_or("name", "").to_string(),
        note: o.str_or("note", "").to_string(),
    })
}

/// Port of Kotlin HolidayImporter.parse(): ISO dates near a known
/// holiday name in the presidency.eg page text.
pub fn parse_holiday_page(html: &str) -> Vec<Holiday> {
    if html.trim().is_empty() {
        return Vec::new();
    }
    const NAMES: [&str; 13] = [
        "عيد الميلاد", "عيد الفطر", "عيد الأضحى", "شم النسيم", "تحرير سيناء",
        "عيد العمال", "رأس السنة الهجرية", "ثورة 30 يونيو", "ثورة 23 يوليو",
        "المولد النبوي", "عيد القوات المسلحة", "عيد الشرطة", "وقفة عرفات",
    ];
    let text = strip_tags(html);
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<Holiday> = Vec::new();
    let mut i = 0;
    while i + 10 <= chars.len() {
        let window: String = chars[i..i + 10].iter().collect();
        if is_iso_date(&window) {
            if let Some(date) = Date::parse(&window) {
                let lo = i.saturating_sub(120);
                let hi = (i + 10 + 120).min(chars.len());
                let ctx: String = chars[lo..hi].iter().collect();
                if let Some(name) = NAMES.iter().find(|n| ctx.contains(**n)) {
                    let h = Holiday {
                        date,
                        name: name.to_string(),
                        note: "مستورد من presidency.eg".to_string(),
                    };
                    if !out.iter().any(|x: &Holiday| x.date == h.date && x.name == h.name) {
                        out.push(h);
                    }
                }
            }
            i += 10;
        } else {
            i += 1;
        }
    }
    out.sort_by_key(|h| h.date);
    out
}

fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && s.starts_with("202")
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

pub fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

// ------------------------------------------------------------ day (de)serialization

pub fn status_to_str(s: DayStatus) -> &'static str {
    match s {
        DayStatus::Work => "work",
        DayStatus::Holiday => "holiday",
        DayStatus::Weekend => "weekend",
        DayStatus::Leave => "leave",
        DayStatus::Mission => "mission",
        DayStatus::Missing => "missing",
        DayStatus::Classified => "classified",
    }
}

pub fn status_from_str(s: &str) -> DayStatus {
    match s {
        "holiday" => DayStatus::Holiday,
        "weekend" => DayStatus::Weekend,
        "leave" => DayStatus::Leave,
        "mission" => DayStatus::Mission,
        "missing" => DayStatus::Missing,
        "classified" => DayStatus::Classified,
        _ => DayStatus::Work,
    }
}

pub fn instrument_to_str(i: Instrument) -> &'static str {
    match i {
        Instrument::Pending => "pending",
        Instrument::Permission => "permission",
        Instrument::Mission => "mission",
    }
}

pub fn instrument_from_str(s: &str) -> Instrument {
    match s {
        "permission" => Instrument::Permission,
        "mission" => Instrument::Mission,
        _ => Instrument::Pending,
    }
}

fn opt_time(v: &Value, key: &str) -> Option<Minutes> {
    let s = v.str_or(key, "").trim();
    if s.is_empty() || s.eq_ignore_ascii_case("null") {
        None
    } else {
        parse_hm(s)
    }
}

pub fn day_from_json(o: &Value) -> Option<DayRecord> {
    let date = Date::parse(o.str_or("date", ""))?;
    let mut d = DayRecord::new(date);
    d.in_time = opt_time(o, "inTime");
    d.out_time = opt_time(o, "outTime");
    d.worked_minutes = o.i64_or("workedMinutes", 0) as i32;
    d.late_minutes = o.i64_or("lateMinutes", 0) as i32;
    d.early_minutes = o.i64_or("earlyMinutes", 0) as i32;
    d.deficit_minutes = o.i64_or("deficitMinutes", 0) as i32;
    d.overtime_minutes = o.i64_or("overtimeMinutes", 0) as i32;
    d.after_latest_entry = o.bool_or("afterLatestEntry", false);
    d.status = status_from_str(o.str_or("status", "work"));
    let cls = o.str_or("classificationType", "").trim();
    d.classification_type = if cls.is_empty() { None } else { Some(cls.to_string()) };
    let note = o.str_or("classificationNote", "").trim();
    d.classification_note = if note.is_empty() { None } else { Some(note.to_string()) };
    let perm = o.str_or("permissionUsed", "none");
    d.permission_entry = perm.split(',').any(|p| p.trim() == "entry");
    d.permission_exit = perm.split(',').any(|p| p.trim() == "exit");
    d.closed = o.bool_or("closed", false);
    d.manual_entry = o.bool_or("manualEntry", false);
    // Per-field manual provenance; legacy files only have the
    // whole-day flag, which covered whichever punches exist.
    d.manual_in = o.bool_or("manualIn", d.manual_entry && d.in_time.is_some());
    d.manual_out = o.bool_or("manualOut", d.manual_entry && d.out_time.is_some());
    d.manual_entry = d.manual_in || d.manual_out;
    d.missing_checkin = o.bool_or("missingCheckin", false);
    d.missing_checkout = o.bool_or("missingCheckout", false);
    Some(d)
}

pub fn day_to_json(d: &DayRecord) -> Value {
    let perm = match (d.permission_entry, d.permission_exit) {
        (true, true) => "entry,exit",
        (true, false) => "entry",
        (false, true) => "exit",
        (false, false) => "none",
    };
    let time_str = |t: Option<Minutes>| match t {
        Some(m) => Value::Str(format!("{} {}:00", d.date, fmt_hm(m))),
        None => Value::Str(String::new()),
    };
    Value::obj(vec![
        ("date", Value::Str(d.date.to_string())),
        ("inTime", time_str(d.in_time)),
        ("outTime", time_str(d.out_time)),
        ("workedMinutes", Value::Num(d.worked_minutes as f64)),
        ("lateMinutes", Value::Num(d.late_minutes as f64)),
        ("earlyMinutes", Value::Num(d.early_minutes as f64)),
        ("deficitMinutes", Value::Num(d.deficit_minutes as f64)),
        ("overtimeMinutes", Value::Num(d.overtime_minutes as f64)),
        ("afterLatestEntry", Value::Bool(d.after_latest_entry)),
        ("status", Value::Str(status_to_str(d.status).to_string())),
        ("classificationType", Value::Str(d.classification_type.clone().unwrap_or_default())),
        ("classificationNote", Value::Str(d.classification_note.clone().unwrap_or_default())),
        ("permissionUsed", Value::Str(perm.to_string())),
        ("permissionMinutes", Value::Num(0.0)),
        ("closed", Value::Bool(d.closed)),
        ("manualEntry", Value::Bool(d.manual_entry || d.manual_in || d.manual_out)),
        // Legacy whole-day manual flag covers existing punches even
        // before enrich() normalizes the per-field flags.
        ("manualIn", Value::Bool(d.manual_in || (!d.manual_in && !d.manual_out && d.manual_entry && d.in_time.is_some()))),
        ("manualOut", Value::Bool(d.manual_out || (!d.manual_in && !d.manual_out && d.manual_entry && d.out_time.is_some()))),
        ("missingCheckin", Value::Bool(d.missing_checkin)),
        ("missingCheckout", Value::Bool(d.missing_checkout)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(tag: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("basmety-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Store::new(dir)
    }

    #[test]
    fn days_roundtrip_kotlin_shape() {
        let store = temp_store("days");
        let date = Date::new(2026, 11, 16).unwrap();
        let mut r = DayRecord::new(date);
        r.in_time = parse_hm("09:01");
        r.out_time = parse_hm("17:03");
        r.manual_entry = true;
        r.permission_entry = true;
        r.classification_type = Some("مأمورية".to_string());
        r.classification_note = Some("معهد الحوكمة".to_string());
        let mut days = BTreeMap::new();
        days.insert(date, r);
        store.save_days(&days).unwrap();
        // Raw file must carry the Kotlin field names.
        let raw = std::fs::read_to_string(store.base.join("days.json")).unwrap();
        for key in ["\"inTime\"", "\"manualEntry\"", "\"permissionUsed\":\"entry\"", "\"classificationNote\""] {
            assert!(raw.contains(key), "missing {key} in {raw}");
        }
        let back = store.load_days();
        let d = &back[&date];
        assert_eq!(d.in_time, parse_hm("09:01"));
        assert_eq!(d.out_time, parse_hm("17:03"));
        assert!(d.manual_entry && d.permission_entry && !d.permission_exit);
        assert_eq!(d.classification_note.as_deref(), Some("معهد الحوكمة"));
    }

    #[test]
    fn loads_kotlin_written_days() {
        // Exactly what Kotlin Store.saveDays writes (full datetimes).
        let store = temp_store("kotlin");
        std::fs::write(
            store.base.join("days.json"),
            r#"[{"date":"2026-11-16","inTime":"2026-11-16 09:01:36","outTime":"2026-11-16 17:03:41","workedMinutes":482,"lateMinutes":0,"earlyMinutes":0,"deficitMinutes":0,"overtimeMinutes":2,"afterLatestEntry":false,"status":"work","classificationType":"","classificationNote":"","permissionUsed":"none","permissionMinutes":0,"closed":true,"manualEntry":false}]"#,
        )
        .unwrap();
        let days = store.load_days();
        assert_eq!(days.len(), 1);
        let d = days.values().next().unwrap();
        assert_eq!(d.in_time, parse_hm("09:01"));
        assert_eq!(d.worked_minutes, 482);
    }

    #[test]
    fn settings_and_state_roundtrip_with_defaults() {
        let store = temp_store("settings");
        // No file -> defaults (07:30 / 10:30 / period 1-31).
        let d = store.load_settings();
        assert_eq!(d.shift_start, 450);
        assert_eq!(d.latest_entry, 630);
        assert_eq!((d.month_start_day, d.month_end_day), (1, 31));
        let mut s = d.clone();
        s.month_start_day = 26;
        s.month_end_day = 25;
        s.quiet_start = parse_hm("22:30").unwrap();
        s.reminder_lead_min = 15;
        s.auto_sync = false;
        store.save_settings(&s).unwrap();
        assert_eq!(store.load_settings(), s);

        let mut st = AppState::default();
        st.last_sync = "2026-12-20 21:00:00".to_string();
        st.last_full_sync = st.last_sync.clone();
        st.update_dismissed_code = 19;
        store.save_state(&st).unwrap();
        assert_eq!(store.load_state(), st);
    }

    #[test]
    fn v27_settings_and_state_migration_defaults() {
        let store = temp_store("v27");
        // Pre-v2.7 files: no v2.7 keys at all -> sensible defaults.
        std::fs::write(
            store.base.join("settings.json"),
            r#"{"shiftStart":"07:30","themeId":"green"}"#,
        )
        .unwrap();
        std::fs::write(store.base.join("state.json"), r#"{"lastSync":"2026-12-20 21:00:00"}"#)
            .unwrap();
        let s = store.load_settings();
        assert!(s.bg_sync_enabled && s.forgotten_alert_enabled);
        assert!(!s.monthly_summary_enabled && s.theme_auto);
        assert!(!s.app_lock_enabled);
        let st = store.load_state();
        assert_eq!(st.forgotten_notified_on, "");
        assert_eq!(st.monthly_summary_scheduled_for, "");

        // Roundtrip with non-default values + camelCase keys on disk.
        let mut s2 = s.clone();
        s2.bg_sync_enabled = false;
        s2.forgotten_alert_enabled = false;
        s2.monthly_summary_enabled = false;
        s2.theme_auto = false;
        s2.app_lock_enabled = true;
        store.save_settings(&s2).unwrap();
        assert_eq!(store.load_settings(), s2);
        let raw = std::fs::read_to_string(store.base.join("settings.json")).unwrap();
        for key in [
            "bgSyncEnabled",
            "forgottenAlertEnabled",
            "monthlySummaryEnabled",
            "themeAuto",
            "appLockEnabled",
        ] {
            assert!(raw.contains(key), "missing {key} in {raw}");
        }
        let mut st2 = st.clone();
        st2.forgotten_notified_on = "2026-12-21".into();
        st2.monthly_summary_scheduled_for = "2027-01-01".into();
        store.save_state(&st2).unwrap();
        assert_eq!(store.load_state(), st2);
        let raw = std::fs::read_to_string(store.base.join("state.json")).unwrap();
        assert!(raw.contains("forgottenNotifiedOn"), "{raw}");
        assert!(raw.contains("monthlySummaryScheduledFor"), "{raw}");
    }

    #[test]
    fn settlements_roundtrip() {
        let store = temp_store("settlements");
        let date = Date::new(2026, 12, 14).unwrap();
        let mut map = BTreeMap::new();
        map.insert(
            date,
            DaySettlement {
                date,
                morning: Instrument::Permission,
                evening: Instrument::Mission,
                whole_day_leave: false,
                entered_on_system: true,
            },
        );
        store.save_settlements(&map).unwrap();
        assert_eq!(store.load_settlements(), map);
    }

    #[test]
    fn bundled_holidays_load() {
        let list = bundled_holidays();
        assert!(list.len() >= 20, "bundled holidays: {}", list.len());
        assert!(list.iter().any(|h| h.date == Date::new(2026, 1, 7).unwrap()));
        let store = temp_store("holidays");
        assert_eq!(store.load_holidays().len(), list.len()); // fallback
    }

    #[test]
    fn holiday_page_parse_port() {
        let html = "<html><body><p>عيد الميلاد المجيد 2026-01-07</p>\
                    <p>عيد الفطر المبارك 2026-03-20 و 2026-03-21</p>\
                    <p>شم النسيم 2026-04-13</p><p>عيد العمال 2026-05-07</p>\
                    <p>كلام كتير مالوش علاقة بالإجازات كلام كتير مالوش علاقة بالإجازات كلام كتير مالوش علاقة بالإجازات كلام كتير مالوش علاقة بالإجازات كلام كتير مالوش علاقة بالإجازات كلام كتير مالوش علاقة بالإجازات 2026-09-09</p></body></html>";
        let list = parse_holiday_page(html);
        assert_eq!(list.len(), 5);
        assert_eq!(list[0].name, "عيد الميلاد");
        assert!(parse_holiday_page("").is_empty());
        assert!(parse_holiday_page("<p>مفيش تواريخ</p>").is_empty());
    }

    #[test]
    fn corrupt_files_do_not_panic() {
        let store = temp_store("corrupt");
        std::fs::write(store.base.join("days.json"), "{oops").unwrap();
        std::fs::write(store.base.join("settings.json"), "[]").unwrap();
        assert!(store.load_days().is_empty());
        assert_eq!(store.load_settings().shift_start, 450);
    }

    #[test]
    fn corrupt_file_quarantined_not_overwritten() {
        // Critique 7: JSON بايظ != بيانات فارغة تتكتب فوق الأصل.
        let store = temp_store("quarantine");
        std::fs::write(store.base.join("days.json"), "{oops-original").unwrap();
        assert!(store.load_days().is_empty());
        // Original preserved under a quarantine name, warning surfaced.
        let names: Vec<String> = std::fs::read_dir(&store.base)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().to_string()))
            .collect();
        let q = names.iter().find(|n| n.starts_with("days.json.corrupt-")).expect("quarantine file");
        assert_eq!(
            std::fs::read_to_string(store.base.join(q)).unwrap(),
            "{oops-original"
        );
        assert!(!store.base.join("days.json").exists(), "corrupt original moved aside");
        assert!(store.take_warnings().iter().any(|w| w.contains("تالف")));
        // A later save creates a fresh file; quarantine survives it.
        store.save_days(&BTreeMap::new()).unwrap();
        assert!(store.base.join(q).exists());
    }

    #[test]
    fn corrupt_main_recovers_from_backup() {
        let store = temp_store("recover");
        let date = Date::new(2026, 12, 14).unwrap();
        let mut days = BTreeMap::new();
        let mut r = DayRecord::new(date);
        r.in_time = parse_hm("08:00");
        days.insert(date, r);
        store.save_days(&days).unwrap();
        // Second save backs up the first version to days.json.bak.
        let mut days2 = days.clone();
        days2.get_mut(&date).unwrap().out_time = parse_hm("16:00");
        store.save_days(&days2).unwrap();
        assert!(store.base.join("days.json.bak").exists());
        // Corrupt the main file: load must recover the backup, not empty.
        std::fs::write(store.base.join("days.json"), "not json at all").unwrap();
        let back = store.load_days();
        assert_eq!(back.len(), 1);
        assert_eq!(back[&date].in_time, parse_hm("08:00"));
        assert!(store.take_warnings().iter().any(|w| w.contains("احتياطية")));
    }

    #[test]
    fn backup_failure_aborts_save_and_keeps_original() {
        // Save-failure surfacing: if the pre-overwrite backup cannot
        // be taken, the save fails and the original is untouched.
        let store = temp_store("bakfail");
        std::fs::write(store.base.join("days.json"), "[]").unwrap();
        // Block the backup target with a directory.
        std::fs::create_dir(store.base.join("days.json.bak")).unwrap();
        let mut days = BTreeMap::new();
        days.insert(Date::new(2026, 12, 14).unwrap(), DayRecord::new(Date::new(2026, 12, 14).unwrap()));
        let err = store.save_days(&days).expect_err("save must fail when backup fails");
        assert!(err.to_string().contains("نسخة احتياطية"), "{err}");
        assert_eq!(std::fs::read_to_string(store.base.join("days.json")).unwrap(), "[]");
        // No fixed-name tmp left behind.
        assert!(!store.base.join("days.json.tmp").exists());
    }

    #[test]
    fn unique_tmp_and_state_roundtrip_new_fields() {
        let store = temp_store("state2");
        let mut st = AppState::default();
        st.last_sync = "2026-12-20 21:00:00".into();
        st.last_full_sync = st.last_sync.clone();
        st.last_sync_status = "partial".into();
        st.coverage_from = "2026-11-16".into();
        st.coverage_to = "2026-12-19".into();
        st.work_start_date = "2026-11-01".into();
        st.deferred_notifications.push(DeferredNotification {
            id: 9100,
            title: "t".into(),
            body: "b".into(),
            dedupe_key: "missing-2026-12-20".into(),
            deliver_after: "2026-12-21 06:00".into(),
        });
        store.save_state(&st).unwrap();
        store.save_state(&st).unwrap(); // idempotent, no churn
        assert_eq!(store.load_state(), st);
        let leftovers: Vec<String> = std::fs::read_dir(&store.base)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().to_string()))
            .filter(|n| n.contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "tmp leftovers: {leftovers:?}");
    }
}
