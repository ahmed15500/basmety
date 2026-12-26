//! Phase 3 — Requests (الطلبات): مأمورية / إجازة / إذن راحة.
//!
//! Form facts verified live on erp.hu.edu.eg 2026-12-18 (see
//! ~/memory/topics/basmety.md and erp-bridge v3):
//! - مأمورية عمل: /hri/en/business_trip_application — type ONLY
//!   «مأمورية عمل», Attendance State بصمة دخول/بصمة خروج/يوم (يوم switches
//!   duration Hours→Days), date (readonly picker, YYYY-MM-DD), duration,
//!   location textarea, attachment optional. List: business_trip_mylist,
//!   status «فتح» = Open.
//! - إجازة: /hri/en/leave_application — Leave Type (Annual Leave 15 /
//!   Compensatory / Emergency 6 / Sick 100% / Without Pay), single readonly
//!   range «Date From/To» (same day = one date, range =
//!   "YYYY-MM-DD to YYYY-MM-DD"), Reason, balance cards. List: leave_mylist.
//! - إذن راحة: /hri/en/time_off_application — type ONLY «إذن راحة»,
//!   Attendance Type بصمة دخول/بصمة خروج, Date, Reason, NO time fields
//!   (2/month × 2h on the punch). Balance Total/Available.
//!   List: time_off_mylist.
//!
//! Safety model (submit): inspect+fill+read-back in the portal WebView
//! (assets/requests_bridge.js, erp-bridge v3 logic) → Arabic review screen
//! with the exact read-back values → submit ONLY after Ahmed's explicit
//! in-app confirmation tap → re-fill + read-back must still match the
//! reviewed values before Apply is clicked exactly once → navigate to
//! mylist and read-back verify. `SubmitGuard` enforces one-time submit;
//! an unknown outcome can never auto-retry.

use crate::core::Date;
use crate::erp::normalize_digits;
use crate::json::{self, Value};
use std::collections::BTreeMap;

pub const ERP_BASE: &str = "https://erp.hu.edu.eg";

// ------------------------------------------------------------------ kinds

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RequestKind {
    BusinessTrip,
    Leave,
    TimeOff,
}

impl RequestKind {
    pub fn id(self) -> &'static str {
        match self {
            RequestKind::BusinessTrip => "businessTrip",
            RequestKind::Leave => "leave",
            RequestKind::TimeOff => "timeOff",
        }
    }
    pub fn from_id(s: &str) -> Option<RequestKind> {
        match s {
            "businessTrip" => Some(RequestKind::BusinessTrip),
            "leave" => Some(RequestKind::Leave),
            "timeOff" => Some(RequestKind::TimeOff),
            _ => None,
        }
    }
    pub fn label_ar(self) -> &'static str {
        match self {
            RequestKind::BusinessTrip => "مأمورية",
            RequestKind::Leave => "إجازة",
            RequestKind::TimeOff => "إذن راحة",
        }
    }
    pub fn form_path(self) -> &'static str {
        match self {
            RequestKind::BusinessTrip => "/hri/en/business_trip_application",
            RequestKind::Leave => "/hri/en/leave_application",
            RequestKind::TimeOff => "/hri/en/time_off_application",
        }
    }
    pub fn list_path(self) -> &'static str {
        match self {
            RequestKind::BusinessTrip => "/hri/en/business_trip_mylist",
            RequestKind::Leave => "/hri/en/leave_mylist",
            RequestKind::TimeOff => "/hri/en/time_off_mylist",
        }
    }
    pub fn form_url(self) -> String {
        format!("{ERP_BASE}{}", self.form_path())
    }
    pub fn list_url(self) -> String {
        format!("{ERP_BASE}{}", self.list_path())
    }
    pub fn all() -> [RequestKind; 3] {
        [
            RequestKind::BusinessTrip,
            RequestKind::Leave,
            RequestKind::TimeOff,
        ]
    }
}

/// (portal value, Arabic label) — verified live 2026-12-18.
pub const LEAVE_TYPES: [(&str, &str); 5] = [
    ("Annual Leave 15", "إجازة سنوية"),
    ("Emergency Leave 6", "إجازة عارضة"),
    ("Compensatory Leave", "إجازة تعويضية"),
    ("Sick Leave 100%", "إجازة مرضية"),
    ("Leave Without Pay", "إجازة بدون مرتب"),
];

pub fn leave_type_ar(portal: &str) -> String {
    for (en, ar) in LEAVE_TYPES {
        if en == portal {
            return ar.to_string();
        }
    }
    portal.to_string()
}

pub const ATTENDANCE_BT: [&str; 3] = ["بصمة دخول", "بصمة خروج", "يوم"];
pub const ATTENDANCE_TO: [&str; 2] = ["بصمة دخول", "بصمة خروج"];

// ------------------------------------------------------------------ draft

#[derive(Clone, Debug, PartialEq)]
pub struct RequestDraft {
    pub kind: RequestKind,
    /// Portal type text: «مأمورية عمل» / leave EN type / «إذن راحة».
    pub type_text: String,
    /// بصمة دخول / بصمة خروج / يوم (empty for leave).
    pub attendance: String,
    pub date: String, // YYYY-MM-DD (leave: from)
    pub date_to: String, // leave only; "" = same day
    pub duration: String, // business trip only, as typed ("1", "2.5")
    pub location: String, // business trip
    pub reason: String,   // leave / time off
}

impl RequestDraft {
    pub fn new(kind: RequestKind, today: Date) -> RequestDraft {
        RequestDraft {
            kind,
            type_text: match kind {
                RequestKind::BusinessTrip => "مأمورية عمل".to_string(),
                RequestKind::Leave => "Annual Leave 15".to_string(),
                RequestKind::TimeOff => "إذن راحة".to_string(),
            },
            attendance: match kind {
                RequestKind::BusinessTrip => "يوم".to_string(),
                RequestKind::Leave => String::new(),
                RequestKind::TimeOff => "بصمة دخول".to_string(),
            },
            date: today.to_string(),
            date_to: String::new(),
            duration: if kind == RequestKind::BusinessTrip {
                "1".to_string()
            } else {
                String::new()
            },
            location: String::new(),
            reason: String::new(),
        }
    }

    pub fn date_parsed(&self) -> Option<Date> {
        parse_iso_strict(&self.date)
    }
    pub fn date_to_parsed(&self) -> Option<Date> {
        if self.date_to.trim().is_empty() {
            self.date_parsed()
        } else {
            parse_iso_strict(&self.date_to)
        }
    }
    /// Inclusive leave span in days (1 = single day).
    pub fn leave_days(&self) -> Option<i64> {
        let (a, b) = (self.date_parsed()?, self.date_to_parsed()?);
        Some(b.to_epoch_days() - a.to_epoch_days() + 1)
    }
    /// JS bridge payload (erp-bridge v3 field names).
    pub fn payload(&self) -> Value {
        match self.kind {
            RequestKind::BusinessTrip => Value::obj(vec![
                ("type", Value::Str(self.type_text.clone())),
                ("attendance", Value::Str(self.attendance.clone())),
                ("date", Value::Str(self.date.clone())),
                (
                    "duration",
                    Value::Num(self.duration.trim().parse::<f64>().unwrap_or(0.0)),
                ),
                ("location", Value::Str(self.location.trim().to_string())),
            ]),
            RequestKind::Leave => Value::obj(vec![
                ("type", Value::Str(self.type_text.clone())),
                ("dateFrom", Value::Str(self.date.clone())),
                (
                    "dateTo",
                    Value::Str(if self.date_to.trim().is_empty() {
                        self.date.clone()
                    } else {
                        self.date_to.clone()
                    }),
                ),
                ("reason", Value::Str(self.reason.trim().to_string())),
            ]),
            RequestKind::TimeOff => Value::obj(vec![
                ("type", Value::Str(self.type_text.clone())),
                ("attendance", Value::Str(self.attendance.clone())),
                ("date", Value::Str(self.date.clone())),
                ("reason", Value::Str(self.reason.trim().to_string())),
            ]),
        }
    }
    /// Arabic (label, value) lines for the review screen — exact values.
    pub fn review_lines(&self) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = vec![(
            "نوع الطلب".to_string(),
            self.kind.label_ar().to_string(),
        )];
        match self.kind {
            RequestKind::BusinessTrip => {
                v.push(("نوع المأمورية".into(), self.type_text.clone()));
                v.push(("حالة الحضور".into(), self.attendance.clone()));
                v.push(("التاريخ".into(), self.date.clone()));
                let unit = if self.attendance == "يوم" { "يوم" } else { "ساعة" };
                v.push(("المدة".into(), format!("{} {unit}", self.duration.trim())));
                v.push(("المكان".into(), self.location.trim().to_string()));
            }
            RequestKind::Leave => {
                v.push((
                    "نوع الإجازة".into(),
                    format!("{} ({})", leave_type_ar(&self.type_text), self.type_text),
                ));
                let to = if self.date_to.trim().is_empty() {
                    self.date.clone()
                } else {
                    self.date_to.clone()
                };
                if to == self.date {
                    v.push(("التاريخ".into(), self.date.clone()));
                } else {
                    v.push(("من".into(), self.date.clone()));
                    v.push(("إلى".into(), to));
                }
                if let Some(days) = self.leave_days() {
                    v.push(("عدد الأيام".into(), format!("{days}")));
                }
                if !self.reason.trim().is_empty() {
                    v.push(("السبب".into(), self.reason.trim().to_string()));
                }
            }
            RequestKind::TimeOff => {
                v.push(("نوع الإذن".into(), self.type_text.clone()));
                v.push(("على بصمة".into(), self.attendance.clone()));
                v.push(("التاريخ".into(), self.date.clone()));
                v.push(("المدة".into(), "ساعتين على البصمة".into()));
                if !self.reason.trim().is_empty() {
                    v.push(("السبب".into(), self.reason.trim().to_string()));
                }
            }
        }
        v
    }
    pub fn summary_ar(&self) -> String {
        match self.kind {
            RequestKind::BusinessTrip => format!(
                "مأمورية عمل — {} — {} — {} — {}",
                self.attendance,
                self.date,
                self.duration.trim(),
                self.location.trim()
            ),
            RequestKind::Leave => {
                let to = if self.date_to.trim().is_empty() {
                    self.date.clone()
                } else {
                    self.date_to.clone()
                };
                if to == self.date {
                    format!("{} — {}", leave_type_ar(&self.type_text), self.date)
                } else {
                    format!("{} — {} إلى {}", leave_type_ar(&self.type_text), self.date, to)
                }
            }
            RequestKind::TimeOff => {
                format!("إذن راحة — {} — {}", self.attendance, self.date)
            }
        }
    }
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("kind", Value::Str(self.kind.id().to_string())),
            ("type", Value::Str(self.type_text.clone())),
            ("attendance", Value::Str(self.attendance.clone())),
            ("date", Value::Str(self.date.clone())),
            ("dateTo", Value::Str(self.date_to.clone())),
            ("duration", Value::Str(self.duration.clone())),
            ("location", Value::Str(self.location.clone())),
            ("reason", Value::Str(self.reason.clone())),
        ])
    }
    pub fn from_json(v: &Value) -> Option<RequestDraft> {
        Some(RequestDraft {
            kind: RequestKind::from_id(v.str_or("kind", ""))?,
            type_text: v.str_or("type", "").to_string(),
            attendance: v.str_or("attendance", "").to_string(),
            date: v.str_or("date", "").to_string(),
            date_to: v.str_or("dateTo", "").to_string(),
            duration: v.str_or("duration", "").to_string(),
            location: v.str_or("location", "").to_string(),
            reason: v.str_or("reason", "").to_string(),
        })
    }
}

/// Strict YYYY-MM-DD with a real calendar date (2026-02-30 is invalid).
pub fn parse_iso_strict(s: &str) -> Option<Date> {
    let s = normalize_digits(s.trim());
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    if !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    Date::parse(&s)
}

// ------------------------------------------------------------------ balances

#[derive(Clone, Debug, PartialEq)]
pub struct Balance {
    pub name: String, // portal name: "Annual Leave 15" / "إذن راحة" / …
    pub available: i64,
    pub total: i64,
    pub pending: i64,
    pub approved: i64, // time-off card only; -1 = unknown
}

impl Balance {
    pub fn label_ar(&self) -> String {
        if self.name == "إذن راحة" {
            "أذونات الشهر".to_string()
        } else {
            leave_type_ar(&self.name)
        }
    }
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("name", Value::Str(self.name.clone())),
            ("available", Value::Num(self.available as f64)),
            ("total", Value::Num(self.total as f64)),
            ("pending", Value::Num(self.pending as f64)),
            ("approved", Value::Num(self.approved as f64)),
        ])
    }
    pub fn from_json(v: &Value) -> Option<Balance> {
        let name = v.str_or("name", "").trim().to_string();
        if name.is_empty() {
            return None;
        }
        Some(Balance {
            name,
            available: v.i64_or("available", 0),
            total: v.i64_or("total", 0),
            pending: v.i64_or("pending", 0),
            approved: v.i64_or("approved", -1),
        })
    }
}

/// Balances object as the JS bridge returns it:
/// {"Annual Leave 15":{available,total,pending}, "إذن راحة":{total,pending,approved,available}}
pub fn parse_balances_value(v: &Value) -> Vec<Balance> {
    let mut out = Vec::new();
    if let Value::Obj(map) = v {
        for (name, b) in map {
            out.push(Balance {
                name: name.clone(),
                available: b.i64_or("available", 0),
                total: b.i64_or("total", 0),
                pending: b.i64_or("pending", 0),
                approved: b.i64_or("approved", -1),
            });
        }
    }
    sort_balances(&mut out);
    out
}

pub fn sort_balances(list: &mut Vec<Balance>) {
    let rank = |name: &str| -> usize {
        if name == "إذن راحة" {
            return 0;
        }
        LEAVE_TYPES
            .iter()
            .position(|(en, _)| *en == name)
            .map(|i| i + 1)
            .unwrap_or(99)
    };
    list.sort_by_key(|b| rank(&b.name));
}

