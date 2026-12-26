//! ERP sync logic (Rust): portal extraction-result parsing, check-in
//! HTML parsing (fixture-tested port of the browser_extract.js
//! strategies), event merging, honest sync application, missing-day
//! detection, checkout-reminder scheduling, quiet hours, update check.
//! Kotlin only hosts the portal WebView / alarms / HTTP fetch and
//! exchanges JSON files with this logic (see README bridge design).

use crate::core::*;
use crate::json::{self, Value};
use crate::store::{DeferredNotification, DiagEntry, Store};
use std::collections::{BTreeMap, BTreeSet};

pub const ERP_LOGIN_URL: &str = "https://erp.hu.edu.eg/hri/en/login";
pub const ERP_CHECKIN_URL: &str = "https://erp.hu.edu.eg/hri/en/check_in_out";
pub const VERSION_URL: &str = "https://raw.githubusercontent.com/ahmed15500/basmety/main/version.json";
pub const HOLIDAYS_URL: &str =
    "https://www.presidency.eg/ar/%D9%85%D8%B5%D8%B1/%D8%A7%D9%84%D8%B9%D8%B7%D9%84%D8%A7%D8%AA-%D8%A7%D9%84%D8%B1%D8%B3%D9%8A%D9%85%D9%8A%D8%A9/";
pub const VERSION_CODE: i64 = 43;
pub const VERSION_NAME: &str = "2.10.8";

// ------------------------------------------------------------ Cairo time

/// Africa/Cairo UTC offset in minutes for an epoch second.
/// Egypt: UTC+2, DST UTC+3 from the last Friday of April to the last
/// Thursday of October (reintroduced 2023). Pure rule so it is
/// unit-testable; the device is in Egypt.
pub fn cairo_offset_minutes(epoch_secs: i64) -> i64 {
    // Estimate the local year with +2, then refine against DST bounds.
    let approx_days = (epoch_secs + 2 * 3600).div_euclid(86400);
    let year = Date::from_epoch_days(approx_days).year;
    let dst_start = last_weekday_of_month(year, 4, 4); // last Friday of April
    let dst_end = last_weekday_of_month(year, 10, 3); // last Thursday of October
    // DST starts 00:00 local (+2) on dst_start, ends 24:00 local (+3) on dst_end.
    let start_epoch = dst_start.to_epoch_days() * 86400 - 2 * 3600;
    let end_epoch = (dst_end.to_epoch_days() + 1) * 86400 - 3 * 3600;
    if epoch_secs >= start_epoch && epoch_secs < end_epoch {
        180
    } else {
        120
    }
}

fn last_weekday_of_month(year: i32, month: u32, weekday: u32) -> Date {
    let dim = Date::days_in_month(year, month);
    let mut d = Date { year, month, day: dim };
    while d.weekday() != weekday {
        d = d.add_days(-1);
    }
    d
}

/// (date, minutes since midnight, seconds) in Cairo for an epoch second.
pub fn cairo_now(epoch_secs: i64) -> (Date, Minutes, i64) {
    let local = epoch_secs + cairo_offset_minutes(epoch_secs) * 60;
    let days = local.div_euclid(86400);
    let secs = local.rem_euclid(86400);
    (Date::from_epoch_days(days), (secs / 60) as Minutes, secs % 60)
}

/// Epoch milliseconds for a Cairo local date+time (for AlarmManager).
pub fn cairo_epoch_ms(date: Date, minutes: Minutes) -> i64 {
    // Solve offset by trying both: pick the offset consistent with result.
    let local_secs = date.to_epoch_days() * 86400 + minutes as i64 * 60;
    for off in [180i64, 120] {
        let epoch = local_secs - off * 60;
        if cairo_offset_minutes(epoch) == off {
            return epoch * 1000;
        }
    }
    (local_secs - 120 * 60) * 1000
}

pub fn fmt_datetime(date: Date, minutes: Minutes) -> String {
    format!("{date} {}", fmt_hm(minutes))
}

/// Friendly Arabic last-sync: «النهاردة 12:22 ص» / «امبارح 9:35 م» /
/// «21 ديسمبر 12:22 ص» (v2.6; was «2026-12-21 12:22 ص»).
pub fn fmt_last_sync_rel(raw: &str, today: Date) -> String {
    if raw.trim().is_empty() {
        return "لسه".to_string();
    }
    let Some(date) = Date::parse(raw) else { return raw.to_string() };
    let Some(mins) = parse_hm(raw) else { return raw.to_string() };
    let h24 = mins / 60;
    let h12 = if h24 % 12 == 0 { 12 } else { h24 % 12 };
    let ampm = if h24 < 12 { "ص" } else { "م" };
    let time = format!("{}:{:02} {}", h12, mins % 60, ampm);
    if date == today {
        format!("النهاردة {time}")
    } else if date == today.add_days(-1) {
        format!("امبارح {time}")
    } else if date.year == today.year {
        format!("{} {} {time}", date.day, MONTHS_AR[(date.month - 1) as usize])
    } else {
        format!("{} {} {} {time}", date.day, MONTHS_AR[(date.month - 1) as usize], date.year)
    }
}

pub fn fmt_last_sync_ar(raw: &str) -> String {
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    fmt_last_sync_rel(raw, cairo_now(epoch).0)
}

/// v2.6: success/info messages become a small auto-dismissing toast;
/// only errors / unknown-result states keep a dismissible card
/// (Ahmed: «وليه دي بتظهر» about the huge black sync-success card).
pub fn is_error_message(msg: &str) -> bool {
    [
        "فشل", "خطأ", "انتهت", "مش معروف", "غير معروف", "تعذّر", "تعذر",
        "ما قدرناش", "مقدرناش", "رفض", "غير متاح", "مش واضح", "تحذير", "جزئية",
        "انتبه", "لازم تتأكد", "ما اتقدّمش", "ما اتقدمش", "مشكلة",
    ]
    .iter()
    .any(|k| msg.contains(k))
}

// ------------------------------------------------------------ events

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Punch {
    In,
    Out,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PunchEvent {
    pub date: Date,
    pub minutes: Minutes,
    pub seconds: i32,
    pub punch: Punch,
}

impl PunchEvent {
    fn key(&self) -> (i64, i32, &'static str) {
        (
            self.date.to_epoch_days(),
            self.minutes * 60 + self.seconds,
            match self.punch {
                Punch::In => "IN",
                Punch::Out => "OUT",
            },
        )
    }
}

/// Normalize Arabic-Indic (٠-٩) and Eastern Arabic (۰-۹) digits to ASCII,
/// exactly like browser_extract.js normalizeDigits().
pub fn normalize_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{660}'..='\u{669}' => char::from_digit(c as u32 - 0x660, 10).unwrap(),
            '\u{6F0}'..='\u{6F9}' => char::from_digit(c as u32 - 0x6F0, 10).unwrap(),
            c => c,
        })
        .collect()
}

/// Parse one "yyyy-MM-dd HH:mm:ss" (or T separator) punch timestamp.
pub fn parse_punch_datetime(s: &str) -> Option<(Date, Minutes, i32)> {
    let s = normalize_digits(s.trim());
    let date = Date::parse(&s)?;
    let time_part = s.rsplit([' ', 'T']).next()?;
    let mut it = time_part.split(':');
    let h: i32 = it.next()?.parse().ok()?;
    let m: i32 = it.next()?.parse().ok()?;
    let sec: i32 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
    if !(0..24).contains(&h) || !(0..60).contains(&m) || !(0..60).contains(&sec) {
        return None;
    }
    Some((date, h * 60 + m, sec))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExtractResult {
    pub events: Vec<PunchEvent>,
    pub pages: i64,
    pub per_page: Vec<i64>,
    pub sources: Vec<String>,
    pub error: Option<String>, // "login" | other message
    /// Bridge completeness proof (critique 1): Some(true) only when
    /// the bridge exhausted pagination / matched the table total.
    /// None = unproven (old bridge) — treated as partial, never full.
    pub complete: Option<bool>,
    pub truncated: bool,
    /// Table total from DataTables pageInfo, when the bridge saw it.
    pub total_rows: Option<i64>,
    pub pages_expected: Option<i64>,
    pub incomplete_reasons: Vec<String>,
    /// v2.8.3 portal month filters (Ahmed: fingerprints/requests are
    /// filtered by current month / past month / today; a custom
    /// period spans two calendar months, so sync must drive ALL
    /// three). Empty = old bridge that never drove filters.
    pub filters: Vec<FilterRead>,
}

/// One portal filter read (current month / past month / today).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilterRead {
    pub id: String, // "current" | "past" | "today"
    pub found: bool,
    pub driven: bool,
    pub total_rows: Option<i64>,
    pub distinct_events: i64,
}

/// Sync completeness (critique 1): a partial read is merged but is
/// NOT a full success — it must not stamp last-full-sync, clear the
/// error, or drive missing-day detection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncCompleteness {
    Complete,
    Partial,
    Failed,
}

impl SyncCompleteness {
    pub fn id(self) -> &'static str {
        match self {
            SyncCompleteness::Complete => "complete",
            SyncCompleteness::Partial => "partial",
            SyncCompleteness::Failed => "failed",
        }
    }
}

