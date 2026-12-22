# بصمتي — Basmety (Rust rebuild)

## v2.9.0 — professionalism package (حزمة الاحتراف)

- Sync-age indicator («آخر مزامنة من X», warning when stale >6h),
  offline badge; all screens work from last synced data offline.
- Offline request drafts: saved on-device, opened/reviewed/submitted
  only after explicit confirmation when online — never auto-submit.
- Encrypted backup export/import (password, PBKDF2+ChaCha20+HMAC in
  src/pro.rs, SAF share/save/pick). ERP password/cookies never included.
- Diagnostics log in Settings: plain-Arabic summary + copyable log.
- Focused home (entry/remaining/departure/ring), month-end forecast
  (labelled estimate + remaining permissions), visual month calendar
  (attendance/leave/mission/permission/holiday colours, tap = day
  editor; dropdown date pickers stay).
- Smart notifications only: 10-min before 8h end, missed checkout,
  request status change (quiet-hours aware). Monthly summary now
  opt-in (default off).
- Requests search + kind/status filters; designed empty states.
- «ما الجديد» screen after update, confirmation haptics, screen
  transitions; system font-scale via WebView textZoom, aria labels,
  consistent dark theme; Basmety-identity splash, no flash.


## v2.8.6 — crash-loop root fix

- v2.8.5 still crash-looped on Ahmed's realme: the launch-claim guard
  sat in Rust main(), but tao calls ndk_context::initialize_android_context
  in create() BEFORE main() spawns, and a CrashGuard-suppressed activity
  still called native destroy() -> release_android_context() on a
  never-initialized context. Fixed at the right layers: vendored
  ndk-context with idempotent initialize/release, WryActivity rewritten
  with a native-lifecycle guard for suppressed instances, and CrashGuard
  auto-clears crash files stamped by older builds (shown at most once
  per process; traces carry version + crash_epoch).

## v2.8.5 — calendar dropdowns + crash fix + identity cleanup

- Every date entry is a dropdown calendar picker (Arabic months, week
  starting Saturday, today/selected highlighted, month/year dropdowns):
  request date, leave end date, work-start date. Month start/end days,
  period jump (month/settlement) and salary month are dropdowns.
  Stored/portal format stays ISO YYYY-MM-DD.
- Crash fix: activity recreate in the same process (uiMode/fontScale/
  density change) re-entered Rust main and panicked in ndk-context
  double-init. Fixed with a one-shot launch claim in core, full
  configChanges on MainActivity, and launchMode singleTask.
- Removed the external messages/channel feature entirely; the app is
  Basmety only (attendance, requests, salary, settlement, export).

Full Rust rebuild of Ahmed's Basmety attendance app (Kotlin original in
`~/workspace/basmety/`, untouched), now **complete — all four phases**:
Phase 1 proved the toolchain; Phase 2 (v2.1.0) added ERP portal sync +
real data; Phase 3 (v2.2.0) added Requests (الطلبات) with review +
explicit confirmation + read-back verification; **Phase 4 (v2.3.0,
versionCode 20, final) adds Salary (المرتب: slip sync, history, diff,
honestly-labelled estimate), real Excel (.xlsx) export generated in
Rust, own-SVG charts, and
one-time Kotlin data migration** (below). Ahmed confirmed v2.0.2 opens
on his phone; v2.1.0–v2.3.0 are NOT yet device-verified — see the
Arabic device-test checklist at the end.

**APK:** `Basmety-Rust-v2.3.0.apk` — 14,567,555 bytes —
sha256 `0ab8a891bc4320b83e827e4a2ae66bab438c54faa2c559a616c4f9deac162098`

## v2.4.0 — UI redesign (Ahmed: v2.3.0 «شغال تمام بس الشكل زي الزفت»)

Visual-only redesign, no feature/logic/storage changes. Bright premium
Arabic design system (CSS variables in `src/main.rs`, source of truth
mirrored in `design-preview/app.css` with sample-data mockups +
screenshots `design-preview/preview-all.png` / `preview-night.png`,
self-reviewed at phone width before applying):

- **5 themes with Settings switcher** (persisted `themeId` in
  settings.json, default royal purple): البنفسجي الملكي، الأخضر
  الحيوي، الليلي، المؤسسي الذهبي، الدافئ النحاسي — palette values
  from Ahmed's approved `~/workspace/basmety/theme-options/`.
- Home: gradient hero card with big centred 8h progress ring (٪ +
  worked time), glass in/out/target chips; salary net in same hero.
- Bottom nav: 5 primary tabs with SVG icons + labels (الرئيسية،
  الشهر، الطلبات، المرتب، المزيد); الناقص/التسوية/الرسائل/الإعدادات
  in a «المزيد» bottom sheet. Header logo in a white tile.
- All screens restyled via shared classes: white rounded cards, soft
  shadows, status colours, segmented pickers, 48dp+ touch targets,
  toast-style message, styled crash screen. RTL throughout.

**APK:** `Basmety-Rust-v2.4.0.apk` — 14,637,187 bytes — versionCode
**21**, versionName **2.4.0** — sha256
`aecb50e94d2d2e63208435f018d14ca680d5a2d5623e6934524e270cf53bb4a0`.
Verified: dex missing-class check = 0, strings check 0 build paths,
71 Rust tests + 25 request-bridge + 10 salary-bridge JS checks pass.
Ahmed confirmed v2.3.0 works on his phone; v2.4.0 look is his to judge
on device.

## v2.5.0 — ChatGPT critique polish (Ahmed: «خلي شات جي بي تي يساعدك ف التنسيق»)

Critique saved at `design-preview/chatgpt-critique-2026-12-20.md`;
P0+P1+P2 implemented, preview-first (`design-preview/preview-v2.5.html`
+ `preview-v2.5.0.png`, home/month/requests/salary + night theme,
self-reviewed at phone width). Visual-only except two small features:
salary eye hide/show (persisted `hideSalary` in settings.json) and
month day filters (الكل/مكتمل/تأخير/غياب, wired to real loaded days).

- Calm institutional system: ~75% neutral, primary #6D28D9 / dark
  #4C1D95 / light #F1EBFC, bg #F7F8FC, border #E5E7EF, shadow
  `0 2px 8px rgba(23,21,43,.04)`; gradient only in logo + home hero;
  salary card solid dark. Spacing 4/8/12/16/20/24/32, radii 20/14/12,
  buttons 48px, inputs 52px, bottom content padding.
- IBM Plex Sans Arabic embedded offline (arabic+latin woff2 subsets
  400/500/600/700 as base64 @font-face in `assets/font.css.txt`,
  ~197KB raw); type scale per critique, tabular numbers, LTR-isolated
  times/money/percentages, ONE numeral system (Western digits).
- Header 64px/logo 40, per-screen titles (سجل الحضور، الطلبات،
  المرتب، الناقص، التسوية، الرسائل، الإعدادات). Home: greeting+date,
  smaller hero, ring 128px, remaining/checkout hierarchy, punches as
  white cards outside hero, sync as small status line + refresh icon.
- Month: centred selector with arrows, completion % largest (worked
  vs required workday minutes to today), purple-only progress, day
  rows >=76px, working filters. Requests: «طلب جديد» + refresh icon
  in page head, new-request form hidden until opened (prefill opens
  it), balances explained «متبقي X / من أصل Y», portal «فتح» shown as
  «قيد المراجعة» with raw portal status kept visible in the row.
- Salary: solid dark card, net 36/700, eye toggle masks net/lines/
  diff/estimate/history (choice persisted), month selector arrows,
  aligned money rows (no capsules), deductions red, additions green,
  totals rows. Theme picker stays in الإعدادات «المظهر» (never was on
  salary). Bottom nav: Lucide-style SVG 24px stroke 1.8, 72px +
  safe-area, light pill behind active icon only. No emoji in UI
  strings. 5 themes keep working (primary/dark/light per theme,
  shared neutrals, night = dark neutrals).