/// Parse balance cards from page text (same patterns as the JS bridge):
/// "Annual Leave 15 — 8 Available / 15 Total, 0 Pending" and
/// "إذن راحة — Total 2, Pending 0, Approved 0, Available 2".
pub fn parse_balances_text(text: &str) -> Vec<Balance> {
    let text = normalize_digits(text);
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = Vec::new();
    for (en, _) in LEAVE_TYPES {
        if let Some(pos) = flat.find(en) {
            // Card shape: "Annual Leave 15 — 8 Available / 15 Total, 0 Pending"
            // (numbers precede their keywords) — take the integer sequence
            // in the segment right after the type name: available,total,pending.
            let tail: String = flat[pos + en.len()..].chars().take(90).collect();
            if tail.contains("Available") {
                let nums = ints_in(&tail);
                if nums.len() >= 2 {
                    out.push(Balance {
                        name: en.to_string(),
                        available: nums[0],
                        total: nums[1],
                        pending: nums.get(2).copied().unwrap_or(0),
                        approved: -1,
                    });
                }
            }
        }
    }
    if let Some(pos) = flat.find("إذن راحة") {
        let tail: String = flat[pos..].chars().take(120).collect();
        // Card shape: "إذن راحة — Total 2, Pending 0, Approved 0, Available 2"
        // (numbers follow their keywords) — keyword lookup is exact here.
        if tail.contains("Total") && tail.contains("Available") {
            let nums = numbers_after_keywords(&tail, &["Total", "Pending", "Approved", "Available"]);
            if let (Some(tot), Some(av)) = (nums[0], nums[3]) {
                out.push(Balance {
                    name: "إذن راحة".to_string(),
                    available: av,
                    total: tot,
                    pending: nums[1].unwrap_or(0),
                    approved: nums[2].unwrap_or(-1),
                });
            }
        }
    }
    sort_balances(&mut out);
    out
}

fn ints_in(s: &str) -> Vec<i64> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            if let Ok(n) = cur.parse() {
                out.push(n);
            }
            cur.clear();
        }
    }
    if let Ok(n) = cur.parse() {
        out.push(n);
    }
    out
}

/// First integer following each keyword ("Total 2, Pending 0, …").
fn numbers_after_keywords(text: &str, keywords: &[&str]) -> Vec<Option<i64>> {
    keywords
        .iter()
        .map(|kw| {
            let pos = text.find(kw)?;
            let after: String = text[pos + kw.len()..].chars().take(12).collect();
            first_int(&after)
        })
        .collect()
}

fn first_int(s: &str) -> Option<i64> {
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            break;
        }
    }
    cur.parse().ok()
}

pub fn balance_for<'a>(balances: &'a [Balance], name: &str) -> Option<&'a Balance> {
    balances.iter().find(|b| b.name == name)
}

// ------------------------------------------------------------------ validation

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Validation {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl Validation {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Mirror the portal rules locally so Ahmed sees problems before the
/// portal trip. Zero known balance = blocker error; unknown balance is
/// NOT invented — the prepare step re-checks against the live page.
pub fn validate_draft(
    draft: &RequestDraft,
    balances: &[Balance],
    existing: &[MyRequest],
    today: Date,
) -> Validation {
    let mut v = Validation::default();
    let date = draft.date_parsed();
    if date.is_none() {
        v.errors.push("التاريخ مش صحيح (مثال 2026-12-21).".into());
    }
    if let Some(d) = date {
        let delta = d.to_epoch_days() - today.to_epoch_days();
        if delta < -366 || delta > 366 {
            v.warnings
                .push("التاريخ بعيد أوي عن النهاردة — اتأكد إنه صح".into());
        }
    }
    match draft.kind {
        RequestKind::BusinessTrip => {
            if draft.type_text != "مأمورية عمل" {
                v.errors.push("نوع المأمورية الوحيد في البوابة هو «مأمورية عمل»".into());
            }
            if !ATTENDANCE_BT.contains(&draft.attendance.as_str()) {
                v.errors
                    .push("حالة الحضور لازم تكون بصمة دخول أو بصمة خروج أو يوم".into());
            }
            match draft.duration.trim().parse::<f64>() {
                Ok(n) if n > 0.0 && n <= 366.0 => {
                    if draft.attendance == "يوم" && n > 31.0 {
                        v.warnings.push("المدة بالأيام كبيرة — اتأكد منها".into());
                    }
                    if draft.attendance != "يوم" && n > 24.0 {
                        v.warnings.push("المدة بالساعات أكبر من يوم — اتأكد منها".into());
                    }
                }
                _ => v.errors.push("المدة لازم تكون رقم أكبر من صفر".into()),
            }
            if draft.location.trim().is_empty() {
                v.errors.push("المكان مطلوب للمأمورية.".into());
            }
        }
        RequestKind::Leave => {
            if !LEAVE_TYPES.iter().any(|(en, _)| *en == draft.type_text) {
                v.errors.push("نوع الإجازة مش من الأنواع اللي في البوابة".into());
            }
            if !draft.date_to.trim().is_empty() && draft.date_to_parsed().is_none() {
                v.errors.push("تاريخ نهاية الإجازة مش صحيح — YYYY-MM-DD".into());
            }
            if let (Some(a), Some(b)) = (date, draft.date_to_parsed()) {
                if b < a {
                    v.errors.push("نهاية الإجازة قبل بدايتها".into());
                }
            }
            if let Some(b) = balance_for(balances, &draft.type_text) {
                if b.available <= 0 && draft.type_text != "Leave Without Pay" {
                    v.errors.push(format!(
                        "رصيد {} الظاهر صفر (متاح {} من {}) — البوابة هترفضه",
                        b.label_ar(),
                        b.available,
                        b.total
                    ));
                } else if let Some(days) = draft.leave_days() {
                    if days > b.available && draft.type_text != "Leave Without Pay" {
                        v.warnings.push(format!(
                            "طلبت {days} يوم والمتاح الظاهر {} بس — البوابة ممكن ترفض",
                            b.available
                        ));
                    }
                }
            }
        }
        RequestKind::TimeOff => {
            if draft.type_text != "إذن راحة" {
                v.errors.push("نوع الإذن الوحيد في البوابة هو «إذن راحة»".into());
            }
            if !ATTENDANCE_TO.contains(&draft.attendance.as_str()) {
                v.errors.push(
                    "الإذن على بصمة دخول أو خروج بس."
                        .into(),
                );
            }
            if let Some(b) = balance_for(balances, "إذن راحة") {
                if b.available <= 0 {
                    v.errors.push(format!(
                        "رصيد الأذونات الظاهر صفر (الحد إذنان في الشهر) — المتاح {} من {}",
                        b.available, b.total
                    ));
                }
            }
            // Monthly-limit warning from local synced data.
            if let Some(d) = date {
                let used = existing
                    .iter()
                    .filter(|r| {
                        r.kind == RequestKind::TimeOff
                            && !is_cancelled_status(&r.status)
                            && !is_rejected_status(&r.status)
                            && r.date
                                .map(|rd| rd.year == d.year && rd.month == d.month)
                                .unwrap_or(false)
                    })
                    .count();
                if used >= 2 {
                    v.warnings.push(format!(
                        "عندك {used} إذن في نفس الشهر — الحد إذنان، اتأكد قبل التقديم."
                    ));
                }
            }
        }
    }
    // Duplicate warning: same kind + date (+ attendance/type) already open.
    if let Some(d) = date {
        let dup = existing.iter().any(|r| {
            r.kind == draft.kind
                && r.date == Some(d)
                && is_open_status(&r.status)
                && (draft.kind == RequestKind::Leave
                    || r.attendance.is_empty()
                    || r.attendance == draft.attendance)
        });
        if dup {
            v.warnings.push(
                "في طلب مشابه مفتوح لنفس اليوم — اتأكد إنك مش بتكرر.".into(),
            );
        }
    }
    v
}

// ------------------------------------------------------------------ my requests

#[derive(Clone, Debug, PartialEq)]
pub struct MyRequest {
    pub kind: RequestKind,
    pub type_text: String,
    pub attendance: String,
    pub date: Option<Date>,
    pub date_to: Option<Date>,
    pub duration: String,
    pub status: String,
    /// Location (مأمورية) or reason (إجازة/إذن), as shown in the list.
    pub detail: String,
    pub created: Option<Date>,
    pub first_seen: Date,
    pub has_cancel: bool,
    pub cancel_label: String,
    pub raw_cells: Vec<String>,
}

impl MyRequest {
    /// Stable identity across syncs (no reference number on the portal).
    pub fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}",
            self.kind.id(),
            self.type_text.trim(),
            self.date.map(|d| d.to_string()).unwrap_or_default(),
            self.attendance.trim(),
            self.detail.trim()
        )
    }
    /// Stronger identity incl. end date + duration (status excluded
    /// so a status change still matches the same request). Used for
    /// submit-snapshot newness, safe merge and cancel targeting.
    pub fn identity_key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}",
            self.kind.id(),
            self.type_text.trim(),
            self.date.map(|d| d.to_string()).unwrap_or_default(),
            self.date_to.map(|d| d.to_string()).unwrap_or_default(),
            self.attendance.trim(),
            self.duration.trim(),
            self.detail.trim()
        )
    }
    /// Identity + status + created + raw cells: two rows with the
    /// same full key are indistinguishable in the list.
    pub fn full_key(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.identity_key(),
            self.status.trim(),
            self.created.map(|d| d.to_string()).unwrap_or_default(),
            self.raw_cells.iter().map(|c| c.trim()).collect::<Vec<_>>().join("~")
        )
    }
    /// Full-row match payload for the cancel bridge (critique 6):
    /// every identifying field incl. status — the bridge must match
    /// exact cells, never substring containment on a subset.
    pub fn cancel_match_payload(&self) -> Value {
        Value::obj(vec![
            ("kind", Value::Str(self.kind.id().to_string())),
            ("date", Value::Str(self.date.map(|d| d.to_string()).unwrap_or_default())),
            ("dateTo", Value::Str(self.date_to.map(|d| d.to_string()).unwrap_or_default())),
            ("type", Value::Str(self.type_text.clone())),
            ("attendance", Value::Str(self.attendance.clone())),
            ("duration", Value::Str(self.duration.clone())),
            ("detail", Value::Str(self.detail.clone())),
            ("status", Value::Str(self.status.clone())),
            (
                "cells",
                Value::Arr(self.raw_cells.iter().cloned().map(Value::Str).collect()),
            ),
        ])
    }
    pub fn title_ar(&self) -> String {
        match self.kind {
            RequestKind::BusinessTrip => {
                if self.type_text.is_empty() {
                    "مأمورية عمل".to_string()
                } else {
                    self.type_text.clone()
                }
            }
            RequestKind::Leave => leave_type_ar(&self.type_text),
            RequestKind::TimeOff => {
                if self.type_text.is_empty() {
                    "إذن راحة".to_string()
                } else {
                    self.type_text.clone()
                }
            }
        }
    }
    /// Age basis for the open-request reminder: submission date if the
    /// list shows one, else first-seen locally; a past request date
    /// earlier than both also counts (it has clearly been waiting).
    pub fn age_basis(&self, today: Date) -> Date {
        let mut basis = self.created.unwrap_or(self.first_seen);
        if let Some(d) = self.date {
            if d < today && d < basis {
                basis = d;
            }
        }
        basis
    }
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("kind", Value::Str(self.kind.id().to_string())),
            ("type", Value::Str(self.type_text.clone())),
            ("attendance", Value::Str(self.attendance.clone())),
            (
                "date",
                Value::Str(self.date.map(|d| d.to_string()).unwrap_or_default()),
            ),
            (
                "dateTo",
                Value::Str(self.date_to.map(|d| d.to_string()).unwrap_or_default()),
            ),
            ("duration", Value::Str(self.duration.clone())),
            ("status", Value::Str(self.status.clone())),
            ("detail", Value::Str(self.detail.clone())),
            (
                "created",
                Value::Str(self.created.map(|d| d.to_string()).unwrap_or_default()),
            ),
            ("firstSeen", Value::Str(self.first_seen.to_string())),
            ("hasCancel", Value::Bool(self.has_cancel)),
            ("cancelLabel", Value::Str(self.cancel_label.clone())),
            (
                "cells",
                Value::Arr(self.raw_cells.iter().cloned().map(Value::Str).collect()),
            ),
        ])
    }
    pub fn from_json(v: &Value) -> Option<MyRequest> {
        Some(MyRequest {
            kind: RequestKind::from_id(v.str_or("kind", ""))?,
            type_text: v.str_or("type", "").to_string(),
            attendance: v.str_or("attendance", "").to_string(),
            date: Date::parse(v.str_or("date", "")),
            date_to: Date::parse(v.str_or("dateTo", "")),
            duration: v.str_or("duration", "").to_string(),
            status: v.str_or("status", "").to_string(),
            detail: v.str_or("detail", "").to_string(),
            created: Date::parse(v.str_or("created", "")),
            first_seen: Date::parse(v.str_or("firstSeen", ""))
                .unwrap_or(Date { year: 2026, month: 1, day: 1 }),
            has_cancel: v.bool_or("hasCancel", false),
            cancel_label: v.str_or("cancelLabel", "").to_string(),
            raw_cells: v
                .get("cells")
                .and_then(|c| c.as_arr())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default(),
        })
    }
}

pub fn is_open_status(s: &str) -> bool {
    let s = s.trim().to_lowercase();
    if s.is_empty() {
        return false;
    }
    if is_cancelled_status(&s) || is_rejected_status(&s) || is_approved_status(&s) {
        return false;
    }
    ["فتح", "open", "pending", "قيد", "جديد", "new", "submitted", "waiting", "انتظار", "مراجعة"]
        .iter()
        .any(|k| s.contains(k))
}
pub fn is_approved_status(s: &str) -> bool {
    let s = s.trim().to_lowercase();
    ["approved", "مقبول", "اعتمد", "موافق", "تمت الموافقة", "closed", "مغلق", "منتهي"]
        .iter()
        .any(|k| s.contains(k))
}
pub fn is_rejected_status(s: &str) -> bool {
    let s = s.trim().to_lowercase();
    ["rejected", "مرفوض", "رفض"].iter().any(|k| s.contains(k))
}
pub fn is_cancelled_status(s: &str) -> bool {
    let s = s.trim().to_lowercase();
    ["cancel", "ملغي", "ملغى", "إلغاء", "deleted", "محذوف"]
        .iter()
        .any(|k| s.contains(k))
}

/// (label, css class) for the status tag.
pub fn request_status_tag(status: &str) -> (String, &'static str) {
    let label = if status.trim().is_empty() {
        "من غير حالة".to_string()
    } else {
        status.trim().to_string()
    };
    let class = if is_approved_status(status) {
        "ok"
    } else if is_rejected_status(status) || is_cancelled_status(status) {
        "bad"
    } else if is_open_status(status) {
        "warn"
    } else {
        "info"
    };
    (label, class)
}


// ---------------------------------------------------------- month register

/// One group (إجازات / مأموريات / أذونات) of the month register:
/// only already-synced portal requests overlapping the period.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegisterGroup {
    pub kind: Option<RequestKind>,
    pub rows: Vec<MyRequest>,
    pub approved: usize,
    pub open: usize,
    pub rejected_cancelled: usize,
    /// Inclusive days of these requests falling inside the period
    /// (clipped at the period edges; a same-day request = 1).
    pub days_in_period: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MonthRegister {
    pub leaves: RegisterGroup,
    pub trips: RegisterGroup,
    pub permissions: RegisterGroup,
    /// Synced requests with no readable date: never guessed into a month.
    pub undated: usize,
    pub total_synced: usize,
}