/// Assess completeness from the bridge proof + cross-checks. The
/// bridge flag is verified, not trusted blindly: a claimed-complete
/// read whose table total exceeds the events read is partial.
pub fn assess_completeness(result: &ExtractResult) -> (SyncCompleteness, Vec<String>) {
    if result.error.as_deref() == Some("login") || result.events.is_empty() {
        return (SyncCompleteness::Failed, vec!["مفيش بصمات مقروءة".to_string()]);
    }
    let mut reasons: Vec<String> = result.incomplete_reasons.clone();
    if let Some(err) = &result.error {
        reasons.push(format!("القراءة رجعت بملحوظة: {err}"));
    }
    if result.truncated {
        reasons.push("القراءة وقفت قبل آخر صفحة".to_string());
    }
    if let Some(total) = result.total_rows {
        if total > result.events.len() as i64 {
            reasons.push(format!(
                "الجدول فيه {total} صف واتقرا {} بصمة بس",
                result.events.len()
            ));
        }
    }
    if let Some(expected) = result.pages_expected {
        if expected > result.pages {
            reasons.push(format!("اتقرت {} صفحة من {expected}", result.pages));
        }
    }
    // v2.8.3: full sync requires all three portal month filters
    // driven successfully — a custom period spans two calendar
    // months, so one filter alone can never prove completeness.
    if result.filters.is_empty() {
        reasons.push("فلاتر الشهر ما اتقرتش كلها".to_string());
    } else {
        for want in ["current", "past", "today"] {
            match result.filters.iter().find(|f| f.id == want) {
                None => reasons.push(format!("فلتر {want} ما اتقراش")),
                Some(f) if !f.found || !f.driven => {
                    reasons.push(format!("فلتر {want} ما اتفعّلش في البوابة"))
                }
                Some(f) => {
                    if let Some(t) = f.total_rows {
                        if t > f.distinct_events {
                            reasons.push(format!(
                                "فلتر {want}: الجدول فيه {t} صف واتقرا {} بس",
                                f.distinct_events
                            ));
                        }
                    }
                }
            }
        }
    }
    match result.complete {
        Some(true) if reasons.is_empty() => (SyncCompleteness::Complete, reasons),
        Some(true) => (SyncCompleteness::Partial, reasons),
        Some(false) => {
            if reasons.is_empty() {
                reasons.push("القراءة مش كاملة".to_string());
            }
            (SyncCompleteness::Partial, reasons)
        }
        None => {
            // No bridge proof: only a matching table total proves it.
            if reasons.is_empty()
                && result.total_rows.map(|t| t == result.events.len() as i64).unwrap_or(false)
            {
                (SyncCompleteness::Complete, reasons)
            } else {
                if reasons.is_empty() {
                    reasons.push("مش كل الصفحات اتقرت".to_string());
                }
                (SyncCompleteness::Partial, reasons)
            }
        }
    }
}

/// Parse a DataTables pageInfo line ("Showing 1 to 10 of 57 entries")
/// into (shown_to, total). Arabic-Indic digits normalized first.
pub fn parse_page_info(info: &str) -> Option<(i64, i64)> {
    let t = normalize_digits(info);
    let nums: Vec<i64> = t
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<i64>().ok())
        .collect();
    // "Showing X to Y of Z entries" (maybe + filtered count after).
    if nums.len() >= 3 && t.to_lowercase().contains("showing") {
        return Some((nums[1], nums[2]));
    }
    None
}

/// Parse the JSON payload browser_extract.js hands to BasmetyBridge.done:
/// {"events":[[datetime,state],...],"pages":N,"perPage":[...],"error":null|"login"|msg}
pub fn parse_extract_result(payload: &str) -> ExtractResult {
    let mut out = ExtractResult::default();
    let Some(v) = json::parse(payload) else {
        out.error = Some("نتيجة القراءة مش مفهومة".to_string());
        return out;
    };
    if let Some(arr) = v.get("events").and_then(|e| e.as_arr()) {
        for pair in arr {
            let Some(pair) = pair.as_arr() else { continue };
            if pair.len() < 2 {
                continue;
            }
            let (Some(dt), Some(st)) = (pair[0].as_str(), pair[1].as_str()) else { continue };
            let punch = match st.trim().to_ascii_uppercase().as_str() {
                "IN" => Punch::In,
                "OUT" => Punch::Out,
                _ => continue,
            };
            if let Some((date, minutes, seconds)) = parse_punch_datetime(dt) {
                out.events.push(PunchEvent { date, minutes, seconds, punch });
            }
        }
    }
    out.pages = v.i64_or("pages", 0);
    if let Some(arr) = v.get("perPage").and_then(|e| e.as_arr()) {
        out.per_page = arr.iter().filter_map(|x| x.as_i64()).collect();
    }
    if let Some(arr) = v.get("sources").and_then(|e| e.as_arr()) {
        out.sources = arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
    }
    out.error = v
        .get("error")
        .and_then(|e| e.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    out.complete = v.get("complete").and_then(|c| c.as_bool());
    out.truncated = v.bool_or("truncated", false);
    out.total_rows = v
        .get("totalRows")
        .and_then(|x| x.as_i64())
        .or_else(|| v.get("totalEntries").and_then(|x| x.as_i64()))
        .filter(|t| *t >= 0);
    out.pages_expected = v.get("pagesExpected").and_then(|x| x.as_i64()).filter(|t| *t > 0);
    if let Some(arr) = v.get("incompleteReasons").and_then(|e| e.as_arr()) {
        out.incomplete_reasons =
            arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect();
    }
    if out.total_rows.is_none() {
        if let Some(info) = v.get("pageInfo").and_then(|x| x.as_str()) {
            if let Some((_, total)) = parse_page_info(info) {
                out.total_rows = Some(total);
            }
        }
    }
    if let Some(arr) = v.get("filters").and_then(|e| e.as_arr()) {
        for f in arr {
            out.filters.push(FilterRead {
                id: f.str_or("id", "").to_string(),
                found: f.bool_or("found", false),
                driven: f.bool_or("driven", false),
                total_rows: f.get("totalRows").and_then(|x| x.as_i64()).filter(|t| *t >= 0),
                distinct_events: f.i64_or("distinctEvents", 0),
            });
        }
    }
    out.events = dedupe_events(out.events);
    out
}

pub fn dedupe_events(events: Vec<PunchEvent>) -> Vec<PunchEvent> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for e in events {
        if seen.insert(e.key()) {
            out.push(e);
        }
    }
    out.sort_by_key(|e| (e.date.to_epoch_days(), e.minutes * 60 + e.seconds));
    out
}

/// Merge punch events into day records: earliest IN, latest OUT per day
/// (port of ErpClient.mergeSources for the browser path).
pub fn events_to_days(events: &[PunchEvent]) -> BTreeMap<Date, DayRecord> {
    let mut by_date: BTreeMap<Date, Vec<&PunchEvent>> = BTreeMap::new();
    for e in events {
        by_date.entry(e.date).or_default().push(e);
    }
    let mut out = BTreeMap::new();
    for (date, evs) in by_date {
        let mut rec = DayRecord::new(date);
        rec.in_time = evs.iter().filter(|e| e.punch == Punch::In).map(|e| e.minutes).min();
        rec.out_time = evs.iter().filter(|e| e.punch == Punch::Out).map(|e| e.minutes).max();
        out.insert(date, rec);
    }
    out
}

// ------------------------------------------------------------ HTML parser

/// Parse check_in_out HTML directly (Rust port of the extraction
/// strategies, for fixture tests and as a fallback if raw HTML is ever
/// handed over): R) per-row scan (datetime + IN/OUT in the same <tr>,
/// textContent incl. CSS-hidden cells), then H) proximity scan
/// (nearest IN/OUT within ±200 chars in tag-stripped flow).
pub fn parse_checkin_html(html: &str) -> Vec<PunchEvent> {
    let mut events = scan_rows(html);
    if events.is_empty() {
        events = scan_proximity(html);
    }
    dedupe_events(events)
}

fn scan_rows(html: &str) -> Vec<PunchEvent> {
    let lower = html.to_ascii_lowercase();
    let mut events = Vec::new();
    let mut pos = 0;
    while let Some(start) = lower[pos..].find("<tr") {
        let row_start = pos + start;
        let Some(end_rel) = lower[row_start..].find("</tr>") else { break };
        let row = &html[row_start..row_start + end_rel];
        pos = row_start + end_rel + 5;
        let text = normalize_digits(&crate::store::strip_tags(row));
        let Some(punch) = state_in_text(&text) else { continue };
        for (date, minutes, seconds) in find_datetimes(&text) {
            events.push(PunchEvent { date, minutes, seconds, punch });
        }
        if find_datetimes(&text).is_empty() {
            // date and time in separate cells, or dd/mm/yyyy + time
            if let Some((date, minutes, seconds)) = split_date_time(&text) {
                events.push(PunchEvent { date, minutes, seconds, punch });
            }
        }
    }
    events
}

fn scan_proximity(html: &str) -> Vec<PunchEvent> {
    let flow = normalize_digits(&crate::store::strip_tags(&strip_comments(html)));
    let chars: Vec<char> = flow.chars().collect();
    let mut events = Vec::new();
    for (idx, date, minutes, seconds) in find_datetimes_indexed(&flow) {
        let lo = idx.saturating_sub(200);
        let hi = (idx + 19 + 200).min(chars.len());
        let window: String = chars[lo..hi].iter().collect();
        if let Some(punch) = nearest_state(&window, idx - lo) {
            events.push(PunchEvent { date, minutes, seconds, punch });
        }
    }
    events
}

fn strip_comments(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    loop {
        match rest.find("<!--") {
            Some(i) => {
                out.push_str(&rest[..i]);
                out.push(' ');
                match rest[i..].find("-->") {
                    Some(j) => rest = &rest[i + j + 3..],
                    None => break,
                }
            }
            None => {
                out.push_str(rest);
                break;
            }
        }
    }
    out
}

/// First standalone IN/OUT token in text (word-boundary aware, so
/// "PARTTIME" / "CheckIn" never match).
pub fn state_in_text(text: &str) -> Option<Punch> {
    // first standalone token in the text
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        for (tok, punch) in [("IN", Punch::In), ("OUT", Punch::Out)] {
            let t: Vec<char> = tok.chars().collect();
            if i + t.len() <= chars.len()
                && chars[i..i + t.len()] == t[..]
                && (i == 0 || !chars[i - 1].is_alphanumeric())
                && (i + t.len() >= chars.len() || !chars[i + t.len()].is_alphanumeric())
            {
                return Some(punch);
            }
        }
        i += 1;
    }
    None
}