**APK:** `Basmety-Rust-v2.5.0.apk` — 15,251,587 bytes — versionCode
**22**, versionName **2.5.0** — sha256
`f8a0918ae18917da1896aedbfb208d0c0226ff41dfc6259a2ae97b4d12cc4eb1`.
Same signing cert (cad1c33a…c86f), arm64-v8a + x86_64. Verified: dex
missing-class check = 0, strings 0 build paths (both ABIs), 71 Rust
tests + 25 request-bridge + 10 salary-bridge JS checks pass. Not yet
device-verified — Ahmed judges the look on his phone.

## v2.6.0 — R8 + identity greeting + critique round-2 P0 (21 Dec 2026)

- **R8 shrinking + obfuscation + optimisation** of the Kotlin/AndroidX
  shell replaces plain d8 in `assemble-manual.py` (default; `--no-r8`
  falls back to d8). Keep rules in `proguard-rules.pro` (manifest entry
  points, JNI native holders, @JavascriptInterface bridges, startup
  initializers, ServiceLoader coroutines, CrashGuard readable) +
  aapt2 manifest/resource keeps + AAR consumer rules + Wry keeps
  (minus Wry's blanket package keep, which defeated shell obfuscation).
  Mapping: `mapping-v2.6.0.txt` (deobfuscate crash traces with it;
  CrashGuard names stay readable). Dex 635KB single file, defined
  classes 5456 -> 763; APK 15,251,587 -> 13,224,072 bytes.
  annotation-jvm + annotation-experimental + jetbrains annotations
  added (R8 missing-class errors otherwise).
- **Identity greeting:** generic «صباح الخير، أحمد» removed (was
  hardcoded). Home headline is status-driven with fingerprint-8 motif
  («بصمتك اتسجلت — يومك بدأ», «قربت تكمّل يومك», «يومك اكتمل — بصمتك
  في مكانها», weekend/holiday/leave/mission/no-data variants). Name
  small/secondary only, from portal salary/migration profile or
  Settings «الاسم المعروض» override; absent = no name. No other
  user-visible Ahmed-specific strings (grep: tests/comments only).
- **Ahmed screenshot fixes:** sync success = small bottom toast
  auto-dismiss ~3s (errors/unknown keep dismissible card); header
  safe-area top padding; action buttons compact 52px rows; friendly
  last-sync («النهاردة 12:22 ص»); no-punch hero tightened.
- **Responsive:** verified preview 320/360/393/430 + 360 short-height
  large-font (`design-preview/preview-v2.6-home-*.png`); fluid
  clamp/minmax, hero wraps, no overlap/clipping after fixes.
- **Critique round-2 P0** (`design-preview/critique-round2.md`):
  data-trust (partial sync, field merge, request-list wipe guard,
  submit snapshot verification, unknown/cancel guards, corrupt-file
  quarantine+backup+fsync, missing punch states, after-midnight,
  deterministic enrich, attendance-required definition, proven-range
  missing, salary period/money trust, retryable migration), privacy
  (salary hidden by default + session reveal + FLAG_SECURE salary/
  portal + no net in toast/log + Excel warning; portal domain bar +
  lock, navigation confined to erp.hu.edu.eg, third-party cookies
  off, bridge origin check, https-only open_url/update redirects),
  UI (charts theme colours/viewBox 360, editor/review full sheets,
  day-editor modes, settings validation, settlement/deficit undo,
  quiet-hours defer+dedupe, update-check failure honesty, aria,
  contrast >=4.5, Arabic plurals/status names). Deferred: update
  APK hash (needs published digest), version.json publishing,
  hardware-back in sheets, focus trap, theme-instant vs save model.
- Tests: 104 Rust + 25 request-bridge + 10 salary-bridge pass.
  Dex missing-class = 0, JNI names kept, strings 0 build paths,
  same signing cert cad1c33a…c86f, versionCode 23 / 2.6.0.
  sha256 `681da6560aa2da7ba8f3ddf712db9ecd6577242f7b3a14a8744560a346c08d89`.
  NOT device-verified: R8 + portal confinement + FLAG_SECURE need
  Ahmed's phone test (login with third-party cookies off especially).

## v2.6.1 — requests-sync identity fix (Ahmed screenshot 21 Dec 2026)

Ahmed's v2.6.0 الطلبات screen showed a wall of brown diagnostics:
all three mylists "not complete" (identity unproven, bridge
incomplete, empty unproven) + balances unconfirmed, session alive.
Root causes, all ours:

- JS `tableIdentified` compared form against `'business_trip'` /
  `'time_off'` while the real form ids are `businessTrip` /
  `timeOff` — identity was impossible for مأمورية/إذن, so the
  bridge always reported incomplete.
- Rust identity required a "Status" header; the portal's real
  table header is "State" (fixture-proven on check-in) — identity
  failed for all three kinds. Now Status/State/الحالة accepted,
  EN+AR header variants, hidden-status fallback (date + kind
  column + third known field; URL identity + completeness proof
  still gate replacement). Bare "to" no longer maps "Total" to date.
- Portal uses simple-datatables (`.datatable-info` /
  `.datatable-pagination`, "No entries found"), not DataTables
  classes — pageInfo/pager selectors and placeholder texts fixed,
  reader waits for an identified table/info (AJAX-safe, 8s), scores
  tables by header fields, and walks simple-datatables pages with
  the Next button until the announced total (max 20 pages).
- Balance cards: exact live format was never captured and the old
  regexes invented one. Reader is now tolerant (keyword either
  order EN/AR, `X/Y`, window cut at next type card) and waits for
  cards to render; no number is invented without textual proof.
- UX: partial sync shows ONE short line («المزامنة ما كملتش —
  بياناتك القديمة زي ما هي. جرّب تاني.»); full reasons +
  sanitized structure diagnostics (path, table count, headers,
  row count, page info, balance markers — no row data, no
  credentials) live behind «تفاصيل» with a copy button and in the
  sync log. `lastErrorDetails` persisted alongside `lastError`.

Tests: 106 Rust (+2: State/AR headers all kinds, simple-datatables
empty) + 33 request-bridge JS (+8: identity EN/State, empty,
page-walk, balance variants, diagnostics carry no row data) +
10 salary-bridge. Dex missing-class = 0, strings 0 build paths,
same signing cert cad1c33a…c86f, versionCode 24 / 2.6.1,
13,236,360 bytes, sha256
`1e8d737c4661b94a4904bce4c2a195a5a8201aa25ac2aee97757a803df9284df`.
Mapping: `mapping-v2.6.1.txt`. NOT device-verified: Ahmed retries
requests sync on his phone; success = lists + balances appear and
last-sync stamps; failure = short line + «تفاصيل» screenshot/copy.

## v2.6.2 — silent sync (Ahmed: «المزامنه تتم ف الخفاء بدون ظهور», 21 Dec 2026)

ERP sync (attendance auto-on-open + manual, requests lists/balances,
salary) now runs with NO visible UI: PortalActivity opens in a
hidden window (alpha 0, not touchable/focusable, excluded from
recents, no transition), no «بنزامن…» message, no busy card, no
success toast, no error popup — data and the «آخر مزامنة» timestamp
update in place. Errors (login page, load failure, partial, timeout
watchdog 90s) abort silently and are recorded exactly as before in
state/requests/salary `last_error` + sync log (shown in place on the
home sync-line / tab status), old data preserved, last-full-sync
still stamps only on a proven-complete sync (v2.6.1 semantics
unchanged). Explicit «تسجيل دخول البوابة»/«افتح البوابة» and
prepare/submit/cancel stay visible (review + confirmation safety);
a pending submit/cancel resolution verdict still surfaces.

Tests: 106 Rust + 33 request-bridge + 10 salary-bridge pass.
Dex missing-class = 0, strings 0 build paths, same signing cert
cad1c33a…c86f, versionCode 25 / 2.6.2, 13,232,264 bytes, sha256
`eb48d18dbd754e4260e33eaf8cd1c9e1850cd76767fff30b10ed568cb651e184`.
Mapping: `mapping-v2.6.2.txt`. NOT device-verified: Ahmed checks
that opening the app / tapping sync shows nothing and the timestamp
moves; if the session died, sync stays silent and the home sync-line
says to log in once via the login button.

## v2.8.4 — update check on every foreground return (21 Dec 2026)

Ahmed: «ليه لما بدخل على اي برنامج عملناه مبيحدثش لوحده لازم ادوس
ابحث عن تحديث». Root causes: the auto check ran only in Rust
`startup()` (once per process — resuming from Recents/background
never re-checked), the banner lived only on the Home tab, and
`version.json` was fetched plain from raw.githubusercontent.com
(CDN cache can serve the previous release for minutes after
publishing, so the on-open check said "latest" and only the later
manual press found it).

- **Foreground re-check**: shell `WryActivity.onResume` (assemble
  patch) writes `bridge/foreground.json`; Rust's bridge poll
  consumes fresh stamps and re-runs the auto check. WebView
  `visibilitychange`→visible (the existing salary re-hide listener)
  is a second trigger. Both feed one gate
  (`erp::should_auto_update_check`): ≥60s between auto checks,
  never while a fetch is in flight (stuck fetch stops blocking
  after 180s), clock-backwards safe. Cold start goes through the
  same gate, so onResume+startup never double-fetch. Silent when
  no update/offline, exactly as before.
- **Cache-bust**: URL gets `?t=<epoch>` (`erp::version_url_busted`)
  and the shell fetch sends `Cache-Control/Pragma: no-cache` +
  `useCaches=false` for `check_update` only.
- **Banner on every tab**: lifted from HomeTab to an App-level
  `UpdateBanner`. Dismissal still hides that version from auto
  checks; a manual check that finds a dismissed version surfaces
  the banner again for the session (`erp::update_banner_visible`)
  instead of only a toast with no install path. Manual check
  bypasses the 60s interval but never stacks on an in-flight fetch
  (its result surfaces via `update_manual`).
- Version **2.8.4 / versionCode 31** (2.8.3/code 30 shipped
  concurrently without this fix, so no fold-in), same package/cert
  cad1c33a…c86f. Tests: 130 Rust (+3 gate/cache-bust/banner) + 36
  request-bridge + 10 salary-bridge. Dex missing = 0.
- APKs: `Basmety-Rust-v2.8.4.apk` 13,642,955 B (sha256
  `00aea838…cb67`), `Basmety-v284-arm64.apk` 7,236,738 B (sha256
  `5e6446a1…9984`), `Basmety-v284.zip` 3,792,840 B,
  `Basmety.apk` = arm64 release asset,
  `version.json` code 31 (local only — publish via browser).
- NOT device-verified: onResume signal + visibilitychange trigger
  and banner-on-all-tabs need Ahmed's phone (background the app
  >60s, return, banner appears without pressing anything).