impl MonthRegister {
    pub fn groups(&self) -> [(&str, &RegisterGroup); 3] {
        [("إجازات", &self.leaves), ("مأموريات", &self.trips), ("أذونات", &self.permissions)]
    }
    pub fn total_in_period(&self) -> usize {
        self.leaves.rows.len() + self.trips.rows.len() + self.permissions.rows.len()
    }
}

/// Build the register for `period` from synced requests only.
/// A request belongs when its [date, date_to] span overlaps the
/// period; rows sorted newest first. No data is invented.
pub fn month_register(requests: &[MyRequest], period: (Date, Date)) -> MonthRegister {
    let mut reg = MonthRegister { total_synced: requests.len(), ..Default::default() };
    reg.leaves.kind = Some(RequestKind::Leave);
    reg.trips.kind = Some(RequestKind::BusinessTrip);
    reg.permissions.kind = Some(RequestKind::TimeOff);
    for r in requests {
        let Some(start) = r.date else { reg.undated += 1; continue };
        let end = r.date_to.unwrap_or(start).max(start);
        if end < period.0 || start > period.1 { continue; }
        let clip_start = start.max(period.0);
        let clip_end = end.min(period.1);
        let days = clip_end.to_epoch_days() - clip_start.to_epoch_days() + 1;
        let g = match r.kind {
            RequestKind::Leave => &mut reg.leaves,
            RequestKind::BusinessTrip => &mut reg.trips,
            RequestKind::TimeOff => &mut reg.permissions,
        };
        if is_approved_status(&r.status) { g.approved += 1; }
        else if is_rejected_status(&r.status) || is_cancelled_status(&r.status) { g.rejected_cancelled += 1; }
        else if is_open_status(&r.status) { g.open += 1; }
        g.days_in_period += days.max(0);
        g.rows.push(r.clone());
    }
    for (_, g) in [("l", &mut reg.leaves), ("t", &mut reg.trips), ("p", &mut reg.permissions)] {
        g.rows.sort_by(|a, b| b.date.cmp(&a.date));
    }
    reg
}

// ---------------------------------------------------------- mylist parsing

fn decode_entities(s: &str) -> String {
    let mut out = s
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    // numeric entities &#1234;
    loop {
        let Some(start) = out.find("&#") else { break };
        let Some(end_rel) = out[start..].find(';') else { break };
        let num = &out[start + 2..start + end_rel];
        let ch = num
            .parse::<u32>()
            .ok()
            .and_then(char::from_u32)
            .unwrap_or(' ');
        out = format!("{}{}{}", &out[..start], ch, &out[start + end_rel + 1..]);
    }
    out
}

pub fn strip_tags_text(html: &str) -> String {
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
    decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Extract (headers, rows) from the largest table in `html`; each row is
/// (cells, row_html) so cancel-action detection can inspect links/buttons.
pub fn extract_table(html: &str) -> (Vec<String>, Vec<(Vec<String>, String)>) {
    let lower = html.to_lowercase();
    let mut tables: Vec<(Vec<String>, Vec<(Vec<String>, String)>)> = Vec::new();
    let mut pos = 0;
    while let Some(start_rel) = lower[pos..].find("<table") {
        let start = pos + start_rel;
        let end = lower[start..]
            .find("</table>")
            .map(|e| start + e + 8)
            .unwrap_or(html.len());
        let table_html = &html[start..end];
        let table_lower = &lower[start..end];
        let mut headers: Vec<String> = Vec::new();
        let mut rows: Vec<(Vec<String>, String)> = Vec::new();
        let mut rpos = 0;
        while let Some(tr_rel) = table_lower[rpos..].find("<tr") {
            let tr_start = rpos + tr_rel;
            let tr_end = table_lower[tr_start..]
                .find("</tr>")
                .map(|e| tr_start + e + 5)
                .unwrap_or(table_html.len());
            let row_html = &table_html[tr_start..tr_end];
            let row_lower = &table_lower[tr_start..tr_end];
            let th = extract_cells(row_html, row_lower, "th");
            let td = extract_cells(row_html, row_lower, "td");
            if !th.is_empty() && td.is_empty() {
                if headers.is_empty() {
                    headers = th;
                }
            } else if !td.is_empty() {
                rows.push((td, row_html.to_string()));
            }
            rpos = tr_end;
        }
        tables.push((headers, rows));
        pos = end;
    }
    tables
        .into_iter()
        .max_by_key(|(_, rows)| rows.len())
        .unwrap_or_default()
}

fn extract_cells(row_html: &str, row_lower: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut cells = Vec::new();
    let mut pos = 0;
    while let Some(rel) = row_lower[pos..].find(&open) {
        let start = pos + rel;
        // skip <thead/<tbody false positives: next char must end the tag name
        let after = row_lower.as_bytes().get(start + open.len()).copied();
        if !matches!(after, Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n')) {
            pos = start + open.len();
            continue;
        }
        let gt = row_lower[start..].find('>').map(|g| start + g + 1);
        let Some(content_start) = gt else { break };
        let content_end = row_lower[content_start..]
            .find(&close)
            .map(|e| content_start + e)
            .unwrap_or(row_html.len());
        cells.push(strip_tags_text(&row_html[content_start..content_end]));
        pos = content_end + close.len();
    }
    cells
}

/// All ISO / dd-mm-yyyy / dd/mm/yyyy dates inside a cell, in order.
pub fn dates_in_text(s: &str) -> Vec<Date> {
    let s = normalize_digits(s);
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 10 <= chars.len() {
        let w: String = chars[i..i + 10].iter().collect();
        let b = w.as_bytes();
        let digit = |j: usize| b[j].is_ascii_digit();
        let mut found = None;
        if digit(0) && digit(1) && digit(2) && digit(3) && b[4] == b'-' && digit(5) && digit(6)
            && b[7] == b'-' && digit(8) && digit(9)
        {
            found = Date::parse(&w);
        } else if digit(0) && digit(1)
            && (b[2] == b'-' || b[2] == b'/')
            && digit(3) && digit(4)
            && b[5] == b[2]
            && digit(6) && digit(7) && digit(8) && digit(9)
        {
            // dd-mm-yyyy (portal is Egyptian; day first)
            let d: u32 = w[0..2].parse().unwrap_or(0);
            let m: u32 = w[3..5].parse().unwrap_or(0);
            let y: i32 = w[6..10].parse().unwrap_or(0);
            found = Date::new(y, m, d);
        }
        if let Some(d) = found {
            out.push(d);
            i += 10;
        } else {
            i += 1;
        }
    }
    out
}

fn header_field(header: &str) -> Option<&'static str> {
    let h = header.trim().to_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|k| h.contains(k));
    // created/apply date first — it also contains "date"
    if has(&["created", "apply date", "applied", "submission", "تاريخ التقديم", "تاريخ الإنشاء", "تاريخ الانشاء"]) {
        return Some("created");
    }
    // The portal's real check-in table header is "State", not
    // "Status" (fixture-proven) — accept both, plus Arabic variants.
    if has(&["status", "state", "الحالة", "حالة الطلب", "حاله"]) {
        return Some("status");
    }
    if has(&["duration", "المدة", "عدد الأيام", "days", "hours"]) {
        return Some("duration");
    }
    if has(&["location", "المكان", "الموقع", "destination", "الوجهة"]) {
        return Some("detail");
    }
    if has(&["reason", "السبب", "ملاحظات", "notes", "description", "الوصف"]) {
        return Some("detail");
    }
    if has(&["attendance", "الحضور", "البصمة"]) {
        return Some("attendance");
    }
    if has(&["type", "النوع", "نوع"]) {
        return Some("type");
    }
    // No bare "to"/"من" substring: "Total" must not map to date.
    if has(&["date", "التاريخ", "تاريخ", "من تاريخ", "إلى تاريخ", "الي تاريخ"])
        || h == "from"
        || h == "to"
    {
        return Some("date");
    }
    if has(&["action", "إجراء", "اجراء", "operations"]) {
        return Some("action");
    }
    None
}

const CANCEL_WORDS: [&str; 8] = [
    "cancel", "delete", "إلغاء", "الغاء", "حذف", "ألغي", "الغي", "remove",
];

/// Empty-table placeholder row (simple-datatables default is
/// "No entries found"; DataTables: "No data available in table").
pub fn is_placeholder_text(lower_joined: &str) -> bool {
    [
        "no data",
        "no entries",
        "no records",
        "nothing found",
        "لا توجد",
        "لا يوجد",
    ]
    .iter()
    .any(|w| lower_joined.contains(w))
}

pub fn detect_cancel_action(row_html: &str) -> Option<String> {
    let lower = row_html.to_lowercase();
    // Look inside link/button text and title attributes only, so a status
    // cell saying "Cancelled" does not count as an action.
    for tag in ["a", "button"] {
        let open = format!("<{tag}");
        let mut pos = 0;
        while let Some(rel) = lower[pos..].find(&open) {
            let start = pos + rel;
            let after = lower.as_bytes().get(start + open.len()).copied();
            if !matches!(after, Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n')) {
                pos = start + open.len();
                continue;
            }
            let Some(gt_rel) = lower[start..].find('>') else { break };
            let tag_html = &row_html[start..start + gt_rel + 1];
            let content_start = start + gt_rel + 1;
            let close = format!("</{tag}>");
            let content_end = lower[content_start..]
                .find(&close)
                .map(|e| content_start + e)
                .unwrap_or(row_html.len());
            let text = strip_tags_text(&row_html[content_start..content_end]);
            let hay = format!("{} {}", text.to_lowercase(), tag_html.to_lowercase());
            if CANCEL_WORDS.iter().any(|w| hay.contains(w)) {
                return Some(if text.is_empty() {
                    "إلغاء".to_string()
                } else {
                    text
                });
            }
            pos = content_end + close.len();
        }
    }
    None
}

/// Map one table row (cells + optional row HTML / action labels) to a
/// MyRequest. Header mapping first, content heuristics as fallback —
/// the exact mylist columns were never captured live, so nothing here
/// assumes a fixed column order.
pub fn request_from_row(
    kind: RequestKind,
    headers: &[String],
    cells: &[String],
    row_html: &str,
    action_labels: &[String],
    today: Date,
) -> Option<MyRequest> {
    let joined = cells.join(" | ");
    if joined.trim().is_empty() {
        return None;
    }
    // "No data available" placeholder rows are not requests.
    let jl = joined.to_lowercase();
    if is_placeholder_text(&jl) {
        return None;
    }
    let mut type_text = String::new();
    let mut attendance = String::new();
    let mut date = None;
    let mut date_to = None;
    let mut duration = String::new();
    let mut status = String::new();
    let mut detail = String::new();
    let mut created = None;

    for (i, cell) in cells.iter().enumerate() {
        let field = headers.get(i).and_then(|h| header_field(h));
        let cell = cell.trim().to_string();
        match field {
            Some("type") => type_text = cell,
            Some("attendance") => attendance = cell,
            Some("status") => status = cell,
            Some("duration") => duration = cell,
            Some("detail") => detail = cell,
            Some("created") => created = dates_in_text(&cell).into_iter().next(),
            Some("date") => {
                let ds = dates_in_text(&cell);
                if date.is_none() {
                    date = ds.first().copied();
                }
                if ds.len() > 1 {
                    date_to = ds.get(1).copied();
                } else if date.is_some() && date_to.is_none() && ds.len() == 1 {
                    // a second date column (To) after the first (From)
                    if ds[0] != date.unwrap() {
                        date_to = Some(ds[0]);
                    }
                }
            }
            _ => {}
        }
    }
    // Heuristic fallbacks for unmapped fields.
    if date.is_none() {
        let ds = dates_in_text(&joined);
        date = ds.first().copied();
        if ds.len() > 1 {
            date_to = ds.get(1).copied();
        }
    }
    if type_text.is_empty() {
        for cell in cells {
            let c = cell.trim();
            if c == "مأمورية عمل"
                || c == "إذن راحة"
                || LEAVE_TYPES.iter().any(|(en, _)| *en == c)
            {
                type_text = c.to_string();
                break;
            }
        }
    }
    if attendance.is_empty() {
        for a in ATTENDANCE_BT {
            if joined.contains(a) {
                attendance = a.to_string();
                break;
            }
        }
    }
    if status.is_empty() {
        for cell in cells {
            let c = cell.trim();
            if is_open_status(c)
                || is_approved_status(c)
                || is_rejected_status(c)
                || is_cancelled_status(c)
            {
                status = c.to_string();
                break;
            }
        }
    }
    if duration.is_empty() {
        for cell in cells {
            let c = cell.trim();
            if c.parse::<f64>().is_ok() && dates_in_text(c).is_empty() {
                duration = c.to_string();
                break;
            }
        }
    }
    if detail.is_empty() {
        // Longest free-text cell that is not type/status/attendance/date.
        let mut best = "";
        for cell in cells {
            let c = cell.trim();
            if c.chars().count() > best.chars().count()
                && c != type_text
                && c != status
                && c != attendance
                && dates_in_text(c).is_empty()
                && c.parse::<f64>().is_err()
            {
                best = c;
            }
        }
        detail = best.to_string();
    }
    if type_text.is_empty() {
        type_text = match kind {
            RequestKind::BusinessTrip => "مأمورية عمل".to_string(),
            RequestKind::TimeOff => "إذن راحة".to_string(),
            RequestKind::Leave => String::new(),
        };
    }
    // A row with neither a date nor a status nor a type is not a request.
    if date.is_none() && status.is_empty() && detail.is_empty() {
        return None;
    }
    let cancel_label = detect_cancel_action(row_html).or_else(|| {
        action_labels
            .iter()
            .find(|l| {
                let ll = l.to_lowercase();
                CANCEL_WORDS.iter().any(|w| ll.contains(w))
            })
            .cloned()
    });
    Some(MyRequest {
        kind,
        type_text,
        attendance,
        date,
        date_to,
        duration,
        status,
        detail,
        created,
        first_seen: today,
        has_cancel: cancel_label.is_some(),
        cancel_label: cancel_label.unwrap_or_default(),
        raw_cells: cells.to_vec(),
    })
}

/// Parse a mylist page's HTML (fixture-tested; also used if the JS
/// reader ever returns raw HTML instead of rows).
pub fn parse_mylist_html(kind: RequestKind, html: &str, today: Date) -> Vec<MyRequest> {
    let (headers, rows) = extract_table(html);
    rows.iter()
        .filter_map(|(cells, row_html)| {
            request_from_row(kind, &headers, cells, row_html, &[], today)
        })
        .collect()
}