fn nearest_state(text: &str, center: usize) -> Option<Punch> {
    let chars: Vec<char> = text.chars().collect();
    let mut best: Option<(usize, Punch)> = None;
    let mut i = 0;
    while i < chars.len() {
        for (tok, punch) in [("IN", Punch::In), ("OUT", Punch::Out)] {
            let t: Vec<char> = tok.chars().collect();
            if i + t.len() <= chars.len()
                && chars[i..i + t.len()] == t[..]
                && (i == 0 || !chars[i - 1].is_alphanumeric())
                && (i + t.len() >= chars.len() || !chars[i + t.len()].is_alphanumeric())
            {
                // distance to the datetime span [center, center+19), like JS strategy H
                let tok_end = i + t.len();
                // State column follows Time: prefer a token AFTER the
                // datetime (ErpClient S3 rule); a before-token only
                // counts when nothing follows within the window.
                let dist = if i >= center + 19 {
                    i - (center + 19)
                } else if tok_end <= center {
                    10000 + (center - tok_end)
                } else {
                    0
                };
                if best.map(|(d, _)| dist < d).unwrap_or(true) {
                    best = Some((dist, punch));
                }
            }
        }
        i += 1;
    }
    best.map(|(_, p)| p)
}

fn find_datetimes(text: &str) -> Vec<(Date, Minutes, i32)> {
    find_datetimes_indexed(text).into_iter().map(|(_, d, m, s)| (d, m, s)).collect()
}