## v2.8.3 — custom month period + portal month filters (21 Dec 2026)

Ahmed: «في الجامعه عندنا كل واحد الشهر بدايته ونهايته بتختلف…
مطلوب منك تاخد بدايه ونهايه كل شهر من المستخدمين» + «بصمات
الدخول والخروج والطلبات بتكون متفلتره بالشهر الحالي والماضي
واليوم، فعايز البرنامج لما يدخل يسحب البيانات يدخل على كل
واحده من الفلاتر دي ويقرا كل حاجه مرتبطه بتاريخ بدايه ونهايه
الشهر المحدد سلفا».

- **Audit finding**: the period engine already existed (Periods.kt
  port: start/end days in Settings, period-based home summary/bank,
  month tab, widgets, monthly summary, PDF) but was undiscoverable,
  the end day was nominal (silently ignored if mismatched), and no
  bridge drove the portal month filters at all.
- **«فترة الشهر» in Settings**: start day + end day inputs; changing
  start auto-derives end (day before next start); a mismatched pair
  is a validation error in Arabic, never silently ignored; live
  preview «فترتك الحالية هتبقى: 21 نوفمبر – 20 ديسمبر 2026».
  `periodSet` persisted; until set, calendar month + gentle Home
  prompt card «شهرك بيبدأ يوم كام؟» → Settings. Feb/short-month
  clamping + year rollover in the existing engine, now tested
  (start 21, start 31 Feb clamp incl. leap, cross-year label).
- **All period math on the user period**: ملخص الفترة, عدّاد
  الأذونات 2/period (boundary-tested), ملخص الفترة widget (title
  now «ملخص الفترة · {label}»), monthly summary notification, PDF
  export; labels carry actual dates, both years across New Year.
- **Sync drives all three portal filters** (الشهر الحالي / الشهر
  الماضي / اليوم) in BOTH bridges: attendance extract and requests
  list find the filter control (select options first, then smallest
  matching button/link/radio outside table/pager; EN+AR labels),
  click/select it, wait for the list to change, walk all pages,
  merge + dedupe across filters (a custom period spans two calendar
  months, hence both month filters). Honest-sync preserved and
  tightened: last-full-sync stamps only when all three filters were
  found+driven and read fully; a missing/short filter = Partial,
  old data kept, never cleared; no filter controls at all in
  requests = one visible-list read honestly marked partial.
  Diagnostics list candidate control labels when a filter is not
  found, for fixing against the real portal.
- **Proven-sync window** widened from fixed 45 days to cover the
  previous custom period start (coverage/work-start still bound
  honesty), so boundary days are never marked absent unproven.
- Version **2.8.3 / versionCode 30**, same package/cert
  cad1c33a…c86f (verified vs v2.8.2). Tests: 127 Rust + 36
  request-bridge (incl. filter merge/dedupe) + 10 salary-bridge.
  Dex missing = 0.
- APKs: `Basmety-Rust-v2.8.3.apk` 13,638,859 B,
  `Basmety-v283-arm64.apk` 7,232,642 B, `Basmety-v283.zip`
  3,792,009 B, `Basmety.apk` = arm64 release asset, `version.json`
  code 30 (publish via browser, not from here).
- NOT device/portal-verified: the real portal's filter control
  labels/shapes are generic EN/AR guesses (fixture is table-only,
  no filter controls) — first sync on Ahmed's phone proves or
  refutes them; diagnostics carry candidates. Period prompt,
  settings preview, widget period label untested on device.

## v2.8.2 — widget clipping fix + automatic portal login (21 Dec 2026)

Ahmed: «اه صلحها» (glass widgets clipped at his ~110dp realme
heights) + «انا عايز كله يتم اوتوماتيك يحفظ الباسورد واليوزر
ويدخل لوحده» after a مأمورية submit died on session expiry.

- **Three widget size buckets** (Rust `widget_bucket` + shell mirror,
  thresholds tested): Compact (<170dp wide or <70dp tall, headline +
  essential line, title yields under 55dp), Short (70–134dp: smaller
  padding/ring/chips/fonts, essential line always fits), Full
  (>=135dp, original glass). حالة اليوم entry→checkout, تنبيه
  الانصراف countdown+detail, and both month-chip rows no longer clip.
- **Automatic portal login**: credentials entered once in Settings,
  stored only AES-256-GCM encrypted with an Android-Keystore key
  (ciphertext in app-private prefs, allowBackup=false, never logged,
  sent only to the ERP login form on the ERP origin). Auto re-login
  on session expiry incl. silent sync; a confirmed submit bouncing
  to login before any click re-logs-in and retries the same step
  once (after a click: never auto-resubmit). Settings shows saved
  username + «مسح بيانات الدخول المحفوظة» (also deletes the key).
  Wrong password/captcha/OTP falls back to honest manual login.
- Version **2.8.2 / versionCode 29**, same package/cert
  cad1c33a…c86f (verified vs v2.8.1). Tests: 122 Rust (incl. bucket
  thresholds + retry-once logic) + 33 + 10 bridge. Dex missing = 0.
- APKs: `Basmety-Rust-v2.8.2.apk` 13,610,187 B,
  `Basmety-v282-arm64.apk` 7,220,354 B, `Basmety-v282.zip`
  3,785,994 B, `Basmety.apk` = arm64 release asset (publish +
  version.json code 29 via browser, not from here).
- NOT device-verified: short-bucket fit on his launcher, auto-login
  form fill on the real portal, retry-after-expiry end to end.