/// One mylist read with its identity/completeness proof
/// (critique 3). `complete` is true only when the table identity
/// is proven AND pagination completeness is proven (bridge flag
/// cross-checked against pageInfo total / parsed row count).
#[derive(Clone, Debug, PartialEq)]
pub struct MyListRead {
    pub kind: RequestKind,
    pub rows: Vec<MyRequest>,
    pub balances: Vec<Balance>,
    pub complete: bool,
    pub table_identified: bool,
    pub total_rows: Option<i64>,
    pub raw_rows: usize,
    pub reasons: Vec<String>,
    /// Sanitized structure diagnostics (no row data).
    pub diagnostics: String,
}

/// Does this header row identify the expected kind's list table?
/// Requires a date column, a status column, and a kind-specific
/// type/attendance column. A random table (or no headers) proves
/// nothing and must never replace stored requests.
pub fn table_identified(kind: RequestKind, headers: &[String]) -> bool {
    let fields: Vec<Option<&'static str>> =
        headers.iter().map(|h| header_field(h)).collect();
    let has = |f: &str| fields.iter().any(|x| *x == Some(f));
    let joined = headers.join(" ").to_lowercase();
    let kind_col = match kind {
        RequestKind::BusinessTrip => {
            has("attendance")
                || has("duration")
                || joined.contains("business trip")
                || joined.contains("مأمورية")
                || joined.contains("مامورية")
        }
        RequestKind::Leave => {
            has("type")
                || joined.contains("leave")
                || joined.contains("إجازة")
                || joined.contains("اجازة")
        }
        RequestKind::TimeOff => {
            has("attendance")
                || joined.contains("time off")
                || joined.contains("إذن")
                || joined.contains("اذن")
        }
    };
    if has("date") && has("status") && kind_col {
        return true;
    }
    // Genuine list whose status column is hidden (responsive) or
    // labelled unexpectedly: date + kind column + a third known
    // field still identifies it; URL identity is checked separately
    // and completeness proof still gates any replacement.
    let known = ["date", "status", "type", "attendance", "duration", "detail", "created", "action"]
        .iter()
        .filter(|f| has(f))
        .count();
    has("date") && kind_col && known >= 3
}

/// Sanitized one-line structure diagnostics from the JS reader
/// (title/path/table count/headers/row count/page info — never row
/// data, never credentials), for the sync log + error details.
pub fn diagnostics_summary(v: &Value) -> String {
    let Some(d) = v.get("diagnostics") else {
        return String::new();
    };
    let clean = |s: &str, max: usize| -> String {
        s.chars()
            .filter(|c| !c.is_control())
            .take(max)
            .collect::<String>()
            .trim()
            .to_string()
    };
    let headers: Vec<String> = d
        .get("headers")
        .and_then(|h| h.as_arr())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| clean(s, 40)))
                .filter(|s| !s.is_empty())
                .take(12)
                .collect()
        })
        .unwrap_or_default();
    let mut parts: Vec<String> = Vec::new();
    let path = clean(d.str_or("path", ""), 80);
    if !path.is_empty() {
        parts.push(format!("الصفحة {path}"));
    }
    if let Some(n) = d.get("tableCount").and_then(|x| x.as_i64()) {
        parts.push(format!("جداول {n}"));
    }
    if !headers.is_empty() {
        parts.push(format!("عناوين [{}]", headers.join(" | ")));
    }
    if let Some(n) = d.get("rowCount").and_then(|x| x.as_i64()) {
        parts.push(format!("صفوف {n}"));
    }
    let info = clean(d.str_or("pageInfo", ""), 80);
    if !info.is_empty() {
        parts.push(format!("تقليب «{info}»"));
    }
    let markers: Vec<String> = d
        .get("balanceMarkers")
        .and_then(|h| h.as_arr())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(|s| clean(s, 40)))
                .filter(|s| !s.is_empty())
                .take(10)
                .collect()
        })
        .unwrap_or_default();
    if !markers.is_empty() {
        parts.push(format!("علامات رصيد [{}]", markers.join(" | ")));
    }
    parts.join("، ")
}

/// Parse the JS reader result for one list with proof:
/// {ok, kind, url, headers:[], rows:[{cells:[], actions:[]}],
///  balances:{}, pageInfo, complete, totalRows, error}
pub fn parse_mylist_read(v: &Value, today: Date) -> Result<MyListRead, String> {
    if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
        if !err.trim().is_empty() {
            return Err(err.trim().to_string());
        }
    }
    let kind = RequestKind::from_id(v.str_or("kind", ""))
        .ok_or_else(|| "نوع قائمة غير معروف".to_string())?;
    // URL identity: a list read from the wrong page proves nothing.
    let url = v.str_or("url", "").trim().to_string();
    if !url.is_empty() && !url.contains(kind.list_path()) {
        return Err(format!(
            "TABLE_NOT_IDENTIFIED: الصفحة المقروءة مش قائمة {} ({url})",
            kind.label_ar()
        ));
    }
    let headers: Vec<String> = v
        .get("headers")
        .and_then(|h| h.as_arr())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    let identified = table_identified(kind, &headers);
    let mut out = Vec::new();
    let mut raw_rows = 0usize;
    let mut placeholder_rows = 0usize;
    if let Some(rows) = v.get("rows").and_then(|r| r.as_arr()) {
        for row in rows {
            let cells: Vec<String> = row
                .get("cells")
                .and_then(|c| c.as_arr())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            if cells.iter().all(|c| c.trim().is_empty()) {
                continue;
            }
            raw_rows += 1;
            let joined = cells.join(" ").to_lowercase();
            if is_placeholder_text(&joined) {
                placeholder_rows += 1;
                continue;
            }
            let actions: Vec<String> = row
                .get("actions")
                .and_then(|c| c.as_arr())
                .map(|a| {
                    a.iter()
                        .map(|x| {
                            let t = x.str_or("text", "").trim().to_string();
                            if t.is_empty() {
                                x.str_or("title", "").trim().to_string()
                            } else {
                                t
                            }
                        })
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            if let Some(r) = request_from_row(kind, &headers, &cells, "", &actions, today) {
                out.push(r);
            }
        }
    }
    let balances = v
        .get("balances")
        .map(parse_balances_value)
        .unwrap_or_default();
    // Completeness proof, cross-checked (never trust one signal).
    let mut reasons: Vec<String> = Vec::new();
    if !identified {
        reasons.push("جدول القائمة مش معروف (عناوين الأعمدة ناقصة أو غلط)".to_string());
    }
    let total_rows = v
        .get("totalRows")
        .and_then(|x| x.as_i64())
        .filter(|t| *t >= 0)
        .or_else(|| {
            v.get("pageInfo")
                .and_then(|x| x.as_str())
                .and_then(crate::erp::parse_page_info)
                .map(|(_, total)| total)
        });
    let bridge_complete = v.get("complete").and_then(|c| c.as_bool());
    if bridge_complete == Some(false) {
        reasons.push("القراءة مش كاملة".to_string());
    }
    if let Some(total) = total_rows {
        if (out.len() as i64) < total {
            reasons.push(format!(
                "الجدول فيه {total} طلب واتقرا {} بس",
                out.len()
            ));
        }
    }
    let unparsed = raw_rows - placeholder_rows - out.len();
    if unparsed > 0 {
        reasons.push(format!("في {unparsed} صف في الجدول ما اتفهمش"));
    }
    // An empty list is complete only with proof: identified table
    // AND (total 0, or a no-data placeholder, or bridge-complete).
    let empty_proven = !out.is_empty()
        || total_rows == Some(0)
        || placeholder_rows > 0
        || bridge_complete == Some(true);
    if !empty_proven {
        reasons.push("القائمة فاضية ومش متأكدين إنها فاضية فعلًا".to_string());
    }
    let proven = identified
        && bridge_complete != Some(false)
        && unparsed == 0
        && empty_proven
        && (bridge_complete == Some(true)
            || total_rows.map(|t| out.len() as i64 >= t).unwrap_or(false)
            || placeholder_rows > 0);
    if !proven && reasons.is_empty() {
        reasons.push("مش كل صفحات القائمة اتقرت".to_string());
    }
    Ok(MyListRead {
        kind,
        rows: out,
        balances,
        complete: proven,
        table_identified: identified,
        total_rows,
        raw_rows,
        reasons,
        diagnostics: diagnostics_summary(v),
    })
}

/// Compat wrapper: Ok ONLY for a proven-complete read. An
/// unidentified or incomplete list is an Err, so existing callers
/// that replace-on-Ok can never wipe a request type (critique 3).
/// Prefer parse_mylist_read + merge_requests_safe.
pub fn parse_mylist_result(
    v: &Value,
    today: Date,
) -> Result<(RequestKind, Vec<MyRequest>, Vec<Balance>), String> {
    let read = parse_mylist_read(v, today)?;
    if !read.complete {
        return Err(format!(
            "LIST_INCOMPLETE: {}",
            read.reasons.join("؛ ")
        ));
    }
    Ok((read.kind, read.rows, read.balances))
}

/// Replace the synced kinds in `old` with `fresh`, preserving
/// first_seen. COMPLETE reads only — see merge_requests_safe.
pub fn merge_requests(
    old: &[MyRequest],
    fresh: Vec<MyRequest>,
    synced_kinds: &[RequestKind],
) -> Vec<MyRequest> {
    let first_seen: BTreeMap<String, Date> =
        old.iter().map(|r| (r.identity_key(), r.first_seen)).collect();
    let mut out: Vec<MyRequest> = old
        .iter()
        .filter(|r| !synced_kinds.contains(&r.kind))
        .cloned()
        .collect();
    for mut r in fresh {
        if let Some(fs) = first_seen.get(&r.identity_key()) {
            if *fs < r.first_seen {
                r.first_seen = *fs;
            }
        }
        out.push(r);
    }
    sort_requests(&mut out);
    out
}

/// Safe merge for one kind (critique 3): a proven-complete read
/// replaces the kind; an incomplete/empty-unproven read UNIONS —
/// fresh rows update their matches, unmatched stored rows are kept.
/// A partial list can never erase a request type.
pub fn merge_requests_safe(
    old: &[MyRequest],
    read: &MyListRead,
) -> Vec<MyRequest> {
    if read.complete {
        return merge_requests(old, read.rows.clone(), &[read.kind]);
    }
    let mut out: Vec<MyRequest> = old.to_vec();
    for fresh in &read.rows {
        if let Some(existing) = out
            .iter_mut()
            .find(|r| r.kind == read.kind && r.identity_key() == fresh.identity_key())
        {
            let first_seen = existing.first_seen.min(fresh.first_seen);
            *existing = fresh.clone();
            existing.first_seen = first_seen;
        } else {
            out.push(fresh.clone());
        }
    }
    sort_requests(&mut out);
    out
}

pub fn sort_requests(list: &mut Vec<MyRequest>) {
    list.sort_by(|a, b| {
        let da = a.date.map(|d| d.to_epoch_days()).unwrap_or(i64::MIN);
        let db = b.date.map(|d| d.to_epoch_days()).unwrap_or(i64::MIN);
        db.cmp(&da).then(a.kind.cmp(&b.kind))
    });
}

/// Pre-submit snapshot of the request list (critique 4): identity
/// counts taken BEFORE Apply is clicked, persisted with the pending
/// submit. Verification then requires a genuinely NEW row — an old
/// identical request can never verify a failed submit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubmitSnapshot {
    pub kind: Option<RequestKind>,
    pub total: usize,
    /// identity_key -> count before submit
    pub identity_counts: BTreeMap<String, usize>,
    pub taken_at: String,
}

impl SubmitSnapshot {
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            (
                "kind",
                Value::Str(self.kind.map(|k| k.id().to_string()).unwrap_or_default()),
            ),
            ("total", Value::Num(self.total as f64)),
            (
                "identityCounts",
                Value::Obj(
                    self.identity_counts
                        .iter()
                        .map(|(k, v)| (k.clone(), Value::Num(*v as f64)))
                        .collect(),
                ),
            ),
            ("takenAt", Value::Str(self.taken_at.clone())),
        ])
    }
    pub fn from_json(v: &Value) -> Option<SubmitSnapshot> {
        if !matches!(v, Value::Obj(_)) {
            return None;
        }
        Some(SubmitSnapshot {
            kind: RequestKind::from_id(v.str_or("kind", "")),
            total: v.i64_or("total", 0).max(0) as usize,
            identity_counts: match v.get("identityCounts") {
                Some(Value::Obj(map)) => map
                    .iter()
                    .filter_map(|(k, val)| {
                        val.as_i64().map(|n| (k.clone(), n.max(0) as usize))
                    })
                    .collect(),
                _ => BTreeMap::new(),
            },
            taken_at: v.str_or("takenAt", "").to_string(),
        })
    }
}

pub fn snapshot_requests(
    requests: &[MyRequest],
    kind: RequestKind,
    taken_at: &str,
) -> SubmitSnapshot {
    let mut identity_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut total = 0;
    for r in requests.iter().filter(|r| r.kind == kind) {
        *identity_counts.entry(r.identity_key()).or_insert(0) += 1;
        total += 1;
    }
    SubmitSnapshot {
        kind: Some(kind),
        total,
        identity_counts,
        taken_at: taken_at.to_string(),
    }
}