/// All "yyyy-MM-dd[ T]HH:mm:ss" occurrences with char index.
fn find_datetimes_indexed(text: &str) -> Vec<(usize, Date, Minutes, i32)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 19 <= chars.len() {
        let cand: String = chars[i..i + 19].iter().collect();
        if is_datetime_shape(&cand) {
            if let Some((d, m, s)) = parse_punch_datetime(&cand) {
                out.push((i, d, m, s));
                i += 19;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn is_datetime_shape(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 19
        && b[4] == b'-'
        && b[7] == b'-'
        && (b[10] == b' ' || b[10] == b'T')
        && b[13] == b':'
        && b[16] == b':'
        && b.iter().enumerate().all(|(i, c)| matches!(i, 4 | 7 | 10 | 13 | 16) || c.is_ascii_digit())
}

/// "yyyy-MM-dd" in one cell + "HH:mm:ss" in another, or dd/mm/yyyy + time.
fn split_date_time(text: &str) -> Option<(Date, Minutes, i32)> {
    let chars: Vec<char> = text.chars().collect();
    let mut date = None;
    let mut i = 0;
    while i + 10 <= chars.len() {
        let cand: String = chars[i..i + 10].iter().collect();
        let b = cand.as_bytes();
        if b[4] == b'-' && b[7] == b'-' {
            if let Some(d) = Date::parse(&cand) {
                date = Some(d);
                break;
            }
        }
        if (b[2] == b'/' || b[2] == b'-') && (b[5] == b'/' || b[5] == b'-') {
            let dd: u32 = cand[0..2].parse().ok()?;
            let mm: u32 = cand[3..5].parse().ok()?;
            let yy: i32 = cand[6..10].parse().ok()?;
            if let Some(d) = Date::new(yy, mm, dd) {
                date = Some(d);
                break;
            }
        }
        i += 1;
    }
    let date = date?;
    // first HH:mm(:ss) anywhere in the row text
    let mut j = 0;
    while j + 5 <= chars.len() {
        let cand: String = chars[j..j + 5].iter().collect();
        let b = cand.as_bytes();
        if b[2] == b':' && b[0].is_ascii_digit() && b[1].is_ascii_digit() {
            if let Some(mins) = parse_hm(&cand) {
                let sec = if j + 8 <= chars.len() && chars[j + 5] == ':' {
                    let s: String = chars[j + 6..j + 8].iter().collect();
                    s.parse().unwrap_or(0)
                } else {
                    0
                };
                return Some((date, mins, sec));
            }
        }
        j += 1;
    }
    None
}

// ------------------------------------------------------------ sync application

#[derive(Clone, Debug, PartialEq)]
pub struct SyncOutcome {
    /// Data was merged (complete or partial). False only on failure.
    pub ok: bool,
    pub completeness: SyncCompleteness,
    pub message_ar: String,
    pub events: usize,
    pub days_touched: usize,
    /// Notifications Rust wants the shell to post NOW: (id, title,
    /// body). Quiet-hours ones are deferred in state, not returned.
    pub notifications: Vec<(i32, String, String)>,
    /// Save failure detail when persistence failed (critique 7).
    pub save_error: Option<String>,
}

impl SyncOutcome {
    fn failed(message_ar: String) -> SyncOutcome {
        SyncOutcome {
            ok: false,
            completeness: SyncCompleteness::Failed,
            message_ar,
            events: 0,
            days_touched: 0,
            notifications: Vec::new(),
            save_error: None,
        }
    }
}

/// Field-by-field punch merge (critique 2). Documented precedence:
/// - a MANUAL field always wins over the portal for that field;
/// - a portal field wins over a non-manual stored field;
/// - a field absent from the fetched day NEVER erases the stored
///   one (entry-only sync keeps a saved exit, and a manual entry
///   does not block the portal exit from filling in).
/// Classification/note and permission flags are local facts and are
/// preserved; an ERP-derived classification is dropped (enrich
/// re-derives leave status from the leave set, critique 10).
pub fn merge_day(existing: &DayRecord, fetched: &DayRecord) -> DayRecord {
    let mut rec = existing.clone();
    // Normalize legacy whole-day manual provenance.
    if rec.manual_entry && !rec.manual_in && !rec.manual_out {
        rec.manual_in = rec.in_time.is_some();
        rec.manual_out = rec.out_time.is_some();
    }
    // v2.8 honesty rule: official portal data wins per field. A
    // manual punch is a first-class LOCAL record (works standalone,
    // no portal needed) labelled «يدوي», but when sync brings the
    // official punch for the same field it supersedes the manual
    // one and the manual flag for that field clears — manual is
    // never presented or kept as the official record. A field the
    // portal has not reported yet keeps its manual value.
    if let Some(i) = fetched.in_time {
        rec.in_time = Some(i);
        rec.manual_in = false;
    }
    if let Some(o) = fetched.out_time {
        rec.out_time = Some(o);
        rec.manual_out = false;
    }
    rec.manual_entry = rec.manual_in || rec.manual_out;
    if let Some(cls) = &existing.classification_type {
        if cls.starts_with("إجازة (من ERP)") {
            rec.classification_type = None;
            rec.classification_note = None;
        }
    }
    // worked_minutes is derived by enrich from the merged punches;
    // a duration-only stored value survives only with no punches.
    if rec.in_time.is_some() || rec.out_time.is_some() {
        rec.worked_minutes = 0;
    }
    rec
}

/// Apply extracted events to stored days. Honest outcomes
/// (critique 1): complete / partial / failed. Partial merges what
/// was read but does NOT stamp last-full-sync, does NOT clear the
/// sync error, and does NOT run missing-day detection. Save
/// failures are surfaced, never swallowed (critique 7).
pub fn apply_sync(
    store: &Store,
    result: &ExtractResult,
    today: Date,
    now_stamp: &str,
) -> SyncOutcome {
    let settings = store.load_settings();
    let mut state = store.load_state();
    let (completeness, reasons) = assess_completeness(result);

    if result.error.as_deref() == Some("login") {
        let msg = "جلسة البوابة انتهت — سجّل دخولك وزامِن تاني.".to_string();
        state.last_sync_error = msg.clone();
        state.last_sync_status = SyncCompleteness::Failed.id().to_string();
        state.session_hint = "login".to_string();
        state.session_hint_at = now_stamp.to_string();
        let save_error = store.save_state(&state).err().map(|e| e.to_string());
        store.add_diag(DiagEntry {
            time: now_stamp.to_string(),
            endpoint: "مزامنة البوابة".to_string(),
            ok: false,
            detail: "صفحة دخول — الجلسة انتهت، وبياناتك زي ما هي.".to_string(),
        });
        let mut out = SyncOutcome::failed(msg);
        out.save_error = save_error;
        return out;
    }

    if result.events.is_empty() {
        let msg = "المزامنة ما كملتش — مقدرناش نقرا بصمات من البوابة.".to_string();
        state.last_sync_error = msg.clone();
        state.last_sync_status = SyncCompleteness::Failed.id().to_string();
        let save_error = store.save_state(&state).err().map(|e| e.to_string());
        store.add_diag(DiagEntry {
            time: now_stamp.to_string(),
            endpoint: "مزامنة البوابة".to_string(),
            ok: false,
            detail: format!(
                "ملقيناش بصمات مقروءة في {} صفحة — بياناتك زي ما هي.{}",
                result.per_page.len(),
                result.error.as_ref().map(|e| format!("ملحوظة: {e}")).unwrap_or_default()
            ),
        });
        let mut out = SyncOutcome::failed(msg);
        out.save_error = save_error;
        return out;
    }

    // per-page diagnostics, naming the strategy that read each page
    for (i, count) in result.per_page.iter().enumerate() {
        let src = match result.sources.get(i).map(|s| s.as_str()) {
            Some("rows") => " — المصدر: صفوف الجدول كاملة",
            Some("api") => " — المصدر: DataTables API",
            Some("html") => " — المصدر: مسح HTML الخام",
            Some("expanded") => " — المصدر: فتح الصفوف المطوية",
            Some("text") => " — المصدر: نص الصفحة الظاهر",
            _ => "",
        };
        store.add_diag(DiagEntry {
            time: now_stamp.to_string(),
            endpoint: format!("مزامنة البوابة — صفحة {}", i + 1),
            ok: *count > 0,
            detail: format!("بصمات جديدة اتقرت من الصفحة دي: {count}{src}"),
        });
    }

    let holidays = store.holiday_dates();
    let fetched = events_to_days(&result.events);
    let mut days = store.load_days();
    for (date, fetched_rec) in &fetched {
        let mut rec = match days.get(date) {
            Some(existing) => merge_day(existing, fetched_rec),
            None => fetched_rec.clone(),
        };
        enrich(&mut rec, &settings, &holidays, &BTreeSet::new(), today);
        days.insert(*date, rec);
    }

    // Missing-day detection ONLY on a proven-complete read, inside
    // the proven coverage range (critique 1 + 12).
    let fetched_from = fetched.keys().min().copied();
    let work_start = Date::parse(&state.work_start_date);
    if completeness == SyncCompleteness::Complete {
        let coverage_from = fetched_from;
        let window_start = proven_range_start(today, coverage_from, work_start, &settings);
        let has_checkin_in_window = days.values().any(|d| {
            d.in_time.is_some() && d.date >= window_start && d.date < today
        });
        if has_checkin_in_window {
            detect_missing(
                &mut days,
                &settings,
                &holidays,
                today,
                coverage_from,
                work_start,
            );
            state.coverage_from = window_start.to_string();
            state.coverage_to = today.add_days(-1).to_string();
        } else {
            store.add_diag(DiagEntry {
                time: now_stamp.to_string(),
                endpoint: "تقييم الأيام بدون بصمة".to_string(),
                ok: false,
                detail: "اتخطى: مفيش بصمة دخول في الفترة".to_string(),
            });
        }
    } else {
        store.add_diag(DiagEntry {
            time: now_stamp.to_string(),
            endpoint: "تقييم الأيام بدون بصمة".to_string(),
            ok: false,
            detail: format!(
                "اتخطى: المزامنة جزئية ({})",
                reasons.join("؛ ")
            ),
        });
    }

    // Persist days first; a save failure is a failed sync, and the
    // success stamps must not move (critique 7).
    if let Err(e) = store.save_days(&days) {
        let msg = format!("اتقرت البصمات بس مقدرناش نحفظها على الجهاز: {e}");
        state.last_sync_error = msg.clone();
        state.last_sync_status = SyncCompleteness::Failed.id().to_string();
        let _ = store.save_state(&state);
        store.add_diag(DiagEntry {
            time: now_stamp.to_string(),
            endpoint: "مزامنة البوابة".to_string(),
            ok: false,
            detail: msg.clone(),
        });
        let mut out = SyncOutcome::failed(msg);
        out.events = result.events.len();
        out.days_touched = fetched.len();
        out.save_error = Some(e.to_string());
        return out;
    }

    state.session_hint = "alive".to_string();
    state.session_hint_at = now_stamp.to_string();
    state.last_sync_status = completeness.id().to_string();
    let message_ar = match completeness {
        SyncCompleteness::Complete => {
            state.last_sync = now_stamp.to_string();
            state.last_full_sync = now_stamp.to_string();
            state.last_sync_error = String::new();
            format!(
                "تمت المزامنة — {} بصمة من {} يوم ",
                result.events.len(),
                fetched.len()
            )
        }
        SyncCompleteness::Partial => {
            // Merge happened, but this is NOT a full success: the
            // last-full stamp and coverage stay, the error stays set.
            state.last_partial_sync = now_stamp.to_string();
            let why = if reasons.is_empty() {
                "القراءة مش كاملة".to_string()
            } else {
                reasons.join("؛ ")
            };
            state.last_sync_error = format!("مزامنة جزئية: {why}");
            format!(
                "مزامنة جزئية — {} بصمة من {} يوم، والقراءة مش كاملة ({why}). \
                 زامِن تاني.",
                result.events.len(),
                fetched.len()
            )
        }
        SyncCompleteness::Failed => unreachable!("empty/login handled above"),
    };
    let now_mins = parse_hm(now_stamp).unwrap_or(12 * 60);
    let notifications =
        plan_issue_notifications_at(&days, &settings, today, now_mins, &mut state);
    let save_error = store.save_state(&state).err().map(|e| e.to_string());
    store.add_diag(DiagEntry {
        time: now_stamp.to_string(),
        endpoint: match completeness {
            SyncCompleteness::Complete => "مزامنة ناجحة".to_string(),
            _ => "مزامنة جزئية".to_string(),
        },
        ok: completeness == SyncCompleteness::Complete,
        detail: format!(
            "بصمات مدمجة: {} • أيام: {}{}",
            result.events.len(),
            fetched.len(),
            if reasons.is_empty() {
                String::new()
            } else {
                format!(" • {}", reasons.join("؛ "))
            }
        ),
    });
    let message_ar = match &save_error {
        Some(e) => format!("{message_ar} (بس حفظ حالة المزامنة فشل: {e})"),
        None => message_ar,
    };
    SyncOutcome {
        ok: true,
        completeness,
        message_ar,
        events: result.events.len(),
        days_touched: fetched.len(),
        notifications,
        save_error,
    }
}

/// Start of the proven-complete range for missing detection
/// (critique 12): the latest of (window, earliest fetched punch of
/// a complete read, work start date). v2.8.3: the window widens
/// beyond 45 days to the previous custom period's start, so a
/// period spanning two calendar months (and the one before it,
/// for the summary notification) is fully covered.
pub fn proven_range_start(
    today: Date,
    coverage_from: Option<Date>,
    work_start: Option<Date>,
    settings: &Settings,
) -> Date {
    let prev_start = period_previous(period_containing(today, settings), settings).0;
    let mut start = today.add_days(-45).min(prev_start);
    if let Some(c) = coverage_from {
        if c > start {
            start = c;
        }
    }
    if let Some(w) = work_start {
        if w > start {
            start = w;
        }
    }
    start
}

/// Flag missing days ONLY inside the proven-complete range
/// [proven_range_start, today) (critique 12). Weekend/holiday/
/// classified/leave days and days with any punch evidence (incl.
/// exit-only, critique 8) are never flagged; stale Missing flags
/// outside the range or with new evidence are cleared.
pub fn detect_missing(
    days: &mut BTreeMap<Date, DayRecord>,
    settings: &Settings,
    holidays: &BTreeSet<Date>,
    today: Date,
    coverage_from: Option<Date>,
    work_start: Option<Date>,
) {
    let start = proven_range_start(today, coverage_from, work_start, settings);
    // Clear stale flags that the proven range / new evidence refutes.
    for d in days.values_mut() {
        if d.status == DayStatus::Missing
            && (d.date < start
                || d.date >= today
                || d.in_time.is_some()
                || d.out_time.is_some()
                || d.worked_minutes > 0
                || d.classification_type.is_some())
        {
            d.status = DayStatus::Work;
        }
    }
    let mut d = start;
    while d < today {
        let is_weekend = d.is_friday() || (settings.saturday_weekend && d.is_saturday());
        if !is_weekend && !holidays.contains(&d) {
            match days.get_mut(&d) {
                None => {
                    let mut rec = DayRecord::new(d);
                    rec.status = DayStatus::Missing;
                    days.insert(d, rec);
                }
                Some(existing) => {
                    if existing.in_time.is_none()
                        && existing.out_time.is_none()
                        && existing.worked_minutes == 0
                        && existing.classification_type.is_none()
                        && existing.status != DayStatus::Leave
                        && existing.status != DayStatus::Mission
                    {
                        existing.status = DayStatus::Missing;
                    }
                }
            }
        }
        d = d.add_days(1);
    }
}

/// Queue a notification for after quiet hours, deduped by key
/// (critique 25). Returns true when newly queued.
pub fn defer_notification(
    state: &mut crate::store::AppState,
    settings: &Settings,
    today: Date,
    now_mins: Minutes,
    id: i32,
    title: &str,
    body: &str,
    dedupe_key: &str,
) -> bool {
    if state.deferred_notifications.iter().any(|n| n.dedupe_key == dedupe_key) {
        return false;
    }
    // Deliver at quiet-end: same day if quiet ends later today
    // (early-morning quiet), else tomorrow at quiet-end.
    let deliver_date = if now_mins < settings.quiet_end && settings.quiet_start > settings.quiet_end {
        today
    } else if settings.quiet_start < settings.quiet_end && now_mins < settings.quiet_end {
        today
    } else {
        today.add_days(1)
    };
    state.deferred_notifications.push(DeferredNotification {
        id,
        title: title.to_string(),
        body: body.to_string(),
        dedupe_key: dedupe_key.to_string(),
        deliver_after: format!("{deliver_date} {}", fmt_hm(settings.quiet_end)),
    });
    true
}

/// Take deferred notifications that are due and outside quiet hours.
/// In quiet hours nothing is taken (and nothing is lost).
pub fn take_due_notifications(
    state: &mut crate::store::AppState,
    settings: &Settings,
    today: Date,
    now_mins: Minutes,
) -> Vec<(i32, String, String)> {
    if in_quiet_hours(now_mins, settings.quiet_start, settings.quiet_end) {
        return Vec::new();
    }
    let now_key = format!("{today} {}", fmt_hm(now_mins));
    let mut due = Vec::new();
    let mut keep = Vec::new();
    for n in std::mem::take(&mut state.deferred_notifications) {
        if n.deliver_after.as_str() <= now_key.as_str() {
            due.push((n.id, n.title, n.body));
        } else {
            keep.push(n);
        }
    }
    state.deferred_notifications = keep;
    due
}

/// Issue notifications (missing days / late entry), deduped per day
/// for BOTH kinds (critique 25), quiet-hours aware: inside quiet
/// hours they are deferred in state instead of swallowed, and due
/// deferred ones flush first outside quiet hours.
pub fn plan_issue_notifications_at(
    days: &BTreeMap<Date, DayRecord>,
    settings: &Settings,
    today: Date,
    now_mins: Minutes,
    state: &mut crate::store::AppState,
) -> Vec<(i32, String, String)> {
    let quiet = in_quiet_hours(now_mins, settings.quiet_start, settings.quiet_end);
    let mut planned: Vec<(i32, String, String, String)> = Vec::new(); // + dedupe key
    let missing: Vec<&DayRecord> = days
        .values()
        .filter(|d| d.status == DayStatus::Missing && d.classification_type.is_none())
        .collect();
    let deferred_has = |prefix: &str| {
        state.deferred_notifications.iter().any(|n| n.dedupe_key.starts_with(prefix))
    };
    if !missing.is_empty()
        && state.missing_notified_on != today.to_string()
        && !deferred_has("missing-")
    {
        planned.push((
            9100,
            "أيام من غير بصمة ".to_string(),
            format!(
                "عندك {} من غير بصمة — صنّفهم إجازة أو مأمورية.",
                fmt_days_ar(missing.len() as i64)
            ),
            format!("missing-{today}"),
        ));
    }
    if let Some(d) = days.get(&today) {
        if d.after_latest_entry
            && state.late_notified_on != today.to_string()
            && !deferred_has("late-")
        {
            planned.push((
                9101,
                format!("دخلت بعد آخر ميعاد للدخول {} ", fmt_hm12(settings.latest_entry)),
                format!(
                    "دخلت {} — التأخير {}.",
                    d.in_time.map(fmt_hm).unwrap_or_default(),
                    fmt_minutes_ar(d.late_minutes)
                ),
                format!("late-{today}"),
            ));
        }
    }
    if quiet {
        // Defer, do not swallow; mark notified only because the
        // deferred queue now owns delivery (persisted in state).
        for (id, title, body, key) in planned {
            if key.starts_with("missing-") {
                state.missing_notified_on = today.to_string();
            }
            if key.starts_with("late-") {
                state.late_notified_on = today.to_string();
            }
            defer_notification(state, settings, today, now_mins, id, &title, &body, &key);
        }
        return Vec::new();
    }
    let mut out = take_due_notifications(state, settings, today, now_mins);
    for (id, title, body, key) in planned {
        if key.starts_with("missing-") {
            state.missing_notified_on = today.to_string();
        }
        if key.starts_with("late-") {
            state.late_notified_on = today.to_string();
        }
        out.push((id, title, body));
    }
    out
}

/// Compat wrapper (no clock): plans as if outside quiet hours.
/// Prefer plan_issue_notifications_at so quiet hours defer instead
/// of the caller dropping them.
pub fn plan_issue_notifications(
    store: &Store,
    days: &BTreeMap<Date, DayRecord>,
    settings: &Settings,
    today: Date,
    state: &mut crate::store::AppState,
) -> Vec<(i32, String, String)> {
    let _ = store;
    // Midday is outside any sane quiet window; if the user's quiet
    // window covers midday, deferral still applies correctly.
    plan_issue_notifications_at(days, settings, today, 12 * 60, state)
}

// ------------------------------------------------------------ reminder + quiet

/// Is `minutes` inside the quiet window [start, end) (may wrap midnight)?
pub fn in_quiet_hours(minutes: Minutes, start: Minutes, end: Minutes) -> bool {
    if start == end {
        return false;
    }
    if start < end {
        minutes >= start && minutes < end
    } else {
        minutes >= start || minutes < end
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReminderPlan {
    pub epoch_ms: i64,
    pub date: Date,
    pub target_out: Minutes,
    pub remind_at: Minutes,
    pub title: String,
    pub body: String,
}

/// Checkout reminder for today: target = in + required hours, remind
/// `lead` minutes before. None when disabled, no check-in yet, already
/// checked out, reminder time passed, or it falls in quiet hours
/// (then it is moved to quiet-end only if that is still before target;
/// otherwise dropped — never wake him for a checkout reminder).
pub fn plan_checkout_reminder(
    today_record: Option<&DayRecord>,
    settings: &Settings,
    today: Date,
    now_minutes: Minutes,
) -> Option<ReminderPlan> {
    if !settings.reminder_enabled {
        return None;
    }
    let rec = today_record?;
    if rec.date != today || rec.out_time.is_some() {
        return None;
    }
    let in_t = rec.in_time?;
    let target_out = in_t + settings.required_minutes();
    let mut remind_at = target_out - settings.reminder_lead_min;
    if remind_at <= now_minutes {
        return None;
    }
    if in_quiet_hours(remind_at.rem_euclid(1440), settings.quiet_start, settings.quiet_end) {
        // shift to quiet end if still useful
        let qe = settings.quiet_end;
        let candidate = if qe <= remind_at.rem_euclid(1440) { qe + 1440 } else { qe };
        if candidate < target_out && candidate > now_minutes {
            remind_at = candidate;
        } else {
            return None;
        }
    }
    let remind_date = today.add_days((remind_at.div_euclid(1440)) as i64);
    let remind_min = remind_at.rem_euclid(1440);
    Some(ReminderPlan {
        epoch_ms: cairo_epoch_ms(remind_date, remind_min),
        date: today,
        target_out: target_out.rem_euclid(1440),
        remind_at: remind_min,
        title: "قرب ميعاد انصرافك ".to_string(),
        body: format!(
            "دخلت {}، ويومك {} ساعات وانصرافك {} — متنساش بصمة الخروج.",
            fmt_hm12(in_t),
            settings.required_hours,
            fmt_hm12(target_out.rem_euclid(1440))
        ),
    })
}

// ------------------------------------------------------------ update check

#[derive(Clone, Debug, PartialEq)]
pub struct UpdateInfo {
    pub version_code: i64,
    pub version_name: String,
    pub apk_url: String,
    pub notes: String,
}

/// Update-check outcome (critique 26): "could not check" is a
/// different answer from "you are on the latest version", and only
/// a successful check may stamp the checked-on date.
#[derive(Clone, Debug, PartialEq)]
pub enum UpdateCheck {
    Available(UpdateInfo),
    Latest,
    Failed(String),
}

impl UpdateCheck {
    pub fn id(&self) -> &'static str {
        match self {
            UpdateCheck::Available(_) => "available",
            UpdateCheck::Latest => "latest",
            UpdateCheck::Failed(_) => "failed",
        }
    }
    /// Arabic message for a manual check.
    pub fn message_ar(&self) -> String {
        match self {
            UpdateCheck::Available(info) => {
                format!("في تحديث جديد: {} (code {})", info.version_name, info.version_code)
            }
            UpdateCheck::Latest => "دي أحدث نسخة.".to_string(),
            UpdateCheck::Failed(why) => {
                format!("مقدرناش نتحقق من التحديثات ({why}).")
            }
        }
    }
}

/// Classify a version.json fetch. `fetch_ok` is the shell's HTTP
/// success flag; a failed fetch, unparseable body, missing version
/// code, or a newer version with a non-https APK URL are all
/// Failed — never Latest.
pub fn classify_update_response(fetch_ok: bool, body: Option<&str>, current_code: i64) -> UpdateCheck {
    if !fetch_ok {
        return UpdateCheck::Failed("الشبكة أو الخادم ما ردش".to_string());
    }
    let Some(body) = body.filter(|b| !b.trim().is_empty()) else {
        return UpdateCheck::Failed("رد فاضي من خادم التحديث".to_string());
    };
    let Some(v) = json::parse(body) else {
        return UpdateCheck::Failed("رد التحديث مش مفهوم".to_string());
    };
    let code = v.i64_or("versionCode", -1);
    if code < 0 {
        return UpdateCheck::Failed("رد التحديث مفيهوش رقم نسخة".to_string());
    }
    if code <= current_code {
        return UpdateCheck::Latest;
    }
    let apk_url = v.str_or("apkUrl", "").trim().to_string();
    if !apk_url.starts_with("https://") {
        return UpdateCheck::Failed("رابط التحديث مش آمن (مش https)".to_string());
    }
    UpdateCheck::Available(UpdateInfo {
        version_code: code,
        version_name: v.str_or("versionName", "").to_string(),
        apk_url,
        notes: v.str_or("notes", "").to_string(),
    })
}

/// Record a check result in state: the checked-on stamp moves ONLY
/// on success (Available/Latest), so a failed morning check retries
/// instead of being burned for the day (critique 26).
pub fn record_update_check(
    state: &mut crate::store::AppState,
    check: &UpdateCheck,
    today: Date,
) {
    state.update_last_result = check.id().to_string();
    match check {
        UpdateCheck::Failed(why) => {
            state.update_last_error = why.clone();
        }
        _ => {
            state.update_checked_at = today.to_string();
            state.update_last_error = String::new();
        }
    }
}

/// v2.8.4 (Ahmed: «ليه لما بدخل على اي برنامج عملناه مبيحدثش لوحده
/// لازم ادوس ابحث عن تحديث»): the auto check used to run only in
/// startup(), i.e. once per process — resuming from Recents/background
/// never re-checked, and the banner lived only on Home. Now every
/// foreground return (shell onResume signal file + WebView
/// visibilitychange) re-checks through this gate: at most once per
/// minute, never while a fetch is already in flight (a fetch stuck
/// longer than the stale window no longer blocks forever).
pub const UPDATE_AUTO_MIN_INTERVAL_SECS: i64 = 60;
pub const UPDATE_IN_FLIGHT_STALE_SECS: i64 = 180;

pub fn should_auto_update_check(
    now_secs: i64,
    last_started_secs: i64,
    in_flight_since_secs: Option<i64>,
) -> bool {
    if let Some(since) = in_flight_since_secs {
        if since > 0 && now_secs >= since && now_secs - since < UPDATE_IN_FLIGHT_STALE_SECS {
            return false;
        }
    }
    // Clock moved backwards: do not stay blocked until it catches up.
    if last_started_secs > 0 && now_secs >= last_started_secs {
        return now_secs - last_started_secs >= UPDATE_AUTO_MIN_INTERVAL_SECS;
    }
    true
}

/// raw.githubusercontent.com is CDN-cached: minutes after publishing,
/// the plain URL can still serve the previous version.json, so the
/// on-open check saw "latest" while the manual button (pressed
/// later) found the update. A per-check query stamp busts that cache
/// (the shell also sends no-cache headers for this fetch).
pub fn version_url_busted(base: &str, epoch_secs: i64) -> String {
    let sep = if base.contains('?') { '&' } else { '?' };
    format!("{base}{sep}t={epoch_secs}")
}

/// Banner visibility: a dismissed version stays hidden for AUTO
/// checks (by design), but a MANUAL check that finds that same
/// version surfaces it again for the session (manual_shown_code) —
/// pressing «البحث عن آخر تحديث» must never answer "there is an
/// update" while showing no way to install it.
pub fn update_banner_visible(
    version_code: i64,
    current_code: i64,
    dismissed_code: i64,
    manual_shown_code: i64,
) -> bool {
    version_code > current_code
        && (version_code > dismissed_code
            || (manual_shown_code > 0 && version_code == manual_shown_code))
}

/// Parse version.json; Some only when strictly newer than current.
/// Prefer classify_update_response — None here conflates Latest
/// with Failed (critique 26).
pub fn parse_update_info(body: &str, current_code: i64) -> Option<UpdateInfo> {
    let v = json::parse(body)?;
    let code = v.i64_or("versionCode", -1);
    if code <= current_code {
        return None;
    }
    let apk_url = v.str_or("apkUrl", "").trim().to_string();
    if !apk_url.starts_with("https://") {
        return None;
    }
    Some(UpdateInfo {
        version_code: code,
        version_name: v.str_or("versionName", "").to_string(),
        apk_url,
        notes: v.str_or("notes", "").to_string(),
    })
}

/// Bridge command JSON the Kotlin shell poller executes.
pub fn bridge_command(seq: i64, action: &str, params: Vec<(&str, Value)>) -> String {
    let mut pairs = vec![
        ("seq", Value::Num(seq as f64)),
        ("action", Value::Str(action.to_string())),
    ];
    pairs.extend(params);
    Value::obj(pairs).to_string_compact()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y, m, day).unwrap()
    }

    fn temp_store(tag: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("basmety-erp-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Store::new(dir)
    }

    #[test]
    fn cairo_offset_winter_and_dst() {
        // 2026-12-20 12:00 UTC -> Cairo 14:00 (+2)
        let epoch = d(2026, 12, 20).to_epoch_days() * 86400 + 12 * 3600;
        assert_eq!(cairo_offset_minutes(epoch), 120);
        assert_eq!(cairo_now(epoch), (d(2026, 12, 20), 14 * 60, 0));
        // 2026-07-01 12:00 UTC -> Cairo 15:00 (+3 DST)
        let epoch = d(2026, 7, 1).to_epoch_days() * 86400 + 12 * 3600;
        assert_eq!(cairo_offset_minutes(epoch), 180);
        assert_eq!(cairo_now(epoch).1, 15 * 60);
        // roundtrip epoch_ms
        let ms = cairo_epoch_ms(d(2026, 12, 20), 17 * 60 + 45);
        assert_eq!(cairo_now(ms / 1000), (d(2026, 12, 20), 17 * 60 + 45, 0));
        let ms = cairo_epoch_ms(d(2026, 7, 1), 17 * 60);
        assert_eq!(cairo_now(ms / 1000).1, 17 * 60);
    }

    #[test]
    fn fixture_html_parses_all_10_events() {
        // Real desktop fixture from the Kotlin project (proven reader).
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../basmety/fixtures/erp-checkin-page1-desktop.html"
        );
        let html = std::fs::read_to_string(path)
            .expect("fixture must exist in this workspace");
        let events = parse_checkin_html(&html);
        assert_eq!(events.len(), 10, "events: {events:?}");
        let days = events_to_days(&events);
        assert_eq!(days.len(), 5);
        let mon = &days[&d(2026, 11, 16)];
        assert_eq!(mon.in_time, parse_hm("09:01"));
        assert_eq!(mon.out_time, parse_hm("17:03"));
        let tue = &days[&d(2026, 11, 3)];
        assert_eq!(tue.in_time, parse_hm("08:13"));
        assert_eq!(tue.out_time, parse_hm("16:18"));
    }

    #[test]
    fn html_parser_arabic_digits_and_hidden_cells() {
        // Arabic-Indic digits + state in a CSS-hidden cell (row scan
        // uses textContent, so hidden cells still count).
        let html = "<table><tr><td>الاثنين</td><td>٢٠٢٦-١١-١٦ ٠٩:٠١:٣٦</td>\
                    <td style=\"display:none\">PARTTIME</td><td style=\"display:none\">IN</td></tr>\
                    <tr><td>Monday</td><td>2026-11-16 17:03:41</td><td>PARTTIME</td><td>OUT</td></tr></table>";
        let events = parse_checkin_html(&html);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].punch, Punch::In);
        assert_eq!(events[0].minutes, parse_hm("09:01").unwrap());
        assert_eq!(events[1].punch, Punch::Out);
    }

    #[test]
    fn html_parser_proximity_fallback_and_no_false_state() {
        // No table rows: proximity scan. "CheckIn" must not read as IN.
        let html = "<div>CheckIn / CheckOut</div><div>2026-11-16 09:01:36 PARTTIME IN</div>\
                    <div>2026-11-16 17:03:41 PARTTIME OUT</div>";
        let events = parse_checkin_html(html);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].punch, Punch::In);
        assert_eq!(events[1].punch, Punch::Out);
        // Login page: no datetimes -> no events (never invent punches).
        assert!(parse_checkin_html("<form><input type=\"password\"></form>").is_empty());
    }

    #[test]
    fn extract_result_parse_and_login_error() {
        let payload = r#"{"events":[["2026-11-16 09:01:36","IN"],["2026-11-16 17:03:41","OUT"],["2026-11-16 09:01:36","IN"]],"pages":2,"perPage":[2,0],"sources":["rows","text"],"error":null}"#;
        let r = parse_extract_result(payload);
        assert_eq!(r.events.len(), 2); // deduped
        assert_eq!(r.pages, 2);
        assert_eq!(r.per_page, vec![2, 0]);
        assert!(r.error.is_none());

        let login = parse_extract_result(r#"{"events":[],"pages":0,"perPage":[],"error":"login"}"#);
        assert_eq!(login.error.as_deref(), Some("login"));
        assert!(login.events.is_empty());
    }

    #[test]
    fn apply_sync_honest_zero_and_login_keep_data() {
        let store = temp_store("honest");
        // seed one stored day + last sync
        let mut days = BTreeMap::new();
        let mut rec = DayRecord::new(d(2026, 12, 14));
        rec.in_time = parse_hm("08:00");
        rec.out_time = parse_hm("16:00");
        days.insert(rec.date, rec);
        store.save_days(&days).unwrap();
        let mut st = store.load_state();
        st.last_sync = "2026-12-19 10:00:00".to_string();
        store.save_state(&st).unwrap();

        let zero = ExtractResult::default();
        let out = apply_sync(&store, &zero, d(2026, 12, 20), "2026-12-20 21:00:00");
        assert!(!out.ok);
        assert_eq!(store.load_days().len(), 1);
        assert_eq!(store.load_state().last_sync, "2026-12-19 10:00:00");
        assert!(!store.load_state().last_sync_error.is_empty());

        let login = ExtractResult { error: Some("login".to_string()), ..Default::default() };
        let out = apply_sync(&store, &login, d(2026, 12, 20), "2026-12-20 21:05:00");
        assert!(!out.ok);
        assert!(out.message_ar.contains("سجّل دخولك"));
        assert_eq!(store.load_state().session_hint, "login");
        assert_eq!(store.load_days().len(), 1);
    }

    #[test]
    fn apply_sync_merges_preserves_manual_and_classification() {
        let store = temp_store("merge");
        // existing: manual day + classified missing day
        let mut days = BTreeMap::new();
        let mut manual = DayRecord::new(d(2026, 12, 15));
        manual.in_time = parse_hm("07:45");
        manual.out_time = parse_hm("15:45");
        manual.manual_entry = true;
        days.insert(manual.date, manual);
        let mut cls = DayRecord::new(d(2026, 12, 16));
        cls.classification_type = Some("مأمورية".to_string());
        cls.classification_note = Some("معهد الحوكمة".to_string());
        cls.status = DayStatus::Mission;
        days.insert(cls.date, cls);
        store.save_days(&days).unwrap();

        let payload = r#"{"events":[["2026-12-15 09:00:00","IN"],["2026-12-15 17:00:00","OUT"],["2026-12-17 08:00:00","IN"],["2026-12-17 16:30:00","OUT"]],"pages":1,"perPage":[4],"sources":["rows"],"complete":true,"totalRows":4,"error":null,"filters":[{"id":"current","found":true,"driven":true,"totalRows":2,"distinctEvents":2},{"id":"past","found":true,"driven":true,"totalRows":0,"distinctEvents":0},{"id":"today","found":true,"driven":true,"totalRows":0,"distinctEvents":0}]}"#;
        let result = parse_extract_result(payload);
        let out = apply_sync(&store, &result, d(2026, 12, 20), "2026-12-20 21:00:00");
        assert!(out.ok, "{}", out.message_ar);
        assert_eq!(out.events, 4);
        let days = store.load_days();
        // official portal punches supersede manual ones (v2.8)
        assert_eq!(days[&d(2026, 12, 15)].in_time, parse_hm("09:00"));
        assert_eq!(days[&d(2026, 12, 15)].out_time, parse_hm("17:00"));
        assert!(!days[&d(2026, 12, 15)].manual_entry);
        // classification preserved
        assert_eq!(days[&d(2026, 12, 16)].classification_type.as_deref(), Some("مأمورية"));
        // new day enriched: 08:00->16:30 = 510 worked, 30 overtime
        let thu = &days[&d(2026, 12, 17)];
        assert_eq!(thu.worked_minutes, 510);
        assert_eq!(thu.overtime_minutes, 30);
        assert_eq!(store.load_state().last_sync, "2026-12-20 21:00:00");
        assert_eq!(store.load_state().session_hint, "alive");
    }

    #[test]
    fn partial_sync_merges_but_is_not_full_success() {
        // Critique 1: one punch / truncated read != نجاح كامل.
        let store = temp_store("partial");
        let mut st = store.load_state();
        st.last_sync = "2026-12-19 10:00:00".into();
        st.last_full_sync = st.last_sync.clone();
        st.last_sync_error = "خطأ قديم".into();
        store.save_state(&st).unwrap();

        // Truncated: table total 57, only 2 events read.
        let payload = r#"{"events":[["2026-12-17 08:00:00","IN"],["2026-12-17 16:00:00","OUT"]],"pages":1,"perPage":[2],"sources":["rows"],"complete":false,"truncated":true,"totalRows":37,"error":null}"#;
        let out = apply_sync(&store, &parse_extract_result(payload), d(2026, 12, 20), "2026-12-20 21:00:00");
        assert!(out.ok, "partial still merges: {}", out.message_ar);
        assert_eq!(out.completeness, SyncCompleteness::Partial);
        assert!(out.message_ar.contains("جزئية"), "{}", out.message_ar);
        assert!(is_error_message(&out.message_ar));
        let state = store.load_state();
        assert_eq!(state.last_sync, "2026-12-19 10:00:00", "last-full must not move");
        assert_eq!(state.last_full_sync, "2026-12-19 10:00:00");
        assert_eq!(state.last_partial_sync, "2026-12-20 21:00:00");
        assert_eq!(state.last_sync_status, "partial");
        assert!(state.last_sync_error.contains("جزئية"), "error not cleared");
        // Merged day exists; NO missing detection ran (Mon-Wed not flagged).
        let days = store.load_days();
        assert!(days.contains_key(&d(2026, 12, 17)));
        assert!(
            !days.values().any(|x| x.status == DayStatus::Missing),
            "partial must not flag missing: {days:?}"
        );

        // Unproven legacy payload (no complete flag, no total) = partial.
        let legacy = r#"{"events":[["2026-12-17 08:00:00","IN"]],"pages":1,"perPage":[1],"error":null}"#;
        let (c, _) = assess_completeness(&parse_extract_result(legacy));
        assert_eq!(c, SyncCompleteness::Partial);
        // Claimed complete but total contradicts = partial.
        let lying = r#"{"events":[["2026-12-17 08:00:00","IN"]],"pages":1,"perPage":[1],"complete":true,"totalRows":10,"error":null}"#;
        assert_eq!(assess_completeness(&parse_extract_result(lying)).0, SyncCompleteness::Partial);
        // Matching total alone no longer proves completeness:
        // v2.8.3 also requires all three portal month filters.
        let proven = r#"{"events":[["2026-12-17 08:00:00","IN"]],"pages":1,"perPage":[1],"pageInfo":"Showing 1 to 1 of 1 entries","error":null}"#;
        assert_eq!(assess_completeness(&parse_extract_result(proven)).0, SyncCompleteness::Partial);
    }

    #[test]
    fn complete_sync_stamps_full_and_detects_missing_in_range() {
        let store = temp_store("complete");
        let payload = r#"{"events":[["2026-12-17 08:00:00","IN"],["2026-12-17 16:00:00","OUT"]],"pages":1,"perPage":[2],"complete":true,"totalRows":2,"error":null,"filters":[{"id":"current","found":true,"driven":true,"totalRows":2,"distinctEvents":2},{"id":"past","found":true,"driven":true,"totalRows":0,"distinctEvents":0},{"id":"today","found":true,"driven":true,"totalRows":0,"distinctEvents":0}]}"#;
        let out = apply_sync(&store, &parse_extract_result(payload), d(2026, 12, 20), "2026-12-20 21:00:00");
        assert_eq!(out.completeness, SyncCompleteness::Complete);
        let state = store.load_state();
        assert_eq!(state.last_full_sync, "2026-12-20 21:00:00");
        assert_eq!(state.last_sync_status, "complete");
        assert!(state.last_sync_error.is_empty());
        assert_eq!(state.coverage_from, "2026-12-17");
        // Coverage starts at earliest fetched punch: days before it
        // are NOT flagged (unproven), Thu worked, Fri/Sat weekend.
        let days = store.load_days();
        assert!(!days.contains_key(&d(2026, 12, 14)));
        assert!(!days.values().any(|x| x.status == DayStatus::Missing));
    }

    #[test]
    fn completeness_requires_all_three_portal_filters() {
        // v2.8.3: current+past+today all driven = complete;
        // missing/undriven/short filter = partial, never full.
        let base = r#"{"events":[["2026-12-17 08:00:00","IN"],["2026-11-25 08:00:00","IN"]],"pages":3,"perPage":[1,1,0],"complete":true,"error":null,"filters":[{"id":"current","found":true,"driven":true,"totalRows":1,"distinctEvents":1},{"id":"past","found":true,"driven":true,"totalRows":1,"distinctEvents":1},{"id":"today","found":true,"driven":true,"totalRows":0,"distinctEvents":0}]}"#;
        assert_eq!(assess_completeness(&parse_extract_result(base)).0,
                   SyncCompleteness::Complete);
        // Past-month filter not found (custom period would lose days).
        let no_past = base.replace(r#""id":"past","found":true"#, r#""id":"past","found":false"#);
        assert_eq!(assess_completeness(&parse_extract_result(&no_past)).0,
                   SyncCompleteness::Partial);
        // Past filter short of its table total.
        let short = base.replace(
            r#""id":"past","found":true,"driven":true,"totalRows":1"#,
            r#""id":"past","found":true,"driven":true,"totalRows":9"#);
        assert_eq!(assess_completeness(&parse_extract_result(&short)).0,
                   SyncCompleteness::Partial);
        // Dedupe across filters: today duplicates current-month event.
        let dup = parse_extract_result(
            r#"{"events":[["2026-12-21 08:56:00","IN"],["2026-12-21 08:56:00","IN"],["2026-11-25 08:00:00","IN"]],"error":null}"#);
        assert_eq!(dup.events.len(), 2);
    }

    #[test]
    fn proven_range_covers_custom_periods() {
        // Start 21: on 20 Dec the current period began 21 Nov and
        // the previous 21 Oct — window must reach 21 Oct (>45d).
        let s = Settings { month_start_day: 21, month_end_day: 20, ..Settings::default() };
        assert_eq!(
            proven_range_start(d(2026, 12, 20), None, None, &s),
            d(2026, 10, 21)
        );
        // Calendar default: previous period start (1 Nov) is
        // earlier than the 45-day window (5 Nov), so it wins.
        assert_eq!(
            proven_range_start(d(2026, 12, 20), None, None, &Settings::default()),
            d(2026, 11, 1)
        );
        // Coverage/work-start still bound honesty from below.
        assert_eq!(
            proven_range_start(d(2026, 12, 20), Some(d(2026, 12, 1)), None, &s),
            d(2026, 12, 1)
        );
    }

    #[test]
    fn punch_merge_field_by_field() {
        // Critique 2, both directions.
        let store = temp_store("fieldmerge");
        let mut days = BTreeMap::new();
        // Saved complete day; next sync is entry-only -> exit survives.
        let mut saved = DayRecord::new(d(2026, 12, 15));
        saved.in_time = parse_hm("08:00");
        saved.out_time = parse_hm("16:30");
        days.insert(saved.date, saved);
        // Manual entry-only; portal exit must fill in.
        let mut manual = DayRecord::new(d(2026, 12, 16));
        manual.in_time = parse_hm("07:45");
        manual.manual_entry = true;
        manual.manual_in = true;
        days.insert(manual.date, manual);
        // Manual exit-only; portal entry fills in, manual exit kept
        // only because the portal has no exit for that day yet.
        let mut manual_out = DayRecord::new(d(2026, 12, 17));
        manual_out.out_time = parse_hm("15:45");
        manual_out.manual_entry = true;
        manual_out.manual_out = true;
        days.insert(manual_out.date, manual_out);
        store.save_days(&days).unwrap();

        let payload = r#"{"events":[["2026-12-15 08:05:00","IN"],["2026-12-16 17:00:00","OUT"],["2026-12-17 08:00:00","IN"]],"pages":1,"perPage":[3],"complete":true,"totalRows":3,"error":null,"filters":[{"id":"current","found":true,"driven":true,"totalRows":2,"distinctEvents":2},{"id":"past","found":true,"driven":true,"totalRows":0,"distinctEvents":0},{"id":"today","found":true,"driven":true,"totalRows":0,"distinctEvents":0}]}"#;
        let out = apply_sync(&store, &parse_extract_result(payload), d(2026, 12, 20), "2026-12-20 21:00:00");
        assert!(out.ok, "{}", out.message_ar);
        let days = store.load_days();
        // Entry-only sync: portal entry wins, saved exit NOT wiped.
        assert_eq!(days[&d(2026, 12, 15)].in_time, parse_hm("08:05"));
        assert_eq!(days[&d(2026, 12, 15)].out_time, parse_hm("16:30"));
        // Manual entry kept (portal reported no entry), exit filled.
        assert_eq!(days[&d(2026, 12, 16)].in_time, parse_hm("07:45"));
        assert_eq!(days[&d(2026, 12, 16)].out_time, parse_hm("17:00"));
        assert!(days[&d(2026, 12, 16)].manual_in && !days[&d(2026, 12, 16)].manual_out);
        // Portal entry filled, manual exit kept.
        assert_eq!(days[&d(2026, 12, 17)].in_time, parse_hm("08:00"));
        assert_eq!(days[&d(2026, 12, 17)].out_time, parse_hm("15:45"));
    }

    #[test]
    fn missing_only_inside_proven_range_and_after_work_start() {
        // Critique 12.
        let settings = Settings::default();
        let mut days = BTreeMap::new();
        let mut rec = DayRecord::new(d(2026, 12, 17));
        rec.in_time = parse_hm("08:00");
        days.insert(rec.date, rec);
        // Exit-only day inside range must not become Missing (8).
        let mut exit_only = DayRecord::new(d(2026, 12, 16));
        exit_only.out_time = parse_hm("16:00");
        days.insert(exit_only.date, exit_only);
        // Stale Missing before work start must clear.
        let mut stale = DayRecord::new(d(2026, 12, 10));
        stale.status = DayStatus::Missing;
        days.insert(stale.date, stale);
        detect_missing(
            &mut days,
            &settings,
            &BTreeSet::new(),
            d(2026, 12, 20),
            Some(d(2026, 12, 14)),      // coverage from Mon 14
            Some(d(2026, 12, 15)),      // work started Tue 15
        );
        assert_eq!(days[&d(2026, 12, 10)].status, DayStatus::Work, "before work start cleared");
        assert!(!days.contains_key(&d(2026, 12, 14)), "before work start not flagged");
        assert_eq!(days[&d(2026, 12, 15)].status, DayStatus::Missing);
        assert_ne!(days[&d(2026, 12, 16)].status, DayStatus::Missing, "exit-only");
    }

    #[test]
    fn quiet_hours_defer_not_swallow_and_dedupe() {
        // Critique 25.
        let settings = Settings::default(); // quiet 23:00-06:00
        let today = d(2026, 12, 20);
        let mut days = BTreeMap::new();
        let mut missing = DayRecord::new(d(2026, 12, 17));
        missing.status = DayStatus::Missing;
        days.insert(missing.date, missing);
        let mut late = DayRecord::new(today);
        late.in_time = parse_hm("11:10");
        enrich(&mut late, &settings, &BTreeSet::new(), &BTreeSet::new(), today);
        days.insert(today, late);

        let mut state = crate::store::AppState::default();
        // 23:30 quiet: nothing posted now, both deferred + deduped.
        let out = plan_issue_notifications_at(&days, &settings, today, 23 * 60 + 30, &mut state);
        assert!(out.is_empty());
        assert_eq!(state.deferred_notifications.len(), 2);
        // Re-planning in quiet does not duplicate or lose them.
        let out = plan_issue_notifications_at(&days, &settings, today, 23 * 60 + 45, &mut state);
        assert!(out.is_empty());
        assert_eq!(state.deferred_notifications.len(), 2);
        // Next morning 06:05: deferred flush exactly once.
        let out = plan_issue_notifications_at(&days, &settings, today.add_days(1), 6 * 60 + 5, &mut state);
        assert_eq!(out.len(), 2, "{out:?}");
        assert!(state.deferred_notifications.is_empty());
        // Late dedupe: same day again outside quiet -> no repeat.
        let mut state2 = crate::store::AppState::default();
        let first = plan_issue_notifications_at(&days, &settings, today, 12 * 60, &mut state2);
        assert_eq!(first.len(), 2);
        let second = plan_issue_notifications_at(&days, &settings, today, 13 * 60, &mut state2);
        assert!(second.is_empty(), "late+missing deduped per day: {second:?}");
    }

    #[test]
    fn auto_update_check_interval_and_in_flight_gate() {
        // First ever check (cold start) always runs.
        assert!(should_auto_update_check(1_000, 0, None));
        // Foreground return inside the minute: no re-fetch.
        assert!(!should_auto_update_check(1_030, 1_000, None));
        assert!(!should_auto_update_check(1_059, 1_000, None));
        // At/after the minute: re-check on foreground return.
        assert!(should_auto_update_check(1_060, 1_000, None));
        assert!(should_auto_update_check(9_999, 1_000, None));
        // In-flight fetch blocks even after the interval...
        assert!(!should_auto_update_check(1_120, 1_000, Some(1_100)));
        // ...but a stuck fetch (shell died) stops blocking.
        assert!(should_auto_update_check(
            1_100 + UPDATE_IN_FLIGHT_STALE_SECS,
            1_000,
            Some(1_100)
        ));
        // Clock backwards must not wedge the gate shut.
        assert!(should_auto_update_check(500, 1_000, None));
    }

    #[test]
    fn version_url_is_cache_busted() {
        assert_eq!(
            version_url_busted(VERSION_URL, 123),
            format!("{VERSION_URL}?t=123")
        );
        assert_eq!(
            version_url_busted("https://x/version.json?a=1", 7),
            "https://x/version.json?a=1&t=7"
        );
    }

    #[test]
    fn update_banner_dismissal_vs_manual_override() {
        // Never dismissed: shown.
        assert!(update_banner_visible(31, 30, 0, 0));
        // Same installed version never shows, even if manual/dismissed state is stale.
        assert!(!update_banner_visible(42, 42, 0, 42));
        // Dismissed version: auto check keeps it hidden...
        assert!(!update_banner_visible(31, 30, 31, 0));
        // ...a newer version than the dismissed one shows again...
        assert!(update_banner_visible(32, 30, 31, 0));
        // ...and a manual check surfacing the dismissed version
        // overrides the dismissal for that version only.
        assert!(update_banner_visible(31, 30, 31, 31));
        assert!(!update_banner_visible(30, 29, 31, 31));
    }

    #[test]
    fn update_check_distinguishes_failure_from_latest() {
        // Critique 26.
        assert!(matches!(classify_update_response(false, None, VERSION_CODE), UpdateCheck::Failed(_)));
        assert!(matches!(classify_update_response(true, Some("not json"), VERSION_CODE), UpdateCheck::Failed(_)));
        assert!(matches!(classify_update_response(true, Some("{}"), VERSION_CODE), UpdateCheck::Failed(_)));
        assert!(matches!(
            classify_update_response(true, Some(r#"{"versionCode":99,"apkUrl":"http://x/y.apk"}"#), VERSION_CODE),
            UpdateCheck::Failed(_)
        ));
        assert_eq!(
            classify_update_response(true, Some(r#"{"versionCode":14,"apkUrl":"https://x/y.apk"}"#), VERSION_CODE),
            UpdateCheck::Latest
        );
        assert_eq!(
            classify_update_response(true, Some(r#"{"versionCode":42,"versionName":"2.10.7","apkUrl":"https://x/y.apk"}"#), VERSION_CODE),
            UpdateCheck::Latest
        );
        assert!(matches!(
            classify_update_response(true, Some(r#"{"versionCode":99,"versionName":"9.9.9","apkUrl":"https://x/y.apk"}"#), VERSION_CODE),
            UpdateCheck::Available(_)
        ));
        // Failed check does not burn the day stamp; success does.
        let mut state = crate::store::AppState::default();
        record_update_check(&mut state, &UpdateCheck::Failed("شبكة".into()), d(2026, 12, 20));
        assert!(state.update_checked_at.is_empty());
        assert_eq!(state.update_last_result, "failed");
        record_update_check(&mut state, &UpdateCheck::Latest, d(2026, 12, 20));
        assert_eq!(state.update_checked_at, "2026-12-20");
        assert_eq!(state.update_last_result, "latest");
        assert!(UpdateCheck::Failed("x".into()).message_ar().contains("مقدرناش نتحقق"));
    }

    #[test]
    fn detect_missing_guards() {
        let settings = Settings::default();
        let mut days = BTreeMap::new();
        let mut rec = DayRecord::new(d(2026, 12, 17)); // Thursday, worked
        rec.in_time = parse_hm("08:00");
        days.insert(rec.date, rec);
        // coverage from 2026-12-14 (Monday); today Sunday 2026-12-20.
        // Fri 18 + Sat 19 are weekend; Mon 14, Tue 15, Wed 16 missing.
        detect_missing(&mut days, &settings, &BTreeSet::new(), d(2026, 12, 20), Some(d(2026, 12, 14)), None);
        assert_eq!(days[&d(2026, 12, 14)].status, DayStatus::Missing);
        assert_eq!(days[&d(2026, 12, 16)].status, DayStatus::Missing);
        assert!(!days.contains_key(&d(2026, 12, 18))); // Friday untouched
        assert!(!days.contains_key(&d(2026, 12, 20))); // today never flagged
    }

    #[test]
    fn quiet_hours_wrap_midnight() {
        let (qs, qe) = (23 * 60, 6 * 60);
        assert!(in_quiet_hours(23 * 60 + 30, qs, qe));
        assert!(in_quiet_hours(3 * 60, qs, qe));
        assert!(!in_quiet_hours(12 * 60, qs, qe));
        assert!(!in_quiet_hours(6 * 60, qs, qe)); // end exclusive
        assert!(!in_quiet_hours(22 * 60 + 59, qs, qe));
        assert!(!in_quiet_hours(100, 100, 100)); // disabled window
    }

    #[test]
    fn checkout_reminder_schedule() {
        let settings = Settings::default(); // lead 10, quiet 23:00-06:00
        let today = d(2026, 12, 20);
        let mut rec = DayRecord::new(today);
        rec.in_time = parse_hm("09:45"); // target 17:45, remind 17:35
        let plan = plan_checkout_reminder(Some(&rec), &settings, today, parse_hm("12:00").unwrap()).unwrap();
        assert_eq!(plan.target_out, parse_hm("17:45").unwrap());
        assert_eq!(plan.remind_at, parse_hm("17:35").unwrap());
        assert_eq!(cairo_now(plan.epoch_ms / 1000).1, parse_hm("17:35").unwrap());
        // already past remind time -> none
        assert!(plan_checkout_reminder(Some(&rec), &settings, today, parse_hm("17:40").unwrap()).is_none());
        // checked out -> none
        rec.out_time = parse_hm("17:50");
        assert!(plan_checkout_reminder(Some(&rec), &settings, today, parse_hm("12:00").unwrap()).is_none());
        // disabled -> none
        let off = Settings { reminder_enabled: false, ..Settings::default() };
        rec.out_time = None;
        assert!(plan_checkout_reminder(Some(&rec), &off, today, parse_hm("12:00").unwrap()).is_none());
        // no check-in -> none
        assert!(plan_checkout_reminder(None, &settings, today, parse_hm("12:00").unwrap()).is_none());
    }

    #[test]
    fn update_parse_only_newer_https() {
        let body = r#"{"apkUrl":"https://github.com/ahmed15500/basmety/releases/latest/download/Basmety.apk","notes":"جديد","versionCode":99,"versionName":"9.9.9"}"#;
        let info = parse_update_info(body, VERSION_CODE).unwrap();
        assert_eq!(info.version_code, 99);
        assert_eq!(info.version_name, "9.9.9");
        // same/older -> none (published file is still code 14 today)
        assert!(parse_update_info(body, 99).is_none());
        assert!(parse_update_info(r#"{"versionCode":14,"versionName":"1.13","apkUrl":"https://x/y.apk"}"#, VERSION_CODE).is_none());
        assert!(parse_update_info("not json", VERSION_CODE).is_none());
        assert!(parse_update_info(r#"{"versionCode":99,"apkUrl":"http://insecure/y.apk"}"#, VERSION_CODE).is_none());
    }

    #[test]
    fn last_sync_friendly_and_message_class() {
        let today = Date { year: 2026, month: 12, day: 21 };
        assert_eq!(fmt_last_sync_rel("2026-12-21 00:22:10", today), "النهاردة 12:22 ص");
        assert_eq!(fmt_last_sync_rel("2026-12-20 21:35:00", today), "امبارح 9:35 م");
        assert_eq!(fmt_last_sync_rel("2026-12-05 09:05:00", today), "5 ديسمبر 9:05 ص");
        assert_eq!(fmt_last_sync_rel("", today), "لسه");
        assert!(!is_error_message("تمت المزامنة — 8 بصمة من 4 يوم"));
        assert!(is_error_message("جلسة البوابة انتهت — سجّل دخولك"));
        assert!(is_error_message("نتيجة التقديم مش معروفة — اتأكد من القائمة"));
    }
}