## v2.8.1 — glass widgets + 12-hour clock (21 Dec 2026)

Ahmed chose proposal A «زجاجي» («اعمل اول واحد») + «وخلي الوقت ١٢
ساعه مش ٢٤».

- **Glass widgets**: frosted translucent cards (semi-transparent
  drawable gradient + thin light border; RemoteViews has no real
  backdrop blur), حالة اليوم flagship in royal lavender with
  fingerprint-watermark + progress-ring bitmaps drawn by the shell,
  other five widgets neutral glass, «يدوي» small neutral badge,
  big numerals/small titles, month summary as chips, permissions
  «2 من 2» big, تنبيه الانصراف = big countdown duration + one
  detail line + thin progress bar. Bundled subset Noto Kufi Arabic
  (OFL, ~76KB/weight) as res/font. Customization (per-instance
  content, resizable adaptive compact/full) and silent sync
  untouched; quick actions still deep-link, never auto-submit.
- **Bug fixed**: تنبيه الانصراف duplicated «يومك اكتمل — خرجت …»
  (primary+secondary both status). Countdown detail now computed
  once in Rust (`countdown_detail_ar`) + shell dedupe guard;
  regression test asserts the line appears once.
- **12-hour clock everywhere shown**: widgets, app pages,
  notifications «08:56 ص» / «05:56 م» with Unicode directional
  isolates; PDF/XLSX plain 12h. Storage/machine formats and time
  INPUT fields stay 24h `HH:mm`; countdown durations unchanged.
- Version **2.8.1 / versionCode 28** (internal constants + Cargo
  bumped too). Same package/signing cert cad1c33a…c86f (verified
  vs v2.8.0). Tests: 120 Rust + 33 request-bridge + 10
  salary-bridge pass. Dex missing-class = 0.
- APKs: `Basmety-Rust-v2.8.1.apk` 13,577,251 B (arm64+x86_64),
  `Basmety-v281-arm64.apk` 7,203,802 B, `Basmety-v281.zip`
  3,768,143 B for WhatsApp, `Basmety.apk` = arm64 release asset
  (publish + version.json code 28 via browser, not from here).
- NOT device-verified: glass look over his wallpaper, ring/
  watermark rendering, chips wrapping at his widget sizes, font
  shaping in RemoteViews, 12h labels on device.

## v2.8.0 — six widgets + manual punch + update check on open (21 Dec 2026)

Ahmed: «اول ما اليوزر يفتح البرنامج يدور على تحميل تحديث لو فيه» +
«اليوزر يقدر يعملها كاستوميزين بناء على الهاتف» + «اعمل كله لو ينفع»
(all six widgets) + «عايز برضه اليوم اقدر اعمله بصمه مانيوال» +
«مش كله شرط بالسيستم».

- **Update check on EVERY app open** (was once/day): silent; banner
  «في نسخة أحدث» with «حدّث دلوقتي» downloads inside the app and
  hands to the Android installer (user confirms; never silent
  install); offline/no-update = silence. Settings button renamed
  «البحث عن آخر تحديث». Channel: existing public repo
  ahmed15500/basmety `version.json` -> releases/latest/download/
  Basmety.apk. NOTE: version.json on GitHub still says code 14 until
  a v2.8.0 release with asset `Basmety.apk` is published and the
  json bumped to code 27 (prepared locally as `version.json`) —
  bumping the json before the asset exists would offer the old
  v1.13 APK. v2.8.0 (code 27) will not prompt to update to itself.
- **Six widgets**, separate picker entries, each instance
  customizable via config screen (choose content), resizable with
  adaptive layout (compact <170dp wide or <70dp tall = headline
  only; full = headline + detail + progress bar where relevant):
  حالة اليوم (entry, expected checkout, progress), عدّاد الأذونات
  (remaining of 2, 2h each), ملخص الشهر (attendance/late/no-punch,
  missions/leave/permissions), أزرار سريعة (إذن راحة / مأمورية
  deep-link into the form — submission still needs explicit in-app
  confirmation), حالة آخر طلب, تنبيه الانصراف (countdown; the
  10-min notification from v2.7.0 unchanged). All data from local
  synced/manual records via files/widget.json; widgets never
  trigger sync, silent sync untouched.
- **Manual بصمة for today** (existing day editor, now first-class):
  «بصمة يدوية لليوم / تصنيف» on home, «دخول/خروج دلوقتي (يدوي)»
  quick-fill, labelled «يدوي» in home + widgets. Fully local —
  works with no portal login/sync, nothing submitted to the
  portal, never presented as official. Merge rule reversed per
  honesty constraint: official portal punch supersedes the manual
  one per field and clears its manual flag; a field the portal has
  not reported keeps the manual value.
- Version bumped to **2.8.0 / versionCode 27** (six widgets +
  manual-punch semantics justify minor). Same package
  com.ahmed.basmety, same signing cert cad1c33a…c86f.
- Tests: 120 Rust + 33 request-bridge + 10 salary-bridge pass
  (merge tests updated to official-wins; widget manual-label
  asserted). Dex missing-class = 0.
- APKs: `Basmety-Rust-v2.8.0.apk` 13,507,084 B (arm64+x86_64),
  `Basmety-v280-arm64.apk` 7,133,635 B, `Basmety-v280.zip`
  3,721,952 B for WhatsApp. `Basmety.apk` = arm64 copy named for
  the GitHub release asset.
- NOT device-verified: widget picker/config/resize on his realme
  launcher, quick-action deep link landing in the form, update
  banner/download/install flow, manual punch + widget label.

## v2.7.0 — the 9 approved additions (Ahmed: «تمام اعملهم», 21 Dec 2026)

All nine proposals Ahmed approved, on top of v2.6.2 silent sync
(unchanged semantics). New settings (migration-safe defaults):
`bgSyncEnabled=true`, `forgottenAlertEnabled=true`,
`monthlySummaryEnabled=true`, `themeAuto=true`, `appLockEnabled=false`.

1. **Periodic silent background sync** (~hourly): AlarmManager
   inexact-repeating → `BgSyncReceiver` → hidden PortalActivity
   silent sync, never a notification; boot/package-replaced re-arm.
   Honest limit: best-effort only — Doze/OEM battery savers batch
   inexact alarms and Android 10+ background-activity rules may
   silently block the hidden launch; result applies on next app open.
2. **10-min-before-8h notification**: already existed
   (`plan_checkout_reminder`, lead default 10 from actual check-in);
   kept as-is.
3. **Forgotten check-out alert** (`features::plan_forgotten_checkout`,
   id 9202): scheduled at target+5min, or immediate once/day if
   already passed with no check-out; cancelled when check-out syncs.
4. **Home-screen widget** (`BasmetyWidgetProvider`): check-in +
   remaining («فاضل X س Y د»), tap opens app; refreshes on
   `update_widget` (load/sync/save) + 30-min system period (minimum,
   often batched — remaining can be stale between refreshes).
5. **Monthly summary notification** (id 9203) at 09:00 on the next
   period start: attendance/late/permissions-used-of-2/missions/leave
   from stored data (`features::monthly_summary`), re-armed with
   fresh text on every app refresh; disabling cancels it.
6. **Permission counter**: «استخدمت X من 2 — فاضلك Y» atop the
   new-request form + home period summary (`permission_counter`).
7. **Auto dark mode**: `themeAuto` + CSS
   `@media (prefers-color-scheme: dark)` night neutrals over the
   chosen theme; manual theme picker unchanged.
8. **Biometric app lock** (opt-in): framework BiometricPrompt
   (BIOMETRIC_WEAK|DEVICE_CREDENTIAL on SDK≥30), full-screen lock
   view, nothing rendered while locked; cannot enable/persist when
   no biometric/device credential exists (no lockout path).
9. **PDF month export** (`src/pdf.rs`, own writer, no new crates):
   Arabic shaped correctly via embedded subset Noto Naskh
   (`assets/noto-naskh-arabic-subset.ttf`, 36,864 B, OFL) +
   presentation-form shaping + ToUnicode; attendance/settlement
   only, no salary data (hence no salary confirm). Sample rendered
   and eyeballed (pdftoppm) + pdftotext/Ghostscript clean.