fn norm_text(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Strict draft<->row match for verification: kind, date, end date
/// (leave), attendance, type, duration (business trip) and
/// location/reason must all agree where the draft specifies them.
/// A row that hides a specified field does not prove the submit.
pub fn draft_matches_row(draft: &RequestDraft, r: &MyRequest) -> bool {
    if r.kind != draft.kind || is_cancelled_status(&r.status) || is_rejected_status(&r.status) {
        return false;
    }
    let Some(date) = draft.date_parsed() else { return false };
    if r.date != Some(date) {
        return false;
    }
    // Type: exact, or leave Arabic/English alias equivalence.
    let type_ok = norm_text(&r.type_text) == norm_text(&draft.type_text)
        || (draft.kind == RequestKind::Leave
            && leave_type_ar(&r.type_text) == leave_type_ar(&draft.type_text));
    if !type_ok {
        return false;
    }
    match draft.kind {
        RequestKind::Leave => {
            let want_to = draft.date_to_parsed();
            let row_to = r.date_to.or(r.date);
            if row_to != want_to {
                return false;
            }
            let reason = draft.reason.trim();
            if !reason.is_empty() && norm_text(&r.detail) != norm_text(reason) {
                return false;
            }
        }
        RequestKind::BusinessTrip | RequestKind::TimeOff => {
            if norm_text(&r.attendance) != norm_text(&draft.attendance) {
                return false;
            }
            if draft.kind == RequestKind::BusinessTrip {
                // Duration numeric equality when both sides show it;
                // a missing row duration does not prove the submit.
                let want: Option<f64> = draft.duration.trim().parse().ok();
                let got: Option<f64> = r.duration.trim().parse().ok();
                match (want, got) {
                    (Some(w), Some(g)) if (w - g).abs() < 0.001 => {}
                    _ => return false,
                }
                let loc = draft.location.trim();
                if !loc.is_empty() && norm_text(&r.detail) != norm_text(loc) {
                    return false;
                }
            } else {
                let reason = draft.reason.trim();
                if !reason.is_empty() && norm_text(&r.detail) != norm_text(reason) {
                    return false;
                }
            }
        }
    }
    true
}

/// Verified submit = a strictly-matching row whose identity count
/// EXCEEDS the pre-submit snapshot (critique 4). An old identical
/// request, or the same row with a changed status, never verifies.
pub fn find_new_submitted<'a>(
    requests: &'a [MyRequest],
    draft: &RequestDraft,
    snapshot: &SubmitSnapshot,
) -> Option<&'a MyRequest> {
    if snapshot.kind.map(|k| k != draft.kind).unwrap_or(false) {
        return None;
    }
    // Current counts per identity among matching rows.
    let mut current: BTreeMap<String, usize> = BTreeMap::new();
    for r in requests.iter().filter(|r| r.kind == draft.kind) {
        *current.entry(r.identity_key()).or_insert(0) += 1;
    }
    requests.iter().find(|r| {
        draft_matches_row(draft, r)
            && current.get(&r.identity_key()).copied().unwrap_or(0)
                > snapshot
                    .identity_counts
                    .get(&r.identity_key())
                    .copied()
                    .unwrap_or(0)
    })
}

/// Legacy read-back match WITHOUT a snapshot: can match an old
/// request (critique 4). Kept for display/search only — submit
/// verification must use find_new_submitted with a snapshot.
pub fn find_submitted<'a>(requests: &'a [MyRequest], draft: &RequestDraft) -> Option<&'a MyRequest> {
    requests.iter().find(|r| draft_matches_row(draft, r))
}

// ---------------------------------------------------------- prepare outcome

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PrepareOutcome {
    pub ok: bool,
    /// Arabic blocker lines (unknown required field, option missing,
    /// zero balance, read-back mismatch, login page…).
    pub blockers: Vec<String>,
    /// (label, exact read-back value) from the filled portal form.
    pub readback_lines: Vec<(String, String)>,
    pub balances: Vec<Balance>,
    pub login_required: bool,
}

fn field_label_ar(form: RequestKind, field: &str) -> &'static str {
    match (form, field) {
        (_, "type") => "النوع",
        (_, "attendance") => "حالة الحضور",
        (_, "date") => "التاريخ",
        (_, "dateRange") => "فترة الإجازة",
        (_, "duration") => "المدة",
        (_, "location") => "المكان",
        (_, "reason") => "السبب",
        _ => "حقل",
    }
}

/// Parse the JS fill result (erp-bridge v3 shape) into an Arabic
/// review-ready outcome. `ok` only when filled + read-back matched +
/// no blockers — anything else blocks the confirm button.
pub fn parse_prepare_result(payload: &str, draft: &RequestDraft) -> PrepareOutcome {
    let mut out = PrepareOutcome::default();
    let Some(v) = json::parse(payload) else {
        out.blockers.push("نتيجة فحص النموذج مش مفهومة — جرّب تاني".into());
        return out;
    };
    out.balances = v.get("balances").map(parse_balances_value).unwrap_or_default();
    let error = v.str_or("error", "").to_string();
    if error == "LOGIN_PAGE" || v.bool_or("isLoginPage", false) {
        out.login_required = true;
        out.blockers
            .push("جلسة البوابة انتهت — سجّل دخولك في البوابة الأول وبعدين جرّب تاني".into());
        return out;
    }
    if let Some(errors) = v.get("errors").and_then(|e| e.as_arr()) {
        for e in errors {
            if let Some(s) = e.as_str() {
                out.blockers.push(s.to_string());
            }
        }
    }
    match error.as_str() {
        "" => {}
        "PERMISSION_BALANCE_EXHAUSTED" => out
            .blockers
            .push("رصيد الأذونات الظاهر في البوابة صفر (الحد إذنان في الشهر)".into()),
        "LEAVE_BALANCE_EXHAUSTED" => out
            .blockers
            .push("رصيد نوع الإجازة ده الظاهر في البوابة صفر".into()),
        "FIELDS_NOT_FOUND" => {
            let missing: Vec<String> = v
                .get("missing")
                .and_then(|m| m.as_arr())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .map(|f| field_label_ar(draft.kind, f).to_string())
                        .collect()
                })
                .unwrap_or_default();
            out.blockers.push(format!(
                "في حقول في النموذج معرفناش نوصلها ({}) — مش هنقدّم.",
                missing.join("، ")
            ));
        }
        "PAGE_NOT_READY" => out
            .blockers
            .push("صفحة البوابة ما جهزتش في الوقت المسموح — جرّب تاني".into()),
        "HOST_NOT_ALLOWED" | "UNKNOWN_FORM" => out
            .blockers
            .push("النموذج المطلوب مش متاح في البوابة".into()),
        other => {
            let msg = v.str_or("message", "");
            out.blockers.push(if msg.is_empty() {
                format!("البوابة رجّعت خطأ: {other}")
            } else {
                msg.to_string()
            });
        }
    }
    if let Some(blockers) = v.get("blockers").and_then(|b| b.as_arr()) {
        for b in blockers {
            let label = b.str_or("label", "").trim();
            let key = b.str_or("key", "").trim();
            out.blockers.push(format!(
                "حقل مطلوب فاضي في البوابة: {} — مش هنقدّم.",
                if label.is_empty() { key } else { label }
            ));
        }
    }
    if let Some(mismatches) = v.get("mismatches").and_then(|m| m.as_arr()) {
        for m in mismatches {
            let field = m.str_or("field", "");
            out.blockers.push(format!(
                "قيمة «{}» في البوابة مختلفة عن اختيارك — وقفنا.",
                field_label_ar(draft.kind, field)
            ));
        }
    }
    if let Some(steps) = v.get("steps").and_then(|s| s.as_arr()) {
        for s in steps {
            if !s.bool_or("ok", true) {
                let field = s.str_or("field", "");
                let err = s.str_or("error", "");
                if err == "OPTION_NOT_FOUND" {
                    out.blockers.push(format!(
                        "الاختيار المطلوب لحقل «{}» مش موجود في قائمة البوابة",
                        field_label_ar(draft.kind, field)
                    ));
                } else if !err.is_empty() {
                    out.blockers.push(format!(
                        "حقل «{}» ما اتملاش صح ({err})",
                        field_label_ar(draft.kind, field)
                    ));
                }
            }
        }
    }
    if let Some(readback) = v.get("readback") {
        if let Value::Obj(map) = readback {
            let order = ["type", "attendance", "date", "dateRange", "duration", "location", "reason"];
            for field in order {
                if let Some(rv) = map.get(field) {
                    let text = rv.str_or("text", "").trim();
                    let value = rv.str_or("value", "").trim();
                    let shown = if !text.is_empty() { text } else { value };
                    if !shown.is_empty() {
                        out.readback_lines.push((
                            field_label_ar(draft.kind, field).to_string(),
                            shown.to_string(),
                        ));
                    }
                }
            }
        }
    }
    out.ok = v.bool_or("ok", false) && out.blockers.is_empty();
    if !out.ok && out.blockers.is_empty() {
        out.blockers
            .push("فحص النموذج ما اكتملش — مش هنقدّم.".into());
    }
    out
}

// ---------------------------------------------------------- submit guard

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitPhase {
    Idle,
    Prepared,
    Submitting,
    Verified,
    FailedNotSubmitted,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitOutcome {
    Verified,
    NotSubmitted,
    Unknown,
}

/// One-time submit state machine (critique 5). Confirm is accepted
/// exactly once, only from Prepared with a non-empty job_id (the
/// job_id must be generated and PERSISTED before any portal trip —
/// see RequestsData::begin_submit). Unknown can never go back to
/// Submitting, and acknowledging it requires a successful list sync
/// after the unknown outcome; while Submitting, acknowledge is
/// impossible. No auto-retry path exists.
#[derive(Clone, Debug, PartialEq)]
pub struct SubmitGuard {
    pub phase: SubmitPhase,
    pub job_id: String,
    /// A mylist sync succeeded after the outcome became Unknown.
    pub list_synced_after_unknown: bool,
}

impl Default for SubmitGuard {
    fn default() -> Self {
        SubmitGuard {
            phase: SubmitPhase::Idle,
            job_id: String::new(),
            list_synced_after_unknown: false,
        }
    }
}

impl SubmitGuard {
    /// Restore from a persisted pending submit (app died mid-trip):
    /// submitting/unknown is preserved, never reset to Idle. An
    /// empty job_id pending is Unknown, not permission to retry.
    pub fn from_pending(pending: &PendingSubmit) -> SubmitGuard {
        SubmitGuard {
            phase: if pending.phase == "submitting" && !pending.job_id.trim().is_empty() {
                SubmitPhase::Submitting
            } else {
                SubmitPhase::Unknown
            },
            job_id: pending.job_id.clone(),
            list_synced_after_unknown: false,
        }
    }
    pub fn can_prepare(&self) -> bool {
        matches!(
            self.phase,
            SubmitPhase::Idle | SubmitPhase::Verified | SubmitPhase::FailedNotSubmitted
        )
    }
    pub fn mark_prepared(&mut self, job_id: &str) -> Result<(), String> {
        if job_id.trim().is_empty() {
            return Err("مفيش معرّف عملية تقديم — مش هنجهّز تقديم.".into());
        }
        if !self.can_prepare() {
            return Err("في عملية تقديم شغالة أو نتيجتها مش معروفة — استنى أو زامِن الطلبات الأول".into());
        }
        self.phase = SubmitPhase::Prepared;
        self.job_id = job_id.to_string();
        self.list_synced_after_unknown = false;
        Ok(())
    }
    /// Ahmed's explicit confirmation tap on the review screen.
    pub fn confirm(&mut self) -> Result<(), String> {
        if self.phase != SubmitPhase::Prepared || self.job_id.trim().is_empty() {
            return Err("التقديم مش جاهز للتأكيد — لازم فحص ومراجعة الأول.".into());
        }
        self.phase = SubmitPhase::Submitting;
        Ok(())
    }
    pub fn mark_outcome(&mut self, outcome: SubmitOutcome) {
        self.phase = match outcome {
            SubmitOutcome::Verified => SubmitPhase::Verified,
            SubmitOutcome::NotSubmitted => SubmitPhase::FailedNotSubmitted,
            SubmitOutcome::Unknown => SubmitPhase::Unknown,
        };
        if self.phase == SubmitPhase::Unknown {
            self.list_synced_after_unknown = false;
        }
    }
    /// Record that a mylist sync succeeded while Unknown — the only
    /// thing that unlocks acknowledgement.
    pub fn mark_list_synced(&mut self) {
        if self.phase == SubmitPhase::Unknown {
            self.list_synced_after_unknown = true;
        }
    }
    pub fn can_acknowledge_unknown(&self, busy: bool) -> bool {
        !busy && self.phase == SubmitPhase::Unknown && self.list_synced_after_unknown
    }
    /// Only after a successful list sync and Ahmed's explicit ack.
    /// Blocked while Submitting (critique 5) and before any sync.
    pub fn acknowledge_unknown(&mut self) -> Result<(), String> {
        self.acknowledge_unknown_busy(false)
    }
    pub fn acknowledge_unknown_busy(&mut self, busy: bool) -> Result<(), String> {
        if busy || self.phase == SubmitPhase::Submitting {
            return Err("التقديم لسه شغال.".into());
        }
        if self.phase != SubmitPhase::Unknown {
            return Err("مفيش نتيجة مجهولة محتاجة تأكيد".into());
        }
        if !self.list_synced_after_unknown {
            return Err("زامِن الطلبات واتأكد من القائمة الأول.".into());
        }
        self.phase = SubmitPhase::Idle;
        self.job_id.clear();
        self.list_synced_after_unknown = false;
        Ok(())
    }
    pub fn cancel_prepared(&mut self) {
        if self.phase == SubmitPhase::Prepared {
            self.phase = SubmitPhase::Idle;
            self.job_id.clear();
        }
    }
}

// ---------------------------------------------------------- persisted data

#[derive(Clone, Debug, PartialEq)]
pub struct PendingSubmit {
    pub job_id: String,
    pub draft: RequestDraft,
    pub started_at: String,
    /// "submitting" while the portal trip runs; if the app dies here,
    /// the outcome is unknown on next launch — never auto-resubmitted.
    pub phase: String,
}

/// Persisted pending cancel (critique 6): written BEFORE the cancel
/// trip with the full target identity, so a crash mid-cancel leaves
/// an honest "unknown, verify" state instead of a silent retry.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingCancel {
    pub job_id: String,
    pub kind: RequestKind,
    pub identity_key: String,
    pub full_key: String,
    pub started_at: String,
    /// "cancelling" | "unknown"
    pub phase: String,
}

impl PendingCancel {
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("jobId", Value::Str(self.job_id.clone())),
            ("kind", Value::Str(self.kind.id().to_string())),
            ("identityKey", Value::Str(self.identity_key.clone())),
            ("fullKey", Value::Str(self.full_key.clone())),
            ("startedAt", Value::Str(self.started_at.clone())),
            ("phase", Value::Str(self.phase.clone())),
        ])
    }
    pub fn from_json(v: &Value) -> Option<PendingCancel> {
        Some(PendingCancel {
            job_id: v.str_or("jobId", "").to_string(),
            kind: RequestKind::from_id(v.str_or("kind", ""))?,
            identity_key: v.str_or("identityKey", "").to_string(),
            full_key: v.str_or("fullKey", "").to_string(),
            started_at: v.str_or("startedAt", "").to_string(),
            phase: v.str_or("phase", "unknown").to_string(),
        })
    }
}

/// Post-cancel verification (critique 6): clicked != cancelled.
/// Verified only when a proven-complete list afterwards shows the
/// target gone or cancelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelVerify {
    VerifiedGone,
    VerifiedCancelled,
    StillPresent,
    /// The after-list was not proven complete — no verdict.
    Unproven,
}