Tests: 120 Rust (+14: features 7, pdf 6, store migration 1) +
33 request-bridge + 10 salary-bridge pass. Dex missing-class = 0,
strings 0 build paths, same signing cert cad1c33a…c86f,
versionCode 26 / 2.7.0, 13,486,440 bytes, sha256
`d539fa2e1e9b23b23de59fb455c5a22b8ba630c945d92e791d414f213e4c9270`.
Mapping: `mapping-v2.7.0.txt`. NOT device-verified: widget
placement/refresh, notification permission + exact-alarm grant,
biometric prompt, auto-dark following system, bg-sync timing on
his realme (OEM battery policy may defer/block it).

## Architecture

- **UI:** Dioxus 0.7 (Rust RSX) rendered in an Android WebView — chosen
  because ERP integration needs an in-app WebView with the user's signed-in
  ERP session + JS injection (erp-bridge), and Arabic RTL must render
  correctly (`dir="rtl"`, `supportsRtl=true`).
- **Logic:** all Rust. `src/core.rs` ports the Kotlin rules
  (`DayCalc.enrich`, `Periods`, `Settlement`, `Models`): flexible
  entry 07:30–10:30 (not late), 8h day from actual entry,
  late/early/overtime/deficit, weekend/holiday/leave handling, missing
  days, start-anchored configurable month period, settlement needs,
  permissions bank (2/period × 120 min), month summary.
  `src/erp.rs`: extraction-result + check-in HTML parsing (fixture-
  tested), honest sync application, missing-day detection, checkout-
  reminder scheduling, quiet hours, update check, Africa/Cairo time.
  `src/store.rs`: local storage in Kotlin-compatible file shapes.
  `src/requests.rs` (Phase 3): request models/validation, mylist
  HTML/row parsing, balance parsing, submit state machine, open-request
  reminders. Phase 4: `src/salary.rs` (tolerant slip parsing, estimate),
  `src/xlsx.rs` (own OOXML writer + export), `src/charts.rs` (own
  SVG), `src/migrate.rs` (Kotlin SharedPreferences import).
  `src/json.rs`: dependency-free JSON.
  **71 unit tests** (`cargo test --lib`) + 35 JS bridge checks
  (`node test/test_requests_bridge.js` 25 +
  `node test/test_salary_bridge.js` 10, jsdom mocks only).
- **Shell:** Arabic RTL, Kotlin app's dark-violet identity + logo,
  bottom navigation: الرئيسية، الشهر، الناقص، التسوية، الطلبات،
  المرتب، الرسائل، الإعدادات — all on real synced data.
- **Identity:** package `com.ahmed.basmety`, versionCode **20**,
  versionName **2.3.0**, signed with the existing Basmety keystore —
  installs as an update over the Kotlin app / v2.0.2.
  ABIs: `arm64-v8a` + `x86_64`, minSdk 26, targetSdk 35,
  `allowBackup=false`, `usesCleartextTraffic=false`.

## Build

Prereqs in this VM: Rust (`~/.cargo/bin`, targets
`aarch64-linux-android` + `x86_64-linux-android`), NDK r27c at
`~/android-sdk/ndk/27.2.12479018`, SDK build-tools 35 / platform 35,
JDK 17 at `~/workspace/tools/jdk17`, `dx` 0.7.3 (prebuilt binary in
`~/.cargo/bin/dx`; `cargo install dioxus-cli` was too slow here).

```bash
export PATH=$HOME/.cargo/bin:$PATH
export ANDROID_HOME=$HOME/android-sdk ANDROID_SDK_ROOT=$HOME/android-sdk
export NDK_HOME=$HOME/android-sdk/ndk/27.2.12479018
export ANDROID_NDK_HOME=$NDK_HOME
export JAVA_HOME=$HOME/workspace/tools/jdk17
export TMPDIR=$HOME/workspace/tools/tmp   # /tmp is only 512M here

cargo test --lib                          # core logic tests (host)
dx build --platform android --release                                   # x86_64 .so
dx build --platform android --release --target aarch64-linux-android    # arm64 .so
python3 assemble-manual.py                # -> Basmety-Rust-v2.3.0.apk (signed)
python3 dex-check.py Basmety-Rust-v2.3.0.apk   # missing-class check, must be 0
node test/test_requests_bridge.js         # JS bridge mock checks (25)
node test/test_salary_bridge.js           # salary reader mock checks (10)
```

Notes / deviations:

- `dx build` compiles the Rust native libraries and generates the Gradle
  project, then fails at Gradle assembly: the Gradle daemon/wrapper cannot
  communicate/download behind this VM's authenticated egress proxy
  (same known issue documented in the Kotlin app's
  `manual-build/build_manual.sh`). `assemble-manual.py` therefore mirrors
  the Kotlin manual pipeline: download AndroidX AARs (appcompat/webkit +
  transitives) → aapt2 compile/link → kotlinc the Dioxus Kotlin shell →
  d8 → package `.so`s → zipalign → apksigner with the existing keystore
  (password read at runtime from `~/workspace/basmety/signing/SIGNING.txt`,
  never printed or stored here).
- **v2.0.0 launch crash (fixed in 2.0.1):** the manual aapt2 link only
  generated `com.ahmed.basmety.R`, but AndroidX library classes reference
  their own R classes (`androidx.appcompat.R$styleable`, `androidx.core.R$*`,
  … — 17 library packages). AGP generates an R.java per library package;
  raw aapt2 does not unless told. On Ahmed's phone the app died instantly
  («بصمتي keeps stopping») with NoClassDefFoundError when AppCompatActivity
  touched appcompat's R. Fix: `assemble-manual.py` now passes
  `--extra-packages` with every AAR's package name (read from its manifest)
  to aapt2 link. Verified by diffing dex type references vs defined
  classes: v2.0.0 was missing all library R classes, v2.0.1 is missing
  none (d8 now splits into classes.dex + classes2.dex; native multidex,
  minSdk 26, no MultiDexApplication needed).