pub fn verify_cancelled(
    target_identity_key: &str,
    after: &[MyRequest],
    after_complete: bool,
) -> CancelVerify {
    if !after_complete {
        return CancelVerify::Unproven;
    }
    match after.iter().find(|r| r.identity_key() == target_identity_key) {
        None => CancelVerify::VerifiedGone,
        Some(r) if is_cancelled_status(&r.status) => CancelVerify::VerifiedCancelled,
        Some(_) => CancelVerify::StillPresent,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RequestsData {
    pub last_sync: String,
    /// Short user-facing error line (never a diagnostic wall).
    pub last_error: String,
    /// Full diagnostic detail behind «تفاصيل» / in the sync log.
    pub last_error_details: String,
    pub balances: Vec<Balance>,
    pub requests: Vec<MyRequest>,
    pub pending: Option<PendingSubmit>,
    /// Pre-submit list snapshot for new-row verification (4).
    pub submit_snapshot: Option<SubmitSnapshot>,
    pub pending_cancel: Option<PendingCancel>,
    /// request key -> date last open-reminder was sent (dedupe)
    pub notified: BTreeMap<String, String>,
}

impl RequestsData {
    /// Begin a submit (critique 5): job_id must be non-empty and no
    /// other submit may be pending. The caller MUST persist this
    /// (save_requests) and check the save result BEFORE sending the
    /// portal job — a failed save means do not submit.
    pub fn begin_submit(
        &mut self,
        job_id: &str,
        draft: RequestDraft,
        started_at: &str,
    ) -> Result<(), String> {
        if job_id.trim().is_empty() {
            return Err("مفيش معرّف عملية — التقديم ما يبدأش.".into());
        }
        if self.pending.is_some() {
            return Err("في تقديم سابق نتيجته مش محسومة — اتأكد منه الأول".into());
        }
        self.submit_snapshot = Some(snapshot_requests(&self.requests, draft.kind, started_at));
        self.pending = Some(PendingSubmit {
            job_id: job_id.to_string(),
            draft,
            started_at: started_at.to_string(),
            phase: "submitting".to_string(),
        });
        Ok(())
    }

    /// Acknowledge an unknown submit (critique 5): only when the
    /// pending phase is unknown, nothing is busy/submitting, and a
    /// list sync succeeded after the unknown outcome.
    pub fn acknowledge_unknown_submit(
        &mut self,
        busy: bool,
        list_synced_after_unknown: bool,
    ) -> Result<(), String> {
        let Some(p) = &self.pending else {
            return Err("مفيش تقديم معلّق".into());
        };
        if busy || p.phase == "submitting" {
            return Err("التقديم لسه شغال.".into());
        }
        if p.phase != "unknown" {
            return Err("حالة التقديم المعلّق مش «مجهولة»".into());
        }
        if !list_synced_after_unknown {
            return Err("زامِن الطلبات واتأكد من القائمة قبل الإقرار".into());
        }
        self.pending = None;
        self.submit_snapshot = None;
        Ok(())
    }

    /// Begin a cancel (critique 6): persist-before-trip, full target
    /// identity, non-empty job_id, one at a time.
    pub fn begin_cancel(
        &mut self,
        job_id: &str,
        target: &MyRequest,
        started_at: &str,
    ) -> Result<(), String> {
        if job_id.trim().is_empty() {
            return Err("مفيش معرّف عملية — الإلغاء ما يبدأش.".into());
        }
        if self.pending_cancel.is_some() {
            return Err("في إلغاء سابق نتيجته مش محسومة — اتأكد منه الأول".into());
        }
        if !target.has_cancel {
            return Err("الطلب ده مفيهوش زر إلغاء ظاهر في القائمة".into());
        }
        self.pending_cancel = Some(PendingCancel {
            job_id: job_id.to_string(),
            kind: target.kind,
            identity_key: target.identity_key(),
            full_key: target.full_key(),
            started_at: started_at.to_string(),
            phase: "cancelling".to_string(),
        });
        Ok(())
    }

    /// Resolve a pending cancel from a post-cancel list read.
    /// Returns the verdict; clears the pending state only on a
    /// proven verdict (gone/cancelled/still-present on a complete
    /// list). Unproven keeps it pending as "unknown".
    pub fn resolve_pending_cancel(
        &mut self,
        after: &[MyRequest],
        after_complete: bool,
    ) -> CancelVerify {
        let Some(pc) = self.pending_cancel.clone() else {
            return CancelVerify::Unproven;
        };
        let verdict = verify_cancelled(&pc.identity_key, after, after_complete);
        match verdict {
            CancelVerify::Unproven => {
                if let Some(p) = self.pending_cancel.as_mut() {
                    p.phase = "unknown".to_string();
                }
            }
            _ => {
                self.pending_cancel = None;
            }
        }
        verdict
    }

    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("lastSync", Value::Str(self.last_sync.clone())),
            ("lastError", Value::Str(self.last_error.clone())),
            (
                "lastErrorDetails",
                Value::Str(self.last_error_details.clone()),
            ),
            (
                "balances",
                Value::Arr(self.balances.iter().map(|b| b.to_json()).collect()),
            ),
            (
                "requests",
                Value::Arr(self.requests.iter().map(|r| r.to_json()).collect()),
            ),
            (
                "pending",
                match &self.pending {
                    Some(p) => Value::obj(vec![
                        ("jobId", Value::Str(p.job_id.clone())),
                        ("draft", p.draft.to_json()),
                        ("startedAt", Value::Str(p.started_at.clone())),
                        ("phase", Value::Str(p.phase.clone())),
                    ]),
                    None => Value::Null,
                },
            ),
            (
                "submitSnapshot",
                match &self.submit_snapshot {
                    Some(s) => s.to_json(),
                    None => Value::Null,
                },
            ),
            (
                "pendingCancel",
                match &self.pending_cancel {
                    Some(c) => c.to_json(),
                    None => Value::Null,
                },
            ),
            (
                "notified",
                Value::Obj(
                    self.notified
                        .iter()
                        .map(|(k, v)| (k.clone(), Value::Str(v.clone())))
                        .collect(),
                ),
            ),
        ])
    }
    pub fn from_json(v: &Value) -> RequestsData {
        let mut d = RequestsData {
            last_sync: v.str_or("lastSync", "").to_string(),
            last_error: v.str_or("lastError", "").to_string(),
            last_error_details: v.str_or("lastErrorDetails", "").to_string(),
            balances: v
                .get("balances")
                .and_then(|b| b.as_arr())
                .map(|a| a.iter().filter_map(Balance::from_json).collect())
                .unwrap_or_default(),
            requests: v
                .get("requests")
                .and_then(|r| r.as_arr())
                .map(|a| a.iter().filter_map(MyRequest::from_json).collect())
                .unwrap_or_default(),
            pending: v.get("pending").and_then(|p| {
                Some(PendingSubmit {
                    job_id: p.str_or("jobId", "").to_string(),
                    draft: RequestDraft::from_json(p.get("draft")?)?,
                    started_at: p.str_or("startedAt", "").to_string(),
                    phase: p.str_or("phase", "submitting").to_string(),
                })
            }),
            submit_snapshot: v
                .get("submitSnapshot")
                .and_then(|s| SubmitSnapshot::from_json(s)),
            pending_cancel: v
                .get("pendingCancel")
                .and_then(|c| PendingCancel::from_json(c)),
            notified: match v.get("notified") {
                Some(Value::Obj(map)) => map
                    .iter()
                    .filter_map(|(k, val)| val.as_str().map(|s| (k.clone(), s.to_string())))
                    .collect(),
                _ => BTreeMap::new(),
            },
        };
        sort_balances(&mut d.balances);
        sort_requests(&mut d.requests);
        d
    }
}

// ---------------------------------------------------------- open reminders

/// One planned open-request reminder + its dedupe key.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenReminder {
    pub id: i32,
    pub title: String,
    pub body: String,
    pub dedupe_key: String,
}

/// Plan open-request reminders WITHOUT marking them sent
/// (critique 25): the caller marks via mark_open_reminders_sent
/// only after actual delivery, or defers them in quiet hours via
/// erp::defer_notification — quiet hours must not burn the reminder.
pub fn plan_open_reminders_unmarked(
    requests: &[MyRequest],
    today: Date,
    threshold_days: i32,
    notified: &BTreeMap<String, String>,
) -> Vec<OpenReminder> {
    let threshold = threshold_days.clamp(1, 60) as i64;
    let mut out = Vec::new();
    for r in requests {
        if !is_open_status(&r.status) {
            continue;
        }
        let basis = r.age_basis(today);
        let age = today.to_epoch_days() - basis.to_epoch_days();
        if age < threshold {
            continue;
        }
        let key = r.identity_key();
        if let Some(last) = notified.get(&key).and_then(|s| Date::parse(s)) {
            if today.to_epoch_days() - last.to_epoch_days() < 7 {
                continue;
            }
        }
        // Stable notification id per request.
        let mut hash: i64 = 9300;
        for b in key.bytes() {
            hash = hash.wrapping_mul(31).wrapping_add(b as i64);
        }
        let id = 9300 + (hash.rem_euclid(400) as i32);
        let date_str = r.date.map(|d| d.to_string()).unwrap_or_default();
        out.push(OpenReminder {
            id,
            title: "طلب لسه مفتوح ⏳".to_string(),
            body: format!(
                "طلب {} بتاريخ {} لسه «{}» من {}.",
                r.title_ar(),
                date_str,
                r.status.trim(),
                crate::core::fmt_days_ar(age)
            ),
            dedupe_key: format!("open-{key}"),
        });
    }
    out
}

/// Mark planned reminders as sent/deferred (dedupe for 7 days).
pub fn mark_open_reminders_sent(
    notified: &mut BTreeMap<String, String>,
    reminders: &[OpenReminder],
    today: Date,
) {
    for r in reminders {
        if let Some(key) = r.dedupe_key.strip_prefix("open-") {
            notified.insert(key.to_string(), today.to_string());
        }
    }
}

/// Compat: plan + mark immediately. Only correct when the caller
/// actually posts now (outside quiet hours).
pub fn plan_open_reminders(
    requests: &[MyRequest],
    today: Date,
    threshold_days: i32,
    notified: &mut BTreeMap<String, String>,
) -> Vec<(i32, String, String)> {
    let planned = plan_open_reminders_unmarked(requests, today, threshold_days, notified);
    mark_open_reminders_sent(notified, &planned, today);
    planned.into_iter().map(|r| (r.id, r.title, r.body)).collect()
}

// ---------------------------------------------------------- quick prefill

#[derive(Clone, Debug, PartialEq)]
pub struct RequestPrefill {
    pub kind: RequestKind,
    pub date: Date,
    pub attendance: String,
    pub location: String,
    pub reason: String,
}

impl RequestPrefill {
    pub fn to_draft(&self, today: Date) -> RequestDraft {
        let mut d = RequestDraft::new(self.kind, today);
        d.date = self.date.to_string();
        if !self.attendance.is_empty() {
            d.attendance = self.attendance.clone();
        }
        d.location = self.location.clone();
        d.reason = self.reason.clone();
        d
    }
}

/// Deficit part → إذن prefill (morning deficit = إذن on بصمة دخول).
pub fn prefill_for_deficit(date: Date, morning: bool) -> RequestPrefill {
    RequestPrefill {
        kind: RequestKind::TimeOff,
        date,
        attendance: if morning { "بصمة دخول" } else { "بصمة خروج" }.to_string(),
        location: String::new(),
        reason: String::new(),
    }
}

/// Missing day → مأمورية (whole day) or إجازة prefill.
pub fn prefill_for_missing(date: Date, kind: RequestKind) -> RequestPrefill {
    RequestPrefill {
        kind,
        date,
        attendance: if kind == RequestKind::BusinessTrip {
            "يوم".to_string()
        } else {
            String::new()
        },
        location: String::new(),
        reason: String::new(),
    }
}

// ================================================================== tests

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> Date {
        Date::new(2026, 12, 20).unwrap()
    }

    const BT_LIST_HTML: &str = r#"<html><body>
      <table id="bt"><thead><tr>
        <th>Business Trip Type</th><th>Attendance State</th><th>Business Trip Date</th>
        <th>Trip Duration</th><th>Location</th><th>Status</th><th>Action</th>
      </tr></thead><tbody>
        <tr><td>مأمورية عمل</td><td>يوم</td><td>2026-12-16</td><td>1.0</td>
            <td>معهد الحوكمة</td><td>فتح</td>
            <td><a href="/hri/en/business_trip_cancel/5">Cancel</a></td></tr>
        <tr><td>مأمورية عمل</td><td>بصمة خروج</td><td>2026-11-02</td><td>3</td>
            <td>مزرعة سيكم</td><td>Approved</td><td></td></tr>
      </tbody></table></body></html>"#;

    const LEAVE_LIST_HTML: &str = r#"<table><thead><tr>
        <th>Leave Type</th><th>Date From/To</th><th>Reason</th><th>Status</th>
      </tr></thead><tbody>
        <tr><td>Annual Leave 15</td><td>2026-12-24 to 2026-12-27</td>
            <td>سفر</td><td>Pending</td></tr>
        <tr><td>Emergency Leave 6</td><td>2026-12-10</td><td></td><td>Approved</td></tr>
      </tbody></table>"#;

    const TIMEOFF_LIST_HTML: &str = r#"<table><thead><tr>
        <th>Time Off Type</th><th>Attendance Type</th><th>Date</th><th>Reason</th><th>Status</th><th>Action</th>
      </tr></thead><tbody>
        <tr><td>إذن راحة</td><td>بصمة دخول</td><td>2026-12-15</td><td>مشوار</td><td>فتح</td>
            <td><button title="إلغاء الطلب">×</button></td></tr>
      </tbody></table>
      <div>إذن راحة — Total 2, Pending 1, Approved 0, Available 1</div>"#;

    #[test]
    fn parse_business_trip_mylist() {
        let rows = parse_mylist_html(RequestKind::BusinessTrip, BT_LIST_HTML, today());
        assert_eq!(rows.len(), 2);
        let r = &rows[0];
        assert_eq!(r.type_text, "مأمورية عمل");
        assert_eq!(r.attendance, "يوم");
        assert_eq!(r.date, Date::new(2026, 12, 16));
        assert_eq!(r.duration, "1.0");
        assert_eq!(r.detail, "معهد الحوكمة");
        assert_eq!(r.status, "فتح");
        assert!(is_open_status(&r.status));
        assert!(r.has_cancel);
        assert_eq!(r.cancel_label, "Cancel");
        assert!(!rows[1].has_cancel);
        assert!(is_approved_status(&rows[1].status));
    }

    #[test]
    fn parse_leave_mylist_range() {
        let rows = parse_mylist_html(RequestKind::Leave, LEAVE_LIST_HTML, today());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].type_text, "Annual Leave 15");
        assert_eq!(rows[0].date, Date::new(2026, 12, 24));
        assert_eq!(rows[0].date_to, Date::new(2026, 12, 27));
        assert_eq!(rows[0].detail, "سفر");
        assert!(is_open_status(&rows[0].status));
        assert_eq!(rows[1].date_to, None);
    }

    #[test]
    fn parse_timeoff_mylist_and_balance_text() {
        let rows = parse_mylist_html(RequestKind::TimeOff, TIMEOFF_LIST_HTML, today());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].attendance, "بصمة دخول");
        assert!(rows[0].has_cancel);
        let balances = parse_balances_text(&strip_tags_text(TIMEOFF_LIST_HTML));
        assert_eq!(balances.len(), 1);
        assert_eq!(balances[0].available, 1);
        assert_eq!(balances[0].total, 2);
        assert_eq!(balances[0].pending, 1);
    }

    #[test]
    fn parse_leave_balances_text() {
        let text = "Annual Leave 15 — 8 Available / 15 Total, 0 Pending \
                    Emergency Leave 6 — 5 Available / 6 Total, 1 Pending \
                    Compensatory Leave — 0 Available / 0 Total, 0 Pending";
        let b = parse_balances_text(text);
        assert_eq!(b.len(), 3);
        assert_eq!(balance_for(&b, "Annual Leave 15").unwrap().available, 8);
        assert_eq!(balance_for(&b, "Emergency Leave 6").unwrap().pending, 1);
        assert_eq!(balance_for(&b, "Compensatory Leave").unwrap().available, 0);
    }

    #[test]
    fn parse_balances_value_shape() {
        let v = json::parse(
            r#"{"Annual Leave 15":{"available":8,"total":15,"pending":0},"إذن راحة":{"total":2,"pending":0,"approved":0,"available":2}}"#,
        )
        .unwrap();
        let b = parse_balances_value(&v);
        assert_eq!(b[0].name, "إذن راحة");
        assert_eq!(b[0].available, 2);
        assert_eq!(b[1].available, 8);
    }

    #[test]
    fn empty_and_no_data_lists() {
        let html = "<table><thead><tr><th>Date</th><th>Status</th></tr></thead>\
                    <tbody><tr><td colspan=\"2\">No data available in table</td></tr></tbody></table>";
        assert!(parse_mylist_html(RequestKind::Leave, html, today()).is_empty());
        assert!(parse_mylist_html(RequestKind::Leave, "<p>hello</p>", today()).is_empty());
    }

    #[test]
    fn headerless_row_heuristics() {
        let html = "<table><tbody><tr><td>إذن راحة</td><td>بصمة خروج</td>\
                    <td>15-12-2026</td><td>فتح</td></tr></tbody></table>";
        let rows = parse_mylist_html(RequestKind::TimeOff, html, today());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].date, Date::new(2026, 12, 15));
        assert_eq!(rows[0].attendance, "بصمة خروج");
        assert!(is_open_status(&rows[0].status));
    }

    #[test]
    fn cancelled_status_is_not_a_cancel_action() {
        let html = "<table><thead><tr><th>Date</th><th>Status</th></tr></thead>\
                    <tbody><tr><td>2026-12-01</td><td>Cancelled</td></tr></tbody></table>";
        let rows = parse_mylist_html(RequestKind::TimeOff, html, today());
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].has_cancel);
        assert!(is_cancelled_status(&rows[0].status));
    }

    #[test]
    fn validate_business_trip_rules() {
        let mut d = RequestDraft::new(RequestKind::BusinessTrip, today());
        // location required
        let v = validate_draft(&d, &[], &[], today());
        assert!(!v.ok());
        d.location = "معهد الحوكمة".into();
        assert!(validate_draft(&d, &[], &[], today()).ok());
        d.duration = "0".into();
        assert!(!validate_draft(&d, &[], &[], today()).ok());
        d.duration = "1".into();
        d.date = "2026-02-30".into();
        assert!(!validate_draft(&d, &[], &[], today()).ok());
        d.date = "2026-12-21".into();
        d.attendance = "نص يوم".into();
        assert!(!validate_draft(&d, &[], &[], today()).ok());
    }

    #[test]
    fn validate_leave_zero_balance_blocker() {
        let balances = vec![Balance {
            name: "Compensatory Leave".into(),
            available: 0,
            total: 0,
            pending: 0,
            approved: -1,
        }];
        let mut d = RequestDraft::new(RequestKind::Leave, today());
        d.type_text = "Compensatory Leave".into();
        let v = validate_draft(&d, &balances, &[], today());
        assert!(!v.ok(), "zero balance must block: {:?}", v.errors);
        // without-pay is never balance-blocked
        d.type_text = "Leave Without Pay".into();
        assert!(validate_draft(&d, &balances, &[], today()).ok());
        // range reversed
        d.date = "2026-12-25".into();
        d.date_to = "2026-12-24".into();
        assert!(!validate_draft(&d, &balances, &[], today()).ok());
        assert_eq!(d.leave_days(), Some(0));
    }

    #[test]
    fn validate_timeoff_rules_and_monthly_warning() {
        let balances = vec![Balance {
            name: "إذن راحة".into(),
            available: 0,
            total: 2,
            pending: 2,
            approved: 0,
        }];
        let d = RequestDraft::new(RequestKind::TimeOff, today());
        assert!(!validate_draft(&d, &balances, &[], today()).ok());
        // local monthly limit warning (balance unknown)
        let existing = parse_mylist_html(
            RequestKind::TimeOff,
            "<table><thead><tr><th>Date</th><th>Status</th></tr></thead><tbody>\
             <tr><td>2026-12-03</td><td>فتح</td></tr>\
             <tr><td>2026-12-10</td><td>Approved</td></tr></tbody></table>",
            today(),
        );
        let v = validate_draft(&d, &[], &existing, today());
        assert!(v.ok());
        assert!(v.warnings.iter().any(|w| w.contains("إذنان")), "{:?}", v.warnings);
        // يوم is not a time-off attendance
        let mut d2 = d.clone();
        d2.attendance = "يوم".into();
        assert!(!validate_draft(&d2, &[], &[], today()).ok());
    }

    #[test]
    fn payload_shapes_match_bridge() {
        let mut bt = RequestDraft::new(RequestKind::BusinessTrip, today());
        bt.location = "معهد الحوكمة".into();
        let p = bt.payload();
        assert_eq!(p.str_or("type", ""), "مأمورية عمل");
        assert_eq!(p.str_or("attendance", ""), "يوم");
        assert_eq!(p.i64_or("duration", 0), 1);

        let mut lv = RequestDraft::new(RequestKind::Leave, today());
        lv.date = "2026-12-24".into();
        assert_eq!(lv.payload().str_or("dateTo", ""), "2026-12-24");
        lv.date_to = "2026-12-27".into();
        assert_eq!(lv.leave_days(), Some(4));

        let to = RequestDraft::new(RequestKind::TimeOff, today());
        assert_eq!(to.payload().str_or("type", ""), "إذن راحة");
    }

    #[test]
    fn prepare_result_ok_and_blockers() {
        let d = RequestDraft::new(RequestKind::TimeOff, today());
        let ok = parse_prepare_result(
            r#"{"ok":true,"stage":"filled","submitted":false,"steps":[],"mismatches":[],"blockers":[],
                "readback":{"type":{"value":"rest","text":"إذن راحة"},"attendance":{"value":"in","text":"بصمة دخول"},"date":{"value":"2026-12-20","text":""}},
                "balances":{"إذن راحة":{"total":2,"pending":0,"approved":0,"available":2}}}"#,
            &d,
        );
        assert!(ok.ok, "{:?}", ok.blockers);
        assert_eq!(ok.readback_lines.len(), 3);
        assert_eq!(ok.balances[0].available, 2);

        let blocked = parse_prepare_result(
            r#"{"ok":false,"stage":"filled","steps":[{"field":"attendance","ok":false,"error":"OPTION_NOT_FOUND"}],
                "mismatches":[{"field":"date"}],"blockers":[{"key":"x","label":"حقل غريب","type":"text"}]}"#,
            &d,
        );
        assert!(!blocked.ok);
        assert_eq!(blocked.blockers.len(), 3);

        let login = parse_prepare_result(r#"{"ok":false,"error":"LOGIN_PAGE"}"#, &d);
        assert!(login.login_required && !login.ok);

        let zero = parse_prepare_result(
            r#"{"ok":false,"stage":"balance","error":"PERMISSION_BALANCE_EXHAUSTED"}"#,
            &d,
        );
        assert!(!zero.ok && zero.blockers[0].contains("صفر"));
    }

    #[test]
    fn submit_guard_one_time_and_unknown() {
        let mut g = SubmitGuard::default();
        assert!(g.confirm().is_err(), "no confirm before prepare");
        g.mark_prepared("job1").unwrap();
        assert!(g.mark_prepared("job2").is_err());
        g.confirm().unwrap();
        assert!(g.confirm().is_err(), "double-tap must not re-submit");
        g.mark_outcome(SubmitOutcome::Unknown);
        assert!(!g.can_prepare(), "unknown blocks new prepare");
        assert!(g.confirm().is_err());
        // Critique 5: ack before a successful list sync is blocked.
        assert!(g.acknowledge_unknown().is_err());
        assert!(!g.can_acknowledge_unknown(false));
        g.mark_list_synced();
        assert!(g.can_acknowledge_unknown(false));
        assert!(!g.can_acknowledge_unknown(true), "busy blocks ack");
        g.acknowledge_unknown().unwrap();
        assert!(g.can_prepare());

        let mut g2 = SubmitGuard::default();
        g2.mark_prepared("j").unwrap();
        g2.cancel_prepared();
        assert!(g2.confirm().is_err());
        g2.mark_prepared("j").unwrap();
        g2.confirm().unwrap();
        g2.mark_outcome(SubmitOutcome::Verified);
        assert!(g2.can_prepare());
    }

    #[test]
    fn merge_preserves_first_seen_and_other_kinds() {
        let old = parse_mylist_html(RequestKind::BusinessTrip, BT_LIST_HTML, Date::new(2026, 12, 17).unwrap());
        let mut old_all = old.clone();
        old_all.extend(parse_mylist_html(RequestKind::Leave, LEAVE_LIST_HTML, today()));
        let fresh = parse_mylist_html(RequestKind::BusinessTrip, BT_LIST_HTML, today());
        let merged = merge_requests(&old_all, fresh, &[RequestKind::BusinessTrip]);
        assert_eq!(merged.len(), 4);
        let bt = merged
            .iter()
            .find(|r| r.kind == RequestKind::BusinessTrip && r.date == Date::new(2026, 12, 16))
            .unwrap();
        assert_eq!(bt.first_seen, Date::new(2026, 12, 17).unwrap());
    }

    #[test]
    fn find_submitted_matches_date_and_type() {
        let rows = parse_mylist_html(RequestKind::BusinessTrip, BT_LIST_HTML, today());
        let mut d = RequestDraft::new(RequestKind::BusinessTrip, today());
        d.date = "2026-12-16".into();
        d.attendance = "يوم".into();
        d.location = "معهد الحوكمة".into();
        assert!(find_submitted(&rows, &d).is_some());
        d.date = "2026-12-17".into();
        assert!(find_submitted(&rows, &d).is_none());
        d.date = "2026-12-16".into();
        d.attendance = "بصمة دخول".into();
        assert!(find_submitted(&rows, &d).is_none());
    }

    #[test]
    fn open_reminders_threshold_and_dedupe() {
        let rows = parse_mylist_html(RequestKind::BusinessTrip, BT_LIST_HTML, today());
        // مأمورية 2026-12-16 open; today 12-20 => age 4 >= 3
        let mut notified = BTreeMap::new();
        let notes = plan_open_reminders(&rows, today(), 3, &mut notified);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].2.contains("مأمورية"));
        // deduped same day / within a week
        assert!(plan_open_reminders(&rows, today(), 3, &mut notified).is_empty());
        assert!(plan_open_reminders(&rows, today().add_days(6), 3, &mut notified).is_empty());
        assert_eq!(
            plan_open_reminders(&rows, today().add_days(7), 3, &mut notified).len(),
            1
        );
        // threshold not reached
        let mut n2 = BTreeMap::new();
        assert!(plan_open_reminders(&rows, today(), 30, &mut n2).is_empty());
    }

    #[test]
    fn requests_data_roundtrip() {
        let mut data = RequestsData {
            last_sync: "2026-12-20 21:00:00".into(),
            balances: parse_balances_text("إذن راحة — Total 2, Pending 0, Approved 0, Available 2"),
            requests: parse_mylist_html(RequestKind::TimeOff, TIMEOFF_LIST_HTML, today()),
            pending: Some(PendingSubmit {
                job_id: "job-1".into(),
                draft: RequestDraft::new(RequestKind::TimeOff, today()),
                started_at: "2026-12-20 21:05:00".into(),
                phase: "submitting".into(),
            }),
            ..Default::default()
        };
        data.notified.insert("k".into(), "2026-12-20".into());
        let back = RequestsData::from_json(&data.to_json());
        assert_eq!(back, data);
    }

    #[test]
    fn mylist_result_json_shape() {
        let v = json::parse(
            r#"{"ok":true,"kind":"leave","url":"https://erp.hu.edu.eg/hri/en/leave_mylist",
                "headers":["Leave Type","Date From/To","Status"],
                "rows":[{"cells":["Annual Leave 15","2026-12-24 to 2026-12-27","فتح"],
                         "actions":[{"text":"Cancel","href":"/x"}]}],
                "complete":true,"totalRows":1,"pageInfo":"Showing 1 to 1 of 1 entries",
                "balances":{"Annual Leave 15":{"available":8,"total":15,"pending":1}}}"#,
        )
        .unwrap();
        let (kind, rows, balances) = parse_mylist_result(&v, today()).unwrap();
        assert_eq!(kind, RequestKind::Leave);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].has_cancel);
        assert_eq!(balances[0].pending, 1);
        let login = json::parse(r#"{"ok":false,"kind":"leave","error":"LOGIN_PAGE"}"#).unwrap();
        assert!(parse_mylist_result(&login, today()).is_err());
    }

    #[test]
    fn empty_or_partial_list_never_wipes_a_kind() {
        // Critique 3.
        let old = parse_mylist_html(RequestKind::Leave, LEAVE_LIST_HTML, today());
        assert_eq!(old.len(), 2);
        // Empty read, no proof: incomplete -> union keeps everything.
        let v = json::parse(
            r#"{"ok":true,"kind":"leave","url":"https://erp.hu.edu.eg/hri/en/leave_mylist",
                "headers":["Leave Type","Date From/To","Status"],"rows":[]}"#,
        )
        .unwrap();
        let read = parse_mylist_read(&v, today()).unwrap();
        assert!(!read.complete);
        assert_eq!(merge_requests_safe(&old, &read).len(), 2);
        // Compat wrapper refuses it outright (replace-on-Ok is safe).
        assert!(parse_mylist_result(&v, today()).is_err());
        // Partial read (total 5, one row): union, old rows kept.
        let v = json::parse(
            r#"{"ok":true,"kind":"leave","url":"https://erp.hu.edu.eg/hri/en/leave_mylist",
                "headers":["Leave Type","Date From/To","Reason","Status"],
                "rows":[{"cells":["Annual Leave 15","2026-12-24 to 2026-12-27","سفر","Approved"],"actions":[]}],
                "complete":false,"totalRows":5,"pageInfo":"Showing 1 to 1 of 5 entries"}"#,
        )
        .unwrap();
        let read = parse_mylist_read(&v, today()).unwrap();
        assert!(!read.complete);
        let merged = merge_requests_safe(&old, &read);
        assert_eq!(merged.len(), 2, "partial union keeps unmatched old rows");
        // The matched row updated its status.
        assert!(merged.iter().any(|r| r.status == "Approved"));
        // Wrong table identity: headers prove nothing.
        let v = json::parse(
            r#"{"ok":true,"kind":"leave","headers":["Name","Value"],"rows":[],"complete":true,"totalRows":0}"#,
        )
        .unwrap();
        let read = parse_mylist_read(&v, today()).unwrap();
        assert!(!read.table_identified && !read.complete);
        assert_eq!(merge_requests_safe(&old, &read).len(), 2);
        // Wrong URL for the kind: hard error.
        let v = json::parse(
            r#"{"ok":true,"kind":"leave","url":"https://erp.hu.edu.eg/hri/en/time_off_mylist",
                "headers":["Leave Type","Date From/To","Status"],"rows":[],"complete":true,"totalRows":0}"#,
        )
        .unwrap();
        assert!(parse_mylist_read(&v, today()).is_err());
        // Proven-empty list DOES replace (legitimately zero requests).
        let v = json::parse(
            r#"{"ok":true,"kind":"leave","url":"https://erp.hu.edu.eg/hri/en/leave_mylist",
                "headers":["Leave Type","Date From/To","Status"],
                "rows":[{"cells":["No data available in table"],"actions":[]}],
                "complete":true,"totalRows":0,"pageInfo":"Showing 0 to 0 of 0 entries"}"#,
        )
        .unwrap();
        let read = parse_mylist_read(&v, today()).unwrap();
        assert!(read.complete, "{:?}", read.reasons);
        assert!(merge_requests_safe(&old, &read).is_empty());
    }

    #[test]
    fn state_header_and_arabic_headers_identify_lists() {
        // v2.6.1 regression (Ahmed screenshot 21 Dec): portal uses
        // "State" (fixture-proven on check-in table), not "Status";
        // identity must accept it for all three kinds, EN and AR.
        let cases = [
            (RequestKind::BusinessTrip, "businessTrip",
             "[\"Business Trip Type\",\"Attendance State\",\"Business Trip Date\",\"Trip Duration\",\"Location\",\"State\",\"Action\"]",
             "[\"مأمورية عمل\",\"يوم\",\"2026-12-16\",\"1.0\",\"معهد الحوكمة\",\"فتح\",\"\"]"),
            (RequestKind::Leave, "leave",
             "[\"Leave Type\",\"Date From/To\",\"Reason\",\"State\",\"Action\"]",
             "[\"Annual Leave 15\",\"2026-12-24\",\"سفر\",\"فتح\",\"\"]"),
            (RequestKind::TimeOff, "timeOff",
             "[\"Time Off Type\",\"Attendance Type\",\"Date\",\"Reason\",\"State\",\"Action\"]",
             "[\"إذن راحة\",\"بصمة خروج\",\"2026-12-17\",\"مشوار\",\"فتح\",\"\"]"),
            (RequestKind::Leave, "leave",
             "[\"نوع الإجازة\",\"التاريخ\",\"السبب\",\"الحالة\"]",
             "[\"Annual Leave 15\",\"2026-12-24\",\"سفر\",\"فتح\"]"),
        ];
        for (kind, id, headers, cells) in cases {
            let v = json::parse(&format!(
                r#"{{"ok":true,"kind":"{id}","url":"https://erp.hu.edu.eg{}",
                    "headers":{headers},
                    "rows":[{{"cells":{cells},"actions":[]}}],
                    "complete":true,"totalRows":1,
                    "pageInfo":"Showing 1 to 1 of 1 entries",
                    "diagnostics":{{"path":"{}","tableCount":1,
                      "headers":{headers},"rowCount":1,
                      "pageInfo":"Showing 1 to 1 of 1 entries"}}}}"#,
                kind.list_path(),
                kind.list_path()
            ))
            .unwrap();
            let read = parse_mylist_read(&v, today()).unwrap();
            assert!(read.table_identified, "{kind:?} {:?}", read.reasons);
            assert!(read.complete, "{kind:?} {:?}", read.reasons);
            assert_eq!(read.rows.len(), 1);
            assert!(read.diagnostics.contains("عناوين"), "{}", read.diagnostics);
        }
        // "Total" header must not be read as a date column.
        assert_eq!(header_field("Total"), None);
        assert_eq!(header_field("State"), Some("status"));
    }

    #[test]
    fn simple_datatables_empty_list_is_proven_empty() {
        // simple-datatables placeholder is "No entries found".
        let v = json::parse(
            r#"{"ok":true,"kind":"timeOff",
                "url":"https://erp.hu.edu.eg/hri/en/time_off_mylist",
                "headers":["Time Off Type","Attendance Type","Date","State"],
                "rows":[{"cells":["No entries found"],"actions":[]}],
                "complete":true,"totalRows":0,
                "pageInfo":"Showing 0 to 0 of 0 entries"}"#,
        )
        .unwrap();
        let read = parse_mylist_read(&v, today()).unwrap();
        assert!(read.complete, "{:?}", read.reasons);
        assert!(read.rows.is_empty());
    }

    #[test]
    fn submit_verification_requires_new_row() {
        // Critique 4: old identical request must not verify.
        let rows = parse_mylist_html(RequestKind::BusinessTrip, BT_LIST_HTML, today());
        let mut draft = RequestDraft::new(RequestKind::BusinessTrip, today());
        draft.date = "2026-12-16".into();
        draft.attendance = "يوم".into();
        draft.duration = "1".into();
        draft.location = "معهد الحوكمة".into();
        let snapshot = snapshot_requests(&rows, draft.kind, "2026-12-20 21:00:00");
        // Same list after a failed submit: NOT verified.
        assert!(find_new_submitted(&rows, &draft, &snapshot).is_none());
        // Status change on the old row: still not a new row.
        let mut changed = rows.clone();
        changed[0].status = "Approved".into();
        assert!(find_new_submitted(&changed, &draft, &snapshot).is_none());
        // A genuinely new identical row (count exceeds snapshot): verified.
        let mut with_new = rows.clone();
        with_new.push(rows[0].clone());
        assert!(find_new_submitted(&with_new, &draft, &snapshot).is_some());
        // Wrong duration/location/end-date never match.
        let mut wrong = draft.clone();
        wrong.location = "مكان تاني".into();
        assert!(find_new_submitted(&with_new, &wrong, &snapshot).is_none());
        wrong = draft.clone();
        wrong.duration = "2".into();
        assert!(find_new_submitted(&with_new, &wrong, &snapshot).is_none());
        // Leave end date must match.
        let leave_rows = parse_mylist_html(RequestKind::Leave, LEAVE_LIST_HTML, today());
        let mut lv = RequestDraft::new(RequestKind::Leave, today());
        lv.date = "2026-12-24".into();
        lv.date_to = "2026-12-26".into(); // list says to 27
        lv.reason = "سفر".into();
        let snap = snapshot_requests(&[], lv.kind, "t");
        assert!(find_new_submitted(&leave_rows, &lv, &snap).is_none());
        lv.date_to = "2026-12-27".into();
        assert!(find_new_submitted(&leave_rows, &lv, &snap).is_some());
    }

    #[test]
    fn unknown_submit_guard_backend() {
        // Critique 5: job_id persisted before submit; ack blocked
        // while submitting / before sync.
        let mut data = RequestsData::default();
        data.requests = parse_mylist_html(RequestKind::TimeOff, TIMEOFF_LIST_HTML, today());
        let draft = RequestDraft::new(RequestKind::TimeOff, today());
        assert!(data.begin_submit("", draft.clone(), "t").is_err(), "empty job_id");
        data.begin_submit("job-9", draft.clone(), "2026-12-20 21:00:00").unwrap();
        assert_eq!(data.pending.as_ref().unwrap().job_id, "job-9");
        assert!(data.submit_snapshot.is_some(), "snapshot taken pre-submit");
        assert!(data.begin_submit("job-10", draft.clone(), "t").is_err(), "one at a time");
        // Ack while submitting: blocked.
        assert!(data.acknowledge_unknown_submit(false, true).is_err());
        assert!(data.acknowledge_unknown_submit(true, true).is_err());
        // Unknown but no sync yet: blocked.
        data.pending.as_mut().unwrap().phase = "unknown".into();
        assert!(data.acknowledge_unknown_submit(false, false).is_err());
        // Unknown + synced + not busy: allowed, clears snapshot.
        data.acknowledge_unknown_submit(false, true).unwrap();
        assert!(data.pending.is_none() && data.submit_snapshot.is_none());
        // Guard restore: empty-job pending = Unknown, never Idle.
        let p = PendingSubmit {
            job_id: String::new(),
            draft: draft.clone(),
            started_at: "t".into(),
            phase: "submitting".into(),
        };
        assert_eq!(SubmitGuard::from_pending(&p).phase, SubmitPhase::Unknown);
        let mut g = SubmitGuard::default();
        assert!(g.mark_prepared("").is_err());
        g.mark_prepared("job-1").unwrap();
        g.confirm().unwrap();
        assert!(g.acknowledge_unknown_busy(false).is_err(), "ack while submitting");
    }

    #[test]
    fn cancel_pending_state_and_post_verify() {
        // Critique 6.
        let rows = parse_mylist_html(RequestKind::BusinessTrip, BT_LIST_HTML, today());
        let target = rows[0].clone();
        assert!(target.has_cancel);
        // Match payload carries the full row incl. status.
        let payload = target.cancel_match_payload();
        assert_eq!(payload.str_or("status", ""), "فتح");
        assert_eq!(payload.str_or("date", ""), "2026-12-16");
        assert_eq!(payload.str_or("duration", ""), "1.0");
        let mut data = RequestsData::default();
        data.requests = rows.clone();
        assert!(data.begin_cancel("", &target, "t").is_err());
        data.begin_cancel("job-c1", &target, "2026-12-20 21:00:00").unwrap();
        // Roundtrip through JSON (persisted before the trip).
        let back = RequestsData::from_json(&data.to_json());
        assert_eq!(back.pending_cancel, data.pending_cancel);
        // Unproven after-list: no verdict, stays pending as unknown.
        assert_eq!(data.resolve_pending_cancel(&rows, false), CancelVerify::Unproven);
        assert_eq!(data.pending_cancel.as_ref().unwrap().phase, "unknown");
        // Complete list still containing it open: still present.
        assert_eq!(data.resolve_pending_cancel(&rows, true), CancelVerify::StillPresent);
        assert!(data.pending_cancel.is_none());
        // Gone from a complete list: verified.
        data.begin_cancel("job-c2", &target, "t").unwrap();
        let after: Vec<MyRequest> = rows[1..].to_vec();
        assert_eq!(data.resolve_pending_cancel(&after, true), CancelVerify::VerifiedGone);
        // Present but cancelled status: verified.
        data.begin_cancel("job-c3", &target, "t").unwrap();
        let mut cancelled = rows.clone();
        cancelled[0].status = "Cancelled".into();
        assert_eq!(
            data.resolve_pending_cancel(&cancelled, true),
            CancelVerify::VerifiedCancelled
        );
    }

    #[test]
    fn open_reminders_unmarked_until_delivered() {
        // Critique 25: planning must not burn the reminder.
        let rows = parse_mylist_html(RequestKind::BusinessTrip, BT_LIST_HTML, today());
        let mut notified = BTreeMap::new();
        let planned = plan_open_reminders_unmarked(&rows, today(), 3, &notified);
        assert_eq!(planned.len(), 1);
        assert!(notified.is_empty(), "not marked before delivery/deferral");
        // Planning again (e.g. quiet hours) still yields it.
        assert_eq!(plan_open_reminders_unmarked(&rows, today(), 3, &notified).len(), 1);
        mark_open_reminders_sent(&mut notified, &planned, today());
        assert!(plan_open_reminders_unmarked(&rows, today(), 3, &notified).is_empty());
    }

    #[test]
    fn prefill_defaults() {
        let p = prefill_for_deficit(Date::new(2026, 12, 18).unwrap(), true);
        let d = p.to_draft(today());
        assert_eq!(d.kind, RequestKind::TimeOff);
        assert_eq!(d.attendance, "بصمة دخول");
        assert_eq!(d.date, "2026-12-18");
        let m = prefill_for_missing(Date::new(2026, 12, 17).unwrap(), RequestKind::BusinessTrip);
        assert_eq!(m.to_draft(today()).attendance, "يوم");
    }

    #[test]
    fn month_register_groups_and_clips() {
        let mk = |kind, date: &str, to: &str, status: &str| MyRequest {
            kind, type_text: String::new(), attendance: String::new(),
            date: Date::parse(date), date_to: Date::parse(to),
            duration: String::new(), status: status.into(), detail: String::new(),
            created: None, first_seen: today(), has_cancel: false,
            cancel_label: String::new(), raw_cells: vec![],
        };
        let reqs = vec![
            mk(RequestKind::Leave, "2026-12-30", "2027-01-02", "Approved"),
            mk(RequestKind::BusinessTrip, "2026-12-10", "", "فتح"),
            mk(RequestKind::TimeOff, "2026-12-05", "", "Approved"),
            mk(RequestKind::TimeOff, "2026-11-05", "", "Approved"),
            mk(RequestKind::Leave, "", "", "Approved"),
        ];
        let reg = month_register(&reqs, (Date::parse("2026-12-01").unwrap(), Date::parse("2026-12-31").unwrap()));
        assert_eq!(reg.total_in_period(), 3);
        assert_eq!(reg.leaves.days_in_period, 2); // clipped 30-31 Dec
        assert_eq!(reg.leaves.approved, 1);
        assert_eq!(reg.trips.open, 1);
        assert_eq!(reg.permissions.rows.len(), 1);
        assert_eq!(reg.undated, 1);
        assert_eq!(reg.total_synced, 5);
    }
}