- **v2.0.1 still crashed on Ahmed's phone (round-2 fix in 2.0.2):**
  dex type-reference diff on v2.0.1 found exactly 3 referenced-but-
  undefined non-framework classes — `SavedStateHandleSupport`,
  `SavedStateViewModelFactory` (androidx.lifecycle:
  lifecycle-viewmodel-savedstate, a transitive dep of fragment/activity
  Gradle pulls automatically) and
  `com.google.common.util.concurrent.ListenableFuture` (guava jar,
  concurrent-futures' compile dep, implemented by ResolvableFuture).
  Both artifacts added to `assemble-manual.py`; v2.0.2 dex check:
  0 missing. Also: kotlinc `-jvm-target 1.8` (was 17; generated Gradle
  project uses 1.8), native lib linked with 16 KB max page size, and a
  **crash-capture safety net**: `CrashApplication`/`CrashGuard`
  (injected by assemble-manual.py into the generated shell) installs an
  uncaught-exception handler that writes `files/crash-java.txt` and
  shows the stack trace on screen; the Rust panic hook writes
  `files/crash-native.txt`, shown on next launch — so any remaining
  crash produces a screenshot-able exception instead of the bare
  "keeps stopping" dialog.
- `material` 1.8.0 AAR is omitted in manual assembly: the shell doesn't
  use it and its res styleables conflict with appcompat under raw aapt2
  (AGP normally merges them).
- Dioxus dependency is Android-target-only in `Cargo.toml` so host
  `cargo test` doesn't pull desktop GTK/WebKit system libraries.
- `build-apk.py` is the Gradle-based alternative (patch + assemble + sign)
  for an environment where Gradle works; it is not the path used here.

## Hardening (release)

- `[profile.release]`: `strip = true`, `panic = "abort"`,
  `codegen-units = 1`, `lto = true`, `opt-level = 3`, `debug = false`.
- `.cargo/config.toml`: `-C strip=symbols` and
  `--remap-path-prefix` for the cargo registry and project paths.
- Logo embedded as base64 instead of Dioxus `asset!` (which embeds the
  absolute build-machine source path in the binary).
- No secrets, API keys or credentials anywhere in the app.

### What remains visible in the APK (honest list)

Verified with `strings`/`llvm-readelf` on the final APK's `.so`s:
stripped, no `.debug`/`.symtab` sections, no `/home/hatch/...` or
project source paths. Still visible to anyone who extracts the APK:

- The Dioxus WebView shell: Kotlin/Java class names in `classes.dex`
  (dev.dioxus.main.*), AndroidX libraries, manifest, permissions
  (INTERNET, POST_NOTIFICATIONS, SCHEDULE_EXACT_ALARM,
  RECEIVE_BOOT_COMPLETED, REQUEST_INSTALL_PACKAGES, ACCESS_NETWORK_STATE), resources/icons, app name.
- UI strings (Arabic labels, CSS) inside the native library — the RSX
  UI compiles to native code, but text literals are readable.
- Dependency crate names/versions + source file names in panic-location
  strings (paths remapped to `/cargo/...`, e.g.
  `/cargo/index.crates.io-.../anyhow-1.0.105/src/error.rs`), and
  `src/main.rs` as a bare file name.
- Endpoints are readable strings (erp.hu.edu.eg portal URLs incl.
  salary_slip, raw.githubusercontent.com
  version.json, presidency.eg holidays),
  exactly as in any Android app. No credentials exist client-side:
  the ERP password is typed into the university page itself and is
  never received, stored, logged or backed up by the app. Logic itself is native-compiled Rust
  (LTO, stripped) — no Dart/Kotlin-style file tree, no readable source,
  but a determined analyst with Ghidra can still study behaviour.
  Real protection = no secrets client-side + server-side checks.

## Phase 2 includes (v2.1.0)

1. **Portal login + fingerprint sync.** Separate shell-side
   `PortalActivity` (own WebView; the Dioxus UI itself lives in a
   WebView) loads `erp.hu.edu.eg/hri/en/check_in_out` (login bounces
   to `/hri/en/login` in-page), desktop UA + forced `width=1280`
   viewport (the proven Kotlin v1.13 recipe), session cookie persists
   across launches via CookieManager. **No password is stored at all**
   — Ahmed types it into the university page; app code never receives
   it (stronger than encrypted storage; nothing to leak or back up).
   Extraction injects Ahmed's proven `assets/browser_extract.js`
   (copied into this repo + APK assets); results return as JSON and
   Rust merges them (earliest IN / latest OUT, preserve classification
   / permission / manual entry, enrich, guarded missing-day detection
   over a 45-day window, honest-zero = failure with Arabic message,
   session-expired → Arabic re-login message, snapshot diagnostics in
   the sync log). Rust HTML parser port is unit-tested against
   `~/workspace/basmety/fixtures/erp-checkin-page1-desktop.html`
   (all 10 events / 5 days) + Arabic-digit/hidden-cell/proximity cases.
2. **Real-data screens.** Home (today in/out/target/progress, sync
   status, update banner, missing alert, period summary), Month
   (period prev/next, summary, day rows), الناقص (deficits + permissions
   bank with إذن suggestions, missing days + classification, overtime),
   التسوية (per-part إذن/مأمورية/لسه, whole-day leave, entered-on-system),
   Settings (work rules, month period, quiet hours, reminder, auto-sync,
   portal/session, notification permission, holidays, update, sync log).
   Manual entry + classification (leave types / مأمورية + destination,
   destination required) via the day editor; manual times are never
   overwritten by sync.
3. **Storage.** `days.json` / `settlements.json` / `holidays.json` /
   `diag.json` in the files-dir root in the Kotlin app's exact shapes —
   installing over the Kotlin app keeps existing data; settings/state
   are Rust JSON (`settings.json`, `state.json`). Atomic tmp+rename writes.
4. **Holidays.** Bundled `egypt_holidays.json` (28 entries, embedded +
   APK asset) with presidency.eg refresh (Kotlin HolidayImporter port;
   shell fetches, Rust parses; <5 parsed → keep bundled, Arabic message).
5. **Checkout reminder + notifications.** Rust computes target
   (in + required hours) and remind-at (lead minutes, default 10);
   shell schedules AlarmManager (exact when allowed, else
   allow-while-idle), `ReminderReceiver` re-checks quiet hours
   (default 23:00–06:00, editable) before posting, `BootReceiver`
   reschedules after reboot. POST_NOTIFICATIONS runtime permission
   requested from an Arabic settings card; exact-alarm status shown
   with a settings deep-link. Missing-days / late-entry notifications
   planned in Rust, deduped, quiet-hours respected.
6. **In-app update check.** Daily + manual check of
   `raw.githubusercontent.com/ahmed15500/basmety/main/version.json`
   (shell fetches, Rust compares versionCode); banner with notes,
   «حدّث دلوقتي» downloads inside the app with progress and hands the
   APK to the system installer via FileProvider; «لاحقًا» dismisses that
   version. Never forced. NOTE: the published version.json is still
   code 14, so no update is offered until Ahmed publishes a release
   with code ≥19 and updates version.json.
7. **Auto-sync on open** when the portal session is known alive and
   the last sync is stale (>60 min) — the portal flashes open, reads,
   and returns. Toggleable in Settings. **Background periodic sync is
   deferred** (see below).

### Bridge design (Rust ↔ Kotlin shell)

Kotlin is a thin bridge only (`shell/BasmetyShell.kt`, copied into the
generated Dioxus shell by `assemble-manual.py`; crash capture kept).
All decisions/parsing/scheduling logic is Rust. Communication is JSON
files in `files/bridge/` (app-private):

- Rust → shell: one `cmd-<seq>.json` per command (queue, so rapid
  commands never overwrite each other); a shell poller thread
  (started by `CrashApplication.onCreate`) executes each seq once:
  `open_portal`, `clear_session`, `request_notifications`,
  `perm_status`, `schedule_reminder`, `cancel_reminder`,
  `notify_now`, `check_update`, `download_update`,
  `refresh_holidays`, `open_exact_alarm_settings`,
  `open_install_settings`, `open_app_settings`.
- Shell → Rust: `portal_result.json` (extraction payload),
  `portal_progress.json`, `portal_snapshot.json`, `session.json`
  (alive/login hint), `perm.json`, `update_result.json`,
  `update_progress.json`, `holidays_page.html` + `holidays_result.json`.
  The Rust UI polls these (~0.9 s) and applies results.
- `assemble-manual.py` also injects the manifest entries
  (PortalActivity, ReminderReceiver, BootReceiver, permissions),
  copies `browser_extract.js`/`egypt_holidays.json` into APK assets,
  and patches `WryActivity` (weak activity ref for the permission
  request + result hook). kotlinx-coroutines jars were added to the
  d8 inputs: lifecycle/fragment reference `kotlinx.coroutines.flow.*`
  (4 referenced-but-undefined classes, pre-existing in v2.0.2);
  `python3 dex-check.py` now reports **0 missing non-framework classes**.

### Verification (this build, VM-side only — NOT device-verified)

- `cargo test --lib`: **34 passed** (core 12, json 4, store 7, erp 11
  incl. the real fixture, honest-zero/login sync, merge preservation,
  reminder/quiet/update/Cairo-time).
- `apksigner verify` OK (v2+v3, existing Basmety cert), `zipalign -c` OK,
  aapt2 badging: `com.ahmed.basmety` versionCode 18 / 2.1.0, minSdk 26,
  targetSdk 35; manifest carries PortalActivity/receivers/permissions,
  `allowBackup=false`.
- Dex missing-class check: **0** (referenced 6427, defined 5441).
- Strings: no `/home/hatch`, no keystore/password/secret material in
  either `.so` or the dex files; endpoints + Arabic UI strings visible
  as documented above. Same hardening (strip/LTO/panic=abort/remap).
- No real ERP login/submission was attempted from this VM; fixture and
  mock tests only. Portal behaviour on Ahmed's phone is unproven until
  he runs the checklist below.

### Deferred, with reasons

- **Background periodic sync** (every ~15–30 min without opening the
  app): deferred. The proven reader needs a rendered WebView page;
  running a hidden WebView from a background service/receiver is
  unreliable under modern Android background limits and risks the
  session. Auto-sync on open (approved) + manual sync cover Phase 2;
  revisit with a foreground-service design if Ahmed wants it.
- **Requests submission** — done in Phase 3 (v2.2.0, above).
  **Salary** — Phase 4 as planned.
- **ERP leave dates sync** (leave_mylist): not in Phase 2 scope;
  classification + settlement cover missing days locally.
- Excel export, charts, Kotlin SharedPreferences
  settings migration (days/settlements/holidays migrate via files;
  work-rule settings start from the same defaults and are editable).

## Phase 3 includes (v2.2.0)

Form facts are the live-verified 2026-12-18 ones (erp-bridge v3):
مأمورية عمل only, Attendance State بصمة دخول/بصمة خروج/يوم (يوم = duration
in days), readonly date, duration, location; إجازة types Annual 15 /
Emergency 6 / Compensatory / Sick 100% / Without Pay with the single
readonly «Date From/To» range field; إذن راحة only, on بصمة دخول/خروج,
no time fields, 2/month × 2h. Lists: `business_trip_mylist`,
`leave_mylist`, `time_off_mylist`; status «فتح» = Open.

1. **الطلبات tab.** «زامِن الطلبات والأرصدة» sequences the three mylist
   pages + the leave/time-off application pages (balance cards) in
   PortalActivity, injecting `assets/requests_bridge.js` (erp-bridge v3
   inspect/fill logic + mylist reader). Rust parses rows by header
   mapping with content heuristics as fallback (exact mylist columns
   were never captured live, so no fixed column order is assumed),
   merges the three lists, shows balances (leave types + إذن
   available/total/pending), last-sync time, status tags, open age,
   and session-expired handling (portal stays open for login, then
   «▶ تنفيذ» resumes the same step — nothing was submitted).
2. **New-request forms (Arabic)** for the three types with validation
   mirroring the portal: location required for مأمورية, real calendar
   dates, duration > 0, إذن attendance only بصمة دخول/خروج, monthly-limit
   warning from local synced data + known balance, zero known balance =
   blocker, duplicate-open warning. Unknown balance is never invented —
   the prepare step re-checks the live page.
3. **Submit safety flow.** «فحص ومراجعة» opens the portal form:
   waitForReady → inspect → fill (library APIs first) → read-back.
   The Arabic review screen shows the exact chosen values AND the
   read-back from the portal form, plus any blockers (unknown required
   field, option not found, zero balance, read-back mismatch) — with
   blockers there is no confirm button. Submit happens only after
   Ahmed's explicit «أيوه، قدّم الطلب ده» tap; the submit trip
   re-fills, requires the read-back to still match the reviewed
   values, clicks Apply exactly once (JS + Rust `SubmitGuard`
   one-time guard, double-tap safe), then navigates to mylist and
   read-back verifies the new request (kind + date + attendance/type).
   Outcomes are reported honestly: verified / provably not submitted
   (no click, or portal validation alerts + absent from a successfully
   read list) / **unknown** (clicked but unverifiable — persisted
   pending record, banner instructing to check mylist, and no
   auto-retry path exists; a new prepare is blocked until Ahmed syncs
   and explicitly acknowledges). A verified whole-day مأمورية/إجازة
   also classifies the day and marks the settlement entered-on-system.
4. **Cancellation.** Sync records whether each open row exposes a
   cancel/delete action in the portal list. If it does: in-app
   two-step confirmation → click that row's action once (ambiguous
   multi-row match = abort, nothing clicked; in-page modal confirm
   and JS `confirm()` are handled because Ahmed already confirmed
   in-app) → reload mylist and read-back. If no cancel action is
   visible for a row, the UI says so and deep-links to the portal
   list. No endpoints are invented.
5. **Open-request reminders.** A request still «فتح»/pending beyond a
   configurable threshold (default 3 days, editable in the الطلبات
   tab; age from submission date if listed, else first-seen, else a
   past request date) triggers one notification, deduped per request
   (re-remind after 7 more days), quiet-hours respecting, checked on
   startup and after each requests sync.
6. **Quick-request defaults.** Deficit rows (الناقص) prefill an إذن on
   the right punch/date; missing days prefill مأمورية (يوم) or إجازة;
   unsettled settlement entries prefill إذن/مأمورية for that date.
7. **Storage.** `requests.json` (merged requests, balances, last sync,
   pending-submit record, reminder dedupe) + `openRequestDays` setting.
   Still no password stored anywhere; the portal session cookie only.

### Verification (this build, VM-side only — NOT device-verified)

- `cargo test --lib`: **54 passed** (Phase 2's 34 + 20 requests:
  mylist HTML parsing for all three lists, balance text/JSON parsing,
  validation/blockers, payload shapes, prepare-result parsing, submit
  guard one-time/unknown, merge first-seen, read-back matching, open
  reminders threshold/dedupe, persistence roundtrip, prefills).
- `node test/test_requests_bridge.js`: **25/25 jsdom mock checks**
  (mylist read, prepare fills without Apply, submit clicks Apply
  exactly once and refuses a second, review-mismatch and zero-balance
  abort before Apply, cancel + modal confirm, no-action/ambiguous/
  not-found, login-page guards, balances). The original erp-bridge
  suite (`~/workspace/basmety/erp-bridge/test/test_bridge.js`) still
  passes unchanged; submit/cancel live only in the app asset, keeping
  erp-bridge's no-submit-by-design contract intact.
- `apksigner verify` OK (v2+v3, same cert as v2.1.0), `zipalign -c` OK,
  aapt2 badging: `com.ahmed.basmety` versionCode 19 / 2.2.0.
- Dex missing-class check: **0** (referenced 6434, defined 5448).
- Strings: no `/home/hatch`, keystore or password material in either
  `.so` or the dex files; `assets/requests_bridge.js` is in the APK.
  Same hardening (strip/LTO/panic=abort/remap-paths).
- **No real ERP login, submission or cancellation was attempted from
  this VM** — mocks/fixtures only. Portal behaviour (exact mylist
  columns, Apply button label, cancel action presence, post-submit
  navigation) is unproven until Ahmed runs the checklist below.

### Deferred in Phase 3, with reasons

- **Attachment upload for مأمورية:** the portal field is optional and
  a WebView file-picker flow needs on-device testing; submit without
  attachment, or attach on the portal. Deferred, not faked.
- **Mylist pagination beyond DataTables API:** the reader uses the
  DataTables API (all rows) when exposed, else the rendered table;
  a server-paginated list without that API would show the first page
  only — the sync result carries page info for diagnosis if Ahmed's
  list ever grows past one page.
- Background periodic sync, salary, Excel, charts: later
  phases as before.


## Phase 1 included

Dioxus Android shell (RTL Arabic, Basmety identity), Rust core rules +
tests, signed installable-as-update APK, hardened release, crash
capture (kept in Phase 2).

## Phase 4 includes (v2.3.0) — final phase

1. **Salary (المرتب tab).** «زامِن المرتب من البوابة» opens
   PortalActivity on `/hri/en/salary_slip` and injects
   `assets/salary_bridge.js` — a read-only collector (headings, tables
   with headers/rows, label:value pairs incl. the selected period
   option, page text; waits for the page to settle; never clicks or
   changes anything; login page = stay open for sign-in, then
   «▶ قراءة المرتب»). All interpretation is Rust (`src/salary.rs`):
   header mapping (description/amount, separate earnings/deductions
   columns) + label heuristics (basic/allowance/overtime vs
   insurance/tax/deduction, totals rows, net), section-header rows,
   Arabic-Indic digits, thousands/decimal separators, parenthesised
   negatives, employee name/id/department/job when present, period
   from pairs/headings/text (English/Arabic month names, YYYY-MM,
   MM/YYYY). The exact live layout was never captured, so no column
   order is assumed; diagnostics (tables/rows/headings) land in the
   sync log, and an unreadable page fails honestly with that
   diagnostics instead of inventing a slip. Slips are stored in
   `salary.json` by month (re-sync replaces), shown with earnings /
   deductions breakdown + net, history list (tap to view), salary
   history bar chart, and month-over-month diff (net + per-line).
   Money is integer piasters end to end.
   **Estimate:** current-period net estimated from the latest slip
   ± locally known attendance effects — unpaid-leave days classified
   locally, unsettled deficit minutes, overtime only when the slip
   already pays an overtime line — at daily rate = basic/30 (else
   total earnings/30, labelled weaker). Unclassified missing days
   warn instead of silently deducting. Labelled «تقدير — مش رقم
   رسمي» with assumptions listed; with no net or no rate basis it
   refuses honestly instead of guessing. If the latest slip already
   is the current month, it says the figure is official.
2. **Excel export.** Real `.xlsx` generated in Rust (`src/xlsx.rs`,
   own minimal OOXML writer: stored ZIP + CRC-32, inline strings,
   style table with header fill + money/int/decimal formats, RTL
   sheets + workbook, column widths, frozen header row; no Python/JS,
   no crate). Sheets: ملخص، الحضور (date, weekday, in, out, target
   out, worked minutes/hours, deficit, overtime, late, early,
   status/classification, note, manual), التسوية، الطلبات، المرتب
   (all stored slips) — Arabic headers. File name carries the period
   (`basmety-2026-12-01-2026-12-31.xlsx`). Rust writes
   `files/exports/`; the shell `ExportActivity` shares it
   (FileProvider + chooser) or saves it where Ahmed picks (Storage
   Access Framework create-document); outcome returns via
   `export_result.json`. Buttons in الشهر (displayed period) and
   المرتب (current period). Validated in Rust tests (unzip + CRC +
   values) and on the VM with Python `zipfile` + `ElementTree`
   (all parts well-formed XML, RTL + Arabic headers present).
   `permissions.json` is read if present but not applied (balances
   derive from days/settlements); unparseable = skipped + documented.
6. **Settings/polish.** All Phase 2/3 settings persist (incl. the new
   version shown 2.3.0, about section
   lists the final feature set + source/estimate notes, Arabic empty
   states on salary/charts/requests/settlement.

### Bridge additions (Phase 4)

- Rust → shell: `export_file` (share/save),
  `open_url`; portal mode `salary_sync`.
- Shell → Rust: `salary_result.json`, `export_result.json`.
- `assemble-manual.py`: versionCode 20 / 2.3.0, `salary_bridge.js`
  asset, `ExportActivity` manifest entry (translucent, exported=false).

### Verification (this build, VM-side only — NOT device-verified)

- `cargo test --lib`: **71 passed** (Phase 3's 54 + 17: salary money
  parsing/Arabic digits/totals/derived net/honest failure/login,
  payload + history merge + diff, estimate adjustments + refusal,
  xlsx structure/RTL/values + full export workbook
  parse + cache merge + notification dedupe, chart data + SVG,
  migration prefs parsing/secret-drop/one-time/no-overwrite).
- JS: `node test/test_salary_bridge.js` **10/10** +
  `node test/test_requests_bridge.js` **25/25** (jsdom mocks only).
- `.xlsx` external check: Python `zipfile.testzip()` clean, every
  part parses as well-formed XML, RTL + Arabic headers + values present.
- `apksigner verify` OK (v2+v3, same cert as v2.2.0 — SHA-256
  `cad1c33a…d1c86f`), `zipalign -c` OK, aapt2 badging:
  `com.ahmed.basmety` versionCode 20 / 2.3.0, minSdk 26, targetSdk 35.
- Dex missing-class check: **0** (referenced 6442, defined 5456).
- Strings: no `/home/hatch`, keystore or secret material in either
  `.so` or the dex files; `assets/salary_bridge.js` is in the APK.
  Same hardening (strip/LTO/panic=abort/remap-paths).
- **No real ERP login, submission or salary read was
  attempted from this VM** — fixtures/mocks only. Salary-page layout,
  share/save intents and migration
  against Ahmed's real Kotlin data are unproven until the checklist.

### Deferred / known limits (final state, with reasons)

- **Background periodic sync** (attendance/requests/salary
  without opening the app): still deferred — the proven portal reader
  needs a rendered WebView; a hidden background WebView is unreliable
  under modern Android limits and risks the session. Auto-sync on
  open + manual sync cover it;
  revisit only with a foreground-service design if Ahmed wants it.
- **Salary history backfill:** only the slip the portal shows by
  default is read; the reader never changes the period selector
  (unknown live behaviour), so history builds up month by month as
  Ahmed syncs. If the live page has a safe month picker, a later
  version can walk it read-only.
- **Attachment upload for مأمورية** (Phase 3): still deferred —
  optional portal field, WebView file-picker needs on-device testing.
- **Mylist pagination** beyond the DataTables API (Phase 3): first
  page only in that hypothetical; sync diagnostics carry page info.
- **Update channel:** in-app update check still points at the
  published `version.json` (code 14); no update is offered until a
  release with code ≥20 is published there. Never forced.

## قائمة تجربة الجهاز لأحمد (v2.3.0 — المرحلة الأخيرة)

> ⚠️ أول تجربة تقديم طلب: اختار طلب حقيقي بسيط انت محتاجه فعلًا —
> أنسب حاجة إذن راحة انت ناوي تاخده أصلًا. ما تجرّبش التقديم بطلب
> مش عايزه. ولو أي نتيجة طلعت «مش معروفة»، ما تقدّمش تاني قبل ما
> تتأكد من قائمة البوابة بنفسك.

1. ثبّت الـAPK فوق النسخة الحالية — لازم يفتح على الرئيسية من غير
   كراش، وتلاقي تبويبين جداد تحت: «المرتب» و«الرسائل»، والإعدادات
   بتقول الإصدار 2.3.0.
2. الإعدادات ← «ترحيل بيانات النسخة القديمة»: لازم تشوف تقرير مرة
   واحدة بإيه اترحّل (أيام/تسوية/إعدادات) وإيه اتخطى وليه. لو
   قواعد الشغل عندك مش زي ما ظبطتها في النسخة القديمة، قولي.
3. تبويب المرتب ← «زامِن المرتب من البوابة»: البوابة هتفتح على
   صفحة المرتب وتقراها وترجع لوحدها (لو طلبت دخول، سجّل دخولك
   ودوس «▶ قراءة المرتب»). لازم تشوف صافي مرتبك وبنود الاستحقاقات
   والخصومات والشهر. **دي أول قراءة حقيقية لصفحة المرتب** — لو
   الأرقام ناقصة أو غلط أو الشهر مش واضح، ابعت سكرين شوت من شاشة
   المرتب ومن الإعدادات ← سجل المزامنة، وقارن الصافي مع البوابة.
4. في نفس الشاشة: «تقدير صافي الفترة الحالية» لازم يكون مكتوب
   عليه «تقدير — مش رقم رسمي» مع الافتراضات. لو قالك مفيش أساس
   للتقدير، ده مقصود لما القسيمة مفيهاش أساسي/إجمالي واضح.
5. تبويب الشهر: لازم تشوف رسوم الفترة (شغل مقابل مستهدف، نقص
   مقابل أوفر تايم، توزيع الحالات). جرّب «شارك ملف الإكسل» وابعت
   الملف لنفسك واتأكد إنه بيفتح وفيه 5 شيتات (ملخص/حضور/تسوية/
   طلبات/مرتب) بعناوين عربي، وجرّب «احفظ في مكان تختاره» مرة.
6. اتأكد إن اللي فات لسه شغال: مزامنة البصمات، الشهر، الناقص،
   التسوية، مزامنة الطلبات والأرصدة، وتذكير الانصراف.
8. لو أي كراش حصل، شاشة الخطأ هتظهر بالتفاصيل — ابعت سكرين شوت
   منها. ولو أي شاشة فاضية من غير تفسير عربي واضح، قولي أنهي واحدة.
