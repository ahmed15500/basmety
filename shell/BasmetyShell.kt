package dev.dioxus.main

// =====================================================================
// Basmety Phase 2+3+4 — Kotlin shell bridge (THIN by design).
// All logic (parsing, merging, scheduling decisions, quiet hours,
// update comparison) lives in Rust. This file only does what Rust in
// a WebView cannot: host a second WebView for the ERP portal, post
// notifications / alarms, request runtime permissions, and fetch /
// download files over HTTP. Communication is JSON files in
// files/bridge/ (see README "Bridge design"):
//   Rust -> shell : bridge/cmd-<seq>.json  {seq, action, ...params} (queue)
//   shell -> Rust : bridge/portal_result.json, portal_progress.json,
//                   portal_snapshot.json, session.json, perm.json,
//                   update_result.json, update_progress.json,
//                   holidays_page.html + holidays_result.json,
//                   request_result.json (Phase 3 request jobs),
//                   salary_result.json (Phase 4 salary slip),
//                   export_result.json (Excel share/save outcome),
//                   biometric_result.json (v2.7 app-lock prompt)
// v2.7.0 commands: schedule_alert/cancel_alert (persisted one-shot
// alarms -> AlertReceiver), schedule_monthly (id 9203, same path),
// schedule_bg_sync (hourly inexact alarm -> BgSyncReceiver -> hidden
// silent PortalActivity attendance sync, never a notification),
// update_widget (files/widget.json + BasmetyWidgetProvider refresh),
// request_biometric (framework BiometricPrompt, result file above).
// BootReceiver re-arms reminder + persisted alerts + bg sync.
// Phase 3 request jobs (mode=requests_sync|request_prepare|
// request_submit|request_cancel, job JSON in the "job" extra): this
// Activity only sequences portal pages and injects
// assets/requests_bridge.js; all decisions (validation, review,
// submit guard, verification) are Rust. Apply is clicked by JS only
// inside a submit job Ahmed explicitly confirmed in the Rust UI;
// if the outcome is ever unknown, Rust is told so and never retries.
// Privacy commands (round-2 critique 16/67):
//   {"action":"set_secure","on":true|false}  -> FLAG_SECURE on the
//     MainActivity window (Rust sends on=true while the salary tab is
//     shown, on=false when it is hidden; PortalActivity is always
//     FLAG_SECURE regardless).
//   {"action":"cancel_download_update"}     -> abort an in-flight
//     update download (partial file deleted, progress "cancelled").
// Credentials (v2.8.2, Ahmed: «يحفظ الباسورد واليوزر ويدخل لوحده»):
// entered ONCE by Ahmed in Basmety Settings, stored ONLY encrypted
// with an Android-Keystore AES-GCM key (CredStore below; ciphertext
// in app-private prefs, allowBackup=false, never logged, never sent
// anywhere except the ERP portal login form itself). Auto re-login
// on session expiry, incl. silent sync and one retry of a confirmed
// submit that bounced to login before any click.
// =====================================================================

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlarmManager
import android.app.AlertDialog
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.util.TypedValue
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.content.ClipData
import android.content.ClipboardManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.CookieManager
import android.webkit.JavascriptInterface
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.JsResult
import android.webkit.WebChromeClient
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.widget.RemoteViews
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.core.content.FileProvider
import com.ahmed.basmety.R as AppR
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.lang.ref.WeakReference
import java.net.HttpURLConnection
import java.net.URL
import java.util.Calendar
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlin.concurrent.thread

private const val ERP_CHECKIN_URL = "https://erp.hu.edu.eg/hri/en/check_in_out"
private const val ERP_LOGIN_URL = "https://erp.hu.edu.eg/hri/en/login"
private const val ERP_SALARY_URL = "https://erp.hu.edu.eg/hri/en/salary_slip"
private const val ERP_HOST = "erp.hu.edu.eg"

/** True only for https URLs on the exact ERP host (no subdomains, no
 *  userinfo trick, no non-standard port). Portal navigation and every
 *  BasmetyBridge result are confined to this origin (critique 17). */
private fun isErpUrl(url: String?): Boolean {
    if (url.isNullOrBlank()) return false
    return try {
        val u = Uri.parse(url)
        u.scheme.equals("https", ignoreCase = true) &&
            u.host.equals(ERP_HOST, ignoreCase = true) &&
            u.userInfo.isNullOrEmpty() &&
            (u.port == -1 || u.port == 443)
    } catch (_: Exception) {
        false
    }
}

/** True only for plain https URLs with a real host (critique 83/67:
 *  open_url and update downloads never follow intent://, file://,
 *  javascript:, http:, or userinfo-disguised links). */
private fun isHttpsUrl(url: String?): Boolean {
    if (url.isNullOrBlank()) return false
    return try {
        val u = Uri.parse(url)
        u.scheme.equals("https", ignoreCase = true) &&
            !u.host.isNullOrBlank() && u.userInfo.isNullOrEmpty()
    } catch (_: Exception) {
        false
    }
}

private fun hostOf(url: String?): String =
    try { Uri.parse(url ?: "").host ?: "" } catch (_: Exception) { "" }

// Desktop UA + forced desktop viewport: the proven v1.13 recipe from
// the Kotlin app (portal serves a reduced grid to mobile clients).
private const val BROWSER_UA =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.6943.137 Safari/537.36"
private const val FORCE_DESKTOP_VIEWPORT_JS =
    "(function(){try{" +
    "var m=document.querySelector('meta[name=\"viewport\"]');" +
    "if(!m){m=document.createElement('meta');m.setAttribute('name','viewport');" +
    "(document.head||document.documentElement).appendChild(m);}" +
    "m.setAttribute('content','width=1280');" +
    "}catch(e){}})();"

object BridgeFiles {
    fun dir(ctx: Context): File = File(ctx.filesDir, "bridge").apply { mkdirs() }
    fun write(ctx: Context, name: String, text: String) {
        try {
            val tmp = File(dir(ctx), "$name.tmp")
            tmp.writeText(text)
            val dest = File(dir(ctx), name)
            if (!tmp.renameTo(dest)) {
                dest.writeText(text)
                tmp.delete()
            }
        } catch (_: Exception) {
        }
    }
    fun writeJson(ctx: Context, name: String, obj: JSONObject) = write(ctx, name, obj.toString())
    fun nowStamp(): String {
        val c = Calendar.getInstance()
        return String.format(
            "%04d-%02d-%02d %02d:%02d:%02d",
            c.get(Calendar.YEAR), c.get(Calendar.MONTH) + 1, c.get(Calendar.DAY_OF_MONTH),
            c.get(Calendar.HOUR_OF_DAY), c.get(Calendar.MINUTE), c.get(Calendar.SECOND)
        )
    }
}

object ShellNotifier {
    const val CH_MAIN = "basmety_main"
    const val CH_ALERT = "basmety_alert"
    fun ensureChannels(ctx: Context) {
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        nm.createNotificationChannel(NotificationChannel(CH_MAIN, "تنبيهات بصمتي", NotificationManager.IMPORTANCE_DEFAULT))
        nm.createNotificationChannel(NotificationChannel(CH_ALERT, "تنبيهات مهمة", NotificationManager.IMPORTANCE_HIGH))
    }
    fun notify(ctx: Context, id: Int, title: String, text: String, alert: Boolean = false) {
        ensureChannels(ctx)
        try {
            val intent = Intent(ctx, MainActivity::class.java)
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            val pi = PendingIntent.getActivity(
                ctx, id, intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            val b = Notification.Builder(ctx, if (alert) CH_ALERT else CH_MAIN)
                .setSmallIcon(android.R.drawable.ic_dialog_info)
                .setContentTitle(title)
                .setContentText(text)
                .setStyle(Notification.BigTextStyle().bigText(text))
                .setContentIntent(pi)
                .setAutoCancel(true)
            (ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager).notify(id, b.build())
        } catch (_: Exception) {
        }
    }
    fun inQuiet(quietStart: Int, quietEnd: Int): Boolean {
        if (quietStart == quietEnd) return false
        val c = Calendar.getInstance()
        val now = c.get(Calendar.HOUR_OF_DAY) * 60 + c.get(Calendar.MINUTE)
        return if (quietStart < quietEnd) now >= quietStart && now < quietEnd
        else now >= quietStart || now < quietEnd
    }
}

object ShellBridge {
    @Volatile var mainActivity: WeakReference<Activity>? = null
    @Volatile private var started = false
    private val main = Handler(Looper.getMainLooper())

    // FLAG_SECURE for MainActivity (critique 16): Rust sends
    // {"action":"set_secure","on":bool} when the salary tab is
    // shown/hidden. The wanted state is remembered so a recreated
    // MainActivity (same process) gets it re-applied by the poller.
    @Volatile private var secureWanted = false
    @Volatile private var secureAppliedTo: WeakReference<Activity>? = null
    @Volatile private var secureAppliedState: Boolean? = null

    fun setSecure(on: Boolean) {
        secureWanted = on
        main.post { applySecureToMain() }
    }

    private fun applySecureToMain() {
        val act = mainActivity?.get() ?: return
        try {
            if (secureWanted) {
                act.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            } else {
                act.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            }
            secureAppliedTo = WeakReference(act)
            secureAppliedState = secureWanted
        } catch (_: Exception) {
        }
    }

    // Update-download cancellation (critique 67).
    @Volatile private var updateDownloading = false
    @Volatile private var updateCancelRequested = false
    @Volatile private var activeUpdateConn: HttpURLConnection? = null

    /** Claim the single download slot synchronously on the bridge
     *  thread, so a cancel command queued right after download_update
     *  cannot race ahead of the download thread starting. */
    @Synchronized
    fun tryBeginUpdateDownload(): Boolean {
        if (updateDownloading) return false
        updateDownloading = true
        updateCancelRequested = false
        return true
    }

    fun cancelUpdateDownload() {
        if (!updateDownloading) return
        updateCancelRequested = true
        // Disconnecting unblocks a read stuck on a slow socket; the
        // download loop also checks the flag between chunks/hops.
        try { activeUpdateConn?.disconnect() } catch (_: Exception) { }
    }

    fun start(ctx: Context) {
        if (started) return
        started = true
        val app = ctx.applicationContext
        ShellNotifier.ensureChannels(app)
        // A progress file left at "downloading" by a dead process is
        // stale (critique 67): say so instead of resurrecting it.
        try {
            val pf = File(BridgeFiles.dir(app), "update_progress.json")
            if (pf.exists()) {
                val state = JSONObject(pf.readText()).optString("state")
                if (state == "downloading" || state == "installing") {
                    BridgeFiles.writeJson(app, "update_progress.json", JSONObject()
                        .put("ts", BridgeFiles.nowStamp()).put("state", "cancelled")
                        .put("pct", 0)
                        .put("msg", "تنزيل التحديث اللي فات اتقطع — دوس تنزيل تاني لو عايز"))
                }
            }
        } catch (_: Exception) {
        }
        thread(name = "basmety-bridge") {
            val prefs = app.getSharedPreferences("basmety_bridge", Context.MODE_PRIVATE)
            while (true) {
                try {
                    // Command QUEUE: Rust writes one bridge/cmd-<seq>.json
                    // per command so rapid successive commands (notify +
                    // schedule + perm_status) never overwrite each other.
                    val files = BridgeFiles.dir(app).listFiles { f ->
                        f.name.startsWith("cmd-") && f.name.endsWith(".json")
                    }?.sortedBy { it.name } ?: emptyList()
                    for (cmdFile in files) {
                        try {
                            val obj = JSONObject(cmdFile.readText())
                            val seq = obj.optLong("seq", 0)
                            if (seq > prefs.getLong("last_seq", 0)) {
                                prefs.edit().putLong("last_seq", seq).apply()
                                execute(app, obj)
                            }
                        } catch (_: Exception) {
                        } finally {
                            try { cmdFile.delete() } catch (_: Exception) { }
                        }
                    }
                } catch (_: Exception) {
                }
                // Re-apply FLAG_SECURE if MainActivity was recreated
                // while the salary tab (secureWanted) is still shown.
                try {
                    val act = mainActivity?.get()
                    if (act != null && (secureAppliedTo?.get() !== act ||
                            secureAppliedState != secureWanted)) {
                        main.post { applySecureToMain() }
                    }
                } catch (_: Exception) {
                }
                try { Thread.sleep(400) } catch (_: Exception) { }
            }
        }
    }

    /** v2.8.4: called from WryActivity.onResume (assemble-manual.py
     *  patch) on EVERY foreground return, cold start included.
     *  Rust's bridge poll consumes foreground.json and re-runs the
     *  gated auto update check — before this, the check ran only in
     *  Rust startup(), once per process, so resuming from Recents
     *  never re-checked (Ahmed had to press «البحث عن آخر تحديث»). */
    fun onMainResume(ctx: Context) {
        try {
            BridgeFiles.writeJson(ctx, "foreground.json", JSONObject()
                .put("epoch_ms", System.currentTimeMillis())
                .put("ts", BridgeFiles.nowStamp()))
        } catch (_: Exception) {
        }
    }

    private fun execute(ctx: Context, cmd: JSONObject) {
        when (cmd.optString("action")) {
            "open_portal" -> main.post {
                val i = Intent(ctx, PortalActivity::class.java)
                i.putExtra("mode", cmd.optString("mode", "sync"))
                val url = cmd.optString("url", "")
                if (url.isNotBlank()) i.putExtra("url", url)
                val job = cmd.optString("job", "")
                if (job.isNotBlank()) i.putExtra("job", job)
                // v2.6.2 silent sync (Ahmed: «المزامنه تتم ف الخفاء
                // بدون ظهور»): hidden window, no recents entry.
                if (cmd.optBoolean("silent", false)) {
                    i.putExtra("silent", true)
                    i.addFlags(Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS)
                }
                i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                try { ctx.startActivity(i) } catch (_: Exception) { }
            }
            "clear_session" -> main.post { clearSession(ctx) }
            // v2.8.2 saved portal login (Settings entry; the cmd file
            // is app-private and deleted by the bridge loop right
            // after execute, so the password transits only there).
            "save_creds" -> {
                val ok = CredStore.save(
                    ctx, cmd.optString("username").trim(), cmd.optString("password")
                )
                if (!ok) Toast.makeText(ctx, "مقدرناش نحفظ بيانات الدخول", Toast.LENGTH_LONG).show()
                CredStore.writeStatus(ctx)
            }
            "clear_creds" -> {
                CredStore.clear(ctx)
                CredStore.writeStatus(ctx)
            }
            "creds_status" -> CredStore.writeStatus(ctx)
            "request_notifications" -> main.post {
                val act = mainActivity?.get()
                if (act != null && Build.VERSION.SDK_INT >= 33 &&
                    act.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
                ) {
                    try { act.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 7) } catch (_: Exception) { }
                }
                main.postDelayed({ writePermStatus(ctx) }, 600)
            }
            "perm_status" -> writePermStatus(ctx)
            "schedule_reminder" -> scheduleReminder(
                ctx, cmd.optLong("epoch_ms", 0), cmd.optString("title"),
                cmd.optString("body"), cmd.optInt("quiet_start", 23 * 60), cmd.optInt("quiet_end", 6 * 60)
            )
            "cancel_reminder" -> cancelReminder(ctx)
            // v2.7.0 one-shot alerts (persisted; BootReceiver re-arms).
            "schedule_alert" -> {
                val id = cmd.optInt("id", 0)
                if (id != 0) scheduleAlert(
                    ctx, id, cmd.optLong("epoch_ms", 0), cmd.optString("title"),
                    cmd.optString("body"),
                    cmd.optInt("quiet_start", 23 * 60), cmd.optInt("quiet_end", 6 * 60)
                )
            }
            "cancel_alert" -> {
                val id = cmd.optInt("id", 0)
                if (id != 0) cancelAlert(ctx, id)
            }
            // Monthly summary nudge: fixed id 9203, no quiet hours
            // (quiet_start == quiet_end disables the quiet check).
            "schedule_monthly" -> scheduleAlert(
                ctx, 9203, cmd.optLong("epoch_ms", 0),
                cmd.optString("title").ifBlank { "ملخص الشهر جاهز 📊" },
                cmd.optString("body"), 0, 0
            )
            "schedule_bg_sync" -> scheduleBgSync(ctx, cmd.optBoolean("enabled", false))
            "update_widget" -> updateWidget(ctx, cmd)
            "request_biometric" -> requestBiometric(ctx)
            "notify_now" -> {
                if (!ShellNotifier.inQuiet(cmd.optInt("quiet_start", 23 * 60), cmd.optInt("quiet_end", 6 * 60))) {
                    ShellNotifier.notify(
                        ctx, cmd.optInt("id", 9100), cmd.optString("title"),
                        cmd.optString("body"), cmd.optBoolean("alert", false)
                    )
                }
            }
            // noCache: version.json must never come from a CDN/HTTP
            // cache — a stale copy made the on-open check report
            // "latest" minutes after a release was published.
            "check_update" -> thread { fetchToFile(ctx, cmd.optString("url"), "update_result.json", 200_000, noCache = true) }
            "refresh_holidays" -> thread { fetchHolidays(ctx, cmd.optString("url")) }
            "export_file" -> main.post {
                val i = Intent(ctx, ExportActivity::class.java)
                i.putExtra("filename", cmd.optString("filename"))
                i.putExtra("mime", cmd.optString("mime", "application/octet-stream"))
                i.putExtra("mode", cmd.optString("mode", "share"))
                i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                try { ctx.startActivity(i) } catch (_: Exception) { }
            }
            "open_url" -> main.post {
                // https only (critique 83): external links, so intent://, file://, javascript: and
                // plain http: are refused outright, never handed to
                // the system as an arbitrary-scheme intent.
                val url = cmd.optString("url")
                if (!isHttpsUrl(url)) {
                    Toast.makeText(ctx, "الرابط ده مش https فمفتحناهوش", Toast.LENGTH_LONG).show()
                    return@post
                }
                try {
                    val i = Intent(Intent.ACTION_VIEW, Uri.parse(url))
                    i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    ctx.startActivity(i)
                } catch (_: Exception) { }
            }
            "download_update" -> {
                val url = cmd.optString("url")
                if (tryBeginUpdateDownload()) thread { downloadUpdate(ctx, url) }
            }
            // {"action":"set_secure","on":true} while salary is shown,
            // {"action":"set_secure","on":false} when it is hidden.
            "set_secure" -> setSecure(cmd.optBoolean("on", false))
            "cancel_download_update", "cancel_update_download" -> cancelUpdateDownload()
            "open_exact_alarm_settings" -> main.post {
                try {
                    val i = if (Build.VERSION.SDK_INT >= 31) {
                        Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, Uri.parse("package:" + ctx.packageName))
                    } else Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:" + ctx.packageName))
                    i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    ctx.startActivity(i)
                } catch (_: Exception) { }
            }
            "open_install_settings" -> main.post { openInstallSettings(ctx) }
            // v2.9 professionalism package shell helpers.
            "net_status" -> writeNetStatus(ctx)
            "haptic" -> main.post {
                try {
                    val v = if (Build.VERSION.SDK_INT >= 31)
                        (ctx.getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as VibratorManager).defaultVibrator
                    else @Suppress("DEPRECATION") ctx.getSystemService(Context.VIBRATOR_SERVICE) as Vibrator
                    if (Build.VERSION.SDK_INT >= 26)
                        v.vibrate(VibrationEffect.createOneShot(18, VibrationEffect.DEFAULT_AMPLITUDE))
                    else @Suppress("DEPRECATION") v.vibrate(18)
                } catch (_: Exception) { }
            }
            "copy_text" -> main.post {
                try {
                    val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                    cm.setPrimaryClip(ClipData.newPlainText("بصمتي", cmd.optString("text")))
                    Toast.makeText(ctx, "اتنسخ ✓", Toast.LENGTH_SHORT).show()
                } catch (_: Exception) { }
            }
            "import_backup" -> main.post {
                val i = Intent(ctx, ImportBackupActivity::class.java)
                i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                try { ctx.startActivity(i) } catch (_: Exception) { }
            }
            "open_app_settings" -> main.post {
                try {
                    val i = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:" + ctx.packageName))
                    i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    ctx.startActivity(i)
                } catch (_: Exception) { }
            }
        }
    }

    fun clearSession(ctx: Context) {
        try {
            val cm = CookieManager.getInstance()
            val raw = cm.getCookie(ERP_CHECKIN_URL)
            if (!raw.isNullOrBlank()) {
                raw.split(";").forEach { part ->
                    val name = part.trim().substringBefore("=").trim()
                    if (name.isNotEmpty()) {
                        cm.setCookie("https://erp.hu.edu.eg/", "$name=; Expires=Thu, 01 Jan 1970 00:00:00 GMT; Path=/")
                    }
                }
            }
            cm.removeAllCookies(null)
            cm.flush()
        } catch (_: Exception) { }
        try { WebStorage.getInstance().deleteAllData() } catch (_: Exception) { }
        BridgeFiles.writeJson(ctx, "session.json", JSONObject()
            .put("hint", "login").put("url", "").put("ts", BridgeFiles.nowStamp()))
    }

    /** v2.9: connectivity + system font scale for the UI
     *  (offline badge, font-scale support). */
    fun writeNetStatus(ctx: Context) {
        val online = try {
            val cm = ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
            val caps = cm.getNetworkCapabilities(cm.activeNetwork)
            caps != null && (caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
                caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) ||
                caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET))
        } catch (_: Exception) { true }
        BridgeFiles.writeJson(ctx, "net.json", JSONObject()
            .put("online", online)
            .put("fontScale", ctx.resources.configuration.fontScale.toDouble())
            .put("ts", BridgeFiles.nowStamp()))
    }

    fun writePermStatus(ctx: Context) {
        val notif = if (Build.VERSION.SDK_INT >= 33) {
            ctx.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
        } else true
        val nm = ctx.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        val am = ctx.getSystemService(Context.ALARM_SERVICE) as AlarmManager
        val exact = if (Build.VERSION.SDK_INT >= 31) am.canScheduleExactAlarms() else true
        val canInstall = if (Build.VERSION.SDK_INT >= 26) ctx.packageManager.canRequestPackageInstalls() else true
        BridgeFiles.writeJson(ctx, "perm.json", JSONObject()
            .put("notifications", notif && nm.areNotificationsEnabled())
            .put("exact_alarm", exact)
            .put("can_install", canInstall)
            .put("biometric", biometricAvailable(ctx))
            .put("ts", BridgeFiles.nowStamp()))
    }

    /** True when the v2.7 app-lock prompt can actually authenticate:
     *  SDK >= 30 asks BiometricManager for the same authenticators the
     *  prompt allows (weak biometric OR device credential, so a PIN-only
     *  phone still counts); 28-29 fall back to the fingerprint feature;
     *  older has no framework prompt at all. */
    fun biometricAvailable(ctx: Context): Boolean = try {
        when {
            Build.VERSION.SDK_INT >= 30 -> {
                val bm = ctx.getSystemService(BiometricManager::class.java)
                bm?.canAuthenticate(
                    BiometricManager.Authenticators.BIOMETRIC_WEAK or
                        BiometricManager.Authenticators.DEVICE_CREDENTIAL
                ) == BiometricManager.BIOMETRIC_SUCCESS
            }
            Build.VERSION.SDK_INT >= 28 ->
                ctx.packageManager.hasSystemFeature(PackageManager.FEATURE_FINGERPRINT)
            else -> false
        }
    } catch (_: Exception) {
        false
    }

    // ------------------------------------------------------------ reminder

    fun scheduleReminder(ctx: Context, epochMs: Long, title: String, body: String, quietStart: Int, quietEnd: Int) {
        val prefs = ctx.getSharedPreferences("basmety_reminder", Context.MODE_PRIVATE)
        prefs.edit().putLong("epoch_ms", epochMs).putString("title", title).putString("body", body)
            .putInt("quiet_start", quietStart).putInt("quiet_end", quietEnd).apply()
        if (epochMs <= System.currentTimeMillis()) return
        try {
            val am = ctx.getSystemService(Context.ALARM_SERVICE) as AlarmManager
            val pi = reminderPendingIntent(ctx)
            if (Build.VERSION.SDK_INT < 31 || am.canScheduleExactAlarms()) {
                am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, epochMs, pi)
            } else {
                am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, epochMs, pi)
            }
        } catch (_: Exception) { }
    }

    fun cancelReminder(ctx: Context) {
        try {
            val am = ctx.getSystemService(Context.ALARM_SERVICE) as AlarmManager
            am.cancel(reminderPendingIntent(ctx))
        } catch (_: Exception) { }
        ctx.getSharedPreferences("basmety_reminder", Context.MODE_PRIVATE).edit().clear().apply()
    }

    fun reminderPendingIntent(ctx: Context): PendingIntent =
        PendingIntent.getBroadcast(
            ctx, 9200, Intent(ctx, ReminderReceiver::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

    fun rescheduleAfterBoot(ctx: Context) {
        val prefs = ctx.getSharedPreferences("basmety_reminder", Context.MODE_PRIVATE)
        val epoch = prefs.getLong("epoch_ms", 0)
        if (epoch > System.currentTimeMillis()) {
            scheduleReminder(
                ctx, epoch, prefs.getString("title", "") ?: "", prefs.getString("body", "") ?: "",
                prefs.getInt("quiet_start", 23 * 60), prefs.getInt("quiet_end", 6 * 60)
            )
        }
        rescheduleAlertsAfterBoot(ctx)
        rearmBgSyncAfterBoot(ctx)
    }

    // ------------------------------------------------- v2.7 one-shot alerts
    // Persisted in SharedPreferences ("basmety_alerts"/alerts_json) so
    // BootReceiver can re-arm future ones; AlertReceiver removes its
    // own entry when it fires. Monthly summary rides this path (9203).

    private fun loadAlerts(ctx: Context): MutableList<JSONObject> {
        val raw = ctx.getSharedPreferences("basmety_alerts", Context.MODE_PRIVATE)
            .getString("alerts_json", null) ?: return mutableListOf()
        val out = mutableListOf<JSONObject>()
        try {
            val arr = JSONArray(raw)
            for (i in 0 until arr.length()) arr.optJSONObject(i)?.let { out.add(it) }
        } catch (_: Exception) {
        }
        return out
    }

    private fun saveAlerts(ctx: Context, alerts: List<JSONObject>) {
        val arr = JSONArray()
        alerts.forEach { arr.put(it) }
        ctx.getSharedPreferences("basmety_alerts", Context.MODE_PRIVATE)
            .edit().putString("alerts_json", arr.toString()).apply()
    }

    fun alertPendingIntent(
        ctx: Context, id: Int, title: String, body: String, quietStart: Int, quietEnd: Int
    ): PendingIntent {
        val i = Intent(ctx, AlertReceiver::class.java)
            .putExtra("alert_id", id)
            .putExtra("alert_title", title)
            .putExtra("alert_body", body)
            .putExtra("quiet_start", quietStart)
            .putExtra("quiet_end", quietEnd)
        return PendingIntent.getBroadcast(
            ctx, id, i,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
    }

    @Synchronized
    fun scheduleAlert(
        ctx: Context, id: Int, epochMs: Long, title: String, body: String,
        quietStart: Int, quietEnd: Int
    ) {
        if (epochMs <= System.currentTimeMillis()) {
            // Already past: never fire stale, and drop any older
            // persisted/alarm entry for this id.
            cancelAlertLocked(ctx, id)
            return
        }
        val alerts = loadAlerts(ctx).filter { it.optInt("id", 0) != id }.toMutableList()
        alerts.add(JSONObject()
            .put("id", id).put("epoch_ms", epochMs)
            .put("title", title).put("body", body)
            .put("quiet_start", quietStart).put("quiet_end", quietEnd))
        saveAlerts(ctx, alerts)
        try {
            val am = ctx.getSystemService(Context.ALARM_SERVICE) as AlarmManager
            val pi = alertPendingIntent(ctx, id, title, body, quietStart, quietEnd)
            if (Build.VERSION.SDK_INT < 31 || am.canScheduleExactAlarms()) {
                try {
                    am.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, epochMs, pi)
                } catch (_: SecurityException) {
                    am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, epochMs, pi)
                }
            } else {
                am.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, epochMs, pi)
            }
        } catch (_: Exception) {
        }
    }

    @Synchronized
    fun cancelAlert(ctx: Context, id: Int) = cancelAlertLocked(ctx, id)

    /** Caller must hold the ShellBridge monitor (scheduleAlert is
     *  @Synchronized and calls this directly; cancelAlert wraps it). */
    private fun cancelAlertLocked(ctx: Context, id: Int) {
        try {
            val am = ctx.getSystemService(Context.ALARM_SERVICE) as AlarmManager
            // PendingIntent identity is (requestCode, component); the
            // extras here are irrelevant to matching the scheduled one.
            val pi = alertPendingIntent(ctx, id, "", "", 0, 0)
            am.cancel(pi)
            pi.cancel()
        } catch (_: Exception) {
        }
        saveAlerts(ctx, loadAlerts(ctx).filter { it.optInt("id", 0) != id })
    }

    /** AlertReceiver fired: drop the persisted entry so a later boot
     *  does not resurrect it. */
    @Synchronized
    fun removePersistedAlert(ctx: Context, id: Int) {
        saveAlerts(ctx, loadAlerts(ctx).filter { it.optInt("id", 0) != id })
    }

    fun rescheduleAlertsAfterBoot(ctx: Context) {
        val now = System.currentTimeMillis()
        // Snapshot first: scheduleAlert/cancelAlert rewrite the prefs.
        for (a in loadAlerts(ctx)) {
            val id = a.optInt("id", 0)
            if (id == 0) continue
            if (a.optLong("epoch_ms", 0) > now) {
                scheduleAlert(
                    ctx, id, a.optLong("epoch_ms", 0),
                    a.optString("title"), a.optString("body"),
                    a.optInt("quiet_start", 23 * 60), a.optInt("quiet_end", 6 * 60)
                )
            } else {
                cancelAlert(ctx, id)
            }
        }
    }

    // ------------------------------------------- v2.7 hourly background sync
    // Best-effort only: an inexact repeating alarm wakes BgSyncReceiver,
    // which tries to start the existing hidden silent PortalActivity.
    // Android background-activity-start rules (and OEM battery savers)
    // may block that start; the failure is swallowed, nothing visible
    // is recorded, and bg sync NEVER posts a notification. The result
    // lands in portal_result.json exactly like a manual silent sync,
    // for Rust to merge on next launch.

    private fun bgSyncPendingIntent(ctx: Context): PendingIntent =
        PendingIntent.getBroadcast(
            ctx, 9204, Intent(ctx, BgSyncReceiver::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

    fun bgSyncEnabled(ctx: Context): Boolean =
        ctx.getSharedPreferences("basmety_bg_sync", Context.MODE_PRIVATE)
            .getBoolean("enabled", false)

    fun scheduleBgSync(ctx: Context, enabled: Boolean) {
        ctx.getSharedPreferences("basmety_bg_sync", Context.MODE_PRIVATE)
            .edit().putBoolean("enabled", enabled).apply()
        try {
            val am = ctx.getSystemService(Context.ALARM_SERVICE) as AlarmManager
            val pi = bgSyncPendingIntent(ctx)
            if (enabled) {
                am.setInexactRepeating(
                    AlarmManager.RTC_WAKEUP,
                    System.currentTimeMillis() + AlarmManager.INTERVAL_HOUR,
                    AlarmManager.INTERVAL_HOUR, pi
                )
            } else {
                am.cancel(pi)
                pi.cancel()
            }
        } catch (_: Exception) {
        }
    }

    fun rearmBgSyncAfterBoot(ctx: Context) {
        if (bgSyncEnabled(ctx)) scheduleBgSync(ctx, true)
    }

    /** True while a portal job is (probably) running: a live
     *  PortalActivity in this process, or a fresh portal_progress.json
     *  still marked running (covers a job started by a process that
     *  has since died only within the freshness window — the silent
     *  watchdog is 90s, so 3 minutes is safely past it). */
    fun portalJobRunning(ctx: Context): Boolean {
        if (PortalActivity.activeInstances.get() > 0) return true
        return try {
            val f = File(BridgeFiles.dir(ctx), "portal_progress.json")
            f.exists() &&
                System.currentTimeMillis() - f.lastModified() < 180_000 &&
                JSONObject(f.readText()).optBoolean("running", false)
        } catch (_: Exception) {
            false
        }
    }

    // ------------------------------------------------------- v2.7 widget

    fun updateWidget(ctx: Context, cmd: JSONObject) {
        try {
            val obj = JSONObject()
                .put("inLabel", cmd.optString("in_label"))
                .put("outLabel", cmd.optString("out_label"))
                .put("manualIn", cmd.optBoolean("manual_in", false))
                .put("headline", cmd.optString("headline"))
                .put("countdown", cmd.optString("countdown"))
                .put("countdownDetail", cmd.optString("countdown_detail"))
                .put("targetEpochMs", cmd.optLong("target_epoch_ms", 0))
                .put("status", cmd.optString("status"))
                .put("progressPct", cmd.optInt("progress_pct", 0))
                .put("permText", cmd.optString("perm_text"))
                .put("permDetail", cmd.optString("perm_detail"))
                .put("permBigDetail", cmd.optString("perm_big_detail"))
                .put("monthText", cmd.optString("month_text"))
                .put("monthDetail", cmd.optString("month_detail"))
                .put("monthChips", cmd.optString("month_chips"))
                .put("periodLabel", cmd.optString("period_label"))
                .put("lastReqText", cmd.optString("last_req_text"))
                .put("lastReqDetail", cmd.optString("last_req_detail"))
                .put("updatedAt", System.currentTimeMillis())
            val tmp = File(ctx.filesDir, "widget.json.tmp")
            tmp.writeText(obj.toString())
            val dest = File(ctx.filesDir, "widget.json")
            if (!tmp.renameTo(dest)) {
                dest.writeText(obj.toString())
                tmp.delete()
            }
        } catch (_: Exception) {
        }
        BasmetyWidgets.refreshAll(ctx)
    }

    // ---------------------------------------------------- v2.7 app lock
    // Framework BiometricPrompt only (no androidx.biometric AAR).
    // Every outcome — success, cancel, lockout, unavailable, no
    // foreground activity — writes bridge/biometric_result.json
    // {ok,error}; Rust decides what ok=false means (never a hard
    // lockout from the shell side).

    @Volatile private var biometricInFlight = false
    @Volatile private var biometricGeneration = 0

    private fun writeBiometricResult(ctx: Context, ok: Boolean, error: String) {
        biometricInFlight = false
        BridgeFiles.writeJson(ctx, "biometric_result.json", JSONObject()
            .put("ok", ok).put("error", error))
    }

    fun requestBiometric(ctx: Context) {
        if (biometricInFlight) return
        biometricInFlight = true
        val generation = ++biometricGeneration
        // Safety net: if the system prompt never calls back (activity
        // torn down mid-prompt on some OEM builds), Rust still gets an
        // honest ok=false instead of waiting on a stale result file,
        // and the next request is not blocked forever. A late callback
        // from this same prompt may still overwrite with the real
        // outcome; a newer prompt's result is never clobbered because
        // the timeout only fires while this generation is in flight.
        main.postDelayed({
            if (biometricInFlight && biometricGeneration == generation) {
                writeBiometricResult(ctx, false, "انتهت مهلة التحقق — حاول تاني")
            }
        }, 120_000)
        main.post {
            val act = mainActivity?.get()
            when {
                Build.VERSION.SDK_INT < 28 ->
                    writeBiometricResult(ctx, false, "جهازك مش بيدعم قفل البصمة")
                act == null || act.isFinishing || act.isDestroyed ->
                    writeBiometricResult(ctx, false, "التطبيق مش في المقدمة دلوقتي — افتح بصمتي وحاول تاني")
                else -> try {
                    val executor = act.mainExecutor
                    val prompt = BiometricPrompt.Builder(act)
                        .setTitle("بصمتي مقفول")
                        .setSubtitle("أكّد هويتك بالبصمة أو رمز الجهاز")
                        .apply {
                            if (Build.VERSION.SDK_INT >= 30) {
                                setAllowedAuthenticators(
                                    BiometricManager.Authenticators.BIOMETRIC_WEAK or
                                        BiometricManager.Authenticators.DEVICE_CREDENTIAL
                                )
                            } else {
                                // 28-29: device credential cannot be
                                // combined with a negative button, so
                                // fingerprint + explicit cancel.
                                setNegativeButton("إلغاء", executor) { _, _ ->
                                    writeBiometricResult(ctx, false, "اتلغى التحقق")
                                }
                            }
                        }
                        .build()
                    prompt.authenticate(
                        CancellationSignal(), executor,
                        object : BiometricPrompt.AuthenticationCallback() {
                            override fun onAuthenticationSucceeded(
                                result: BiometricPrompt.AuthenticationResult
                            ) {
                                writeBiometricResult(ctx, true, "")
                            }

                            override fun onAuthenticationError(
                                errorCode: Int, errString: CharSequence?
                            ) {
                                val msg = when (errorCode) {
                                    BiometricPrompt.BIOMETRIC_ERROR_USER_CANCELED,
                                    BiometricPrompt.BIOMETRIC_ERROR_CANCELED ->
                                        "اتلغى التحقق"
                                    BiometricPrompt.BIOMETRIC_ERROR_LOCKOUT ->
                                        "اتقفل التحقق مؤقتًا بعد محاولات غلط — استنى شوية وحاول تاني"
                                    BiometricPrompt.BIOMETRIC_ERROR_LOCKOUT_PERMANENT ->
                                        "اتقفل التحقق — افتح قفل الجهاز الأول وبعدين حاول تاني"
                                    BiometricPrompt.BIOMETRIC_ERROR_NO_BIOMETRICS ->
                                        "مفيش بصمة أو رمز جهاز متسجل على الجهاز"
                                    BiometricPrompt.BIOMETRIC_ERROR_HW_NOT_PRESENT,
                                    BiometricPrompt.BIOMETRIC_ERROR_HW_UNAVAILABLE ->
                                        "البصمة مش متاحة على الجهاز دلوقتي"
                                    else -> "مقدرناش نتحقق من هويتك — حاول تاني"
                                }
                                writeBiometricResult(ctx, false, msg)
                            }

                            // onAuthenticationFailed: prompt stays open
                            // for another try; no result yet.
                        }
                    )
                } catch (_: Exception) {
                    writeBiometricResult(ctx, false, "مقدرناش نفتح التحقق بالبصمة على الجهاز ده")
                }
            }
        }
    }

    // ------------------------------------------------------------ HTTP (fetch only; Rust parses)

    private fun httpGet(url: String, maxBytes: Int, noCache: Boolean = false): Pair<Int, String> {
        // https only, including every redirect hop (critique 67).
        if (!isHttpsUrl(url)) throw Exception("non-https URL refused")
        var current = url
        var hops = 0
        while (true) {
            val conn = (URL(current).openConnection() as HttpURLConnection).apply {
                connectTimeout = 15000
                readTimeout = 30000
                instanceFollowRedirects = false
                setRequestProperty("User-Agent", "BasmetyAndroid/2.3.0")
                if (noCache) {
                    useCaches = false
                    setRequestProperty("Cache-Control", "no-cache")
                    setRequestProperty("Pragma", "no-cache")
                }
            }
            val code = conn.responseCode
            if (code in 300..399) {
                val loc = conn.getHeaderField("Location")
                conn.disconnect()
                if (loc.isNullOrBlank() || ++hops > 6) return Pair(code, "")
                val next = URL(URL(current), loc).toString()
                if (!isHttpsUrl(next)) throw Exception("redirect to non-https refused")
                current = next
                continue
            }
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val bytes = stream?.readBytes() ?: ByteArray(0)
            val capped = if (bytes.size > maxBytes) bytes.copyOf(maxBytes) else bytes
            return Pair(code, String(capped, Charsets.UTF_8))
        }
    }

    private fun fetchToFile(ctx: Context, url: String, name: String, maxBytes: Int, noCache: Boolean = false) {
        try {
            val (code, body) = httpGet(url, maxBytes, noCache)
            BridgeFiles.writeJson(ctx, name, JSONObject()
                .put("ts", BridgeFiles.nowStamp()).put("ok", code == 200)
                .put("http", code).put("body", body).put("error", ""))
        } catch (e: Exception) {
            BridgeFiles.writeJson(ctx, name, JSONObject()
                .put("ts", BridgeFiles.nowStamp()).put("ok", false)
                .put("http", -1).put("body", "").put("error", e.message ?: "error"))
        }
    }

    private fun fetchHolidays(ctx: Context, url: String) {
        try {
            val (code, body) = httpGet(url, 3_000_000)
            if (code == 200) BridgeFiles.write(ctx, "holidays_page.html", body)
            BridgeFiles.writeJson(ctx, "holidays_result.json", JSONObject()
                .put("ts", BridgeFiles.nowStamp()).put("ok", code == 200)
                .put("http", code).put("bytes", body.length).put("error", ""))
        } catch (e: Exception) {
            BridgeFiles.writeJson(ctx, "holidays_result.json", JSONObject()
                .put("ts", BridgeFiles.nowStamp()).put("ok", false)
                .put("http", -1).put("bytes", 0).put("error", e.message ?: "error"))
        }
    }

    private fun openInstallSettings(ctx: Context) {
        try {
            val i = if (Build.VERSION.SDK_INT >= 26) {
                Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + ctx.packageName))
            } else Intent(Settings.ACTION_SECURITY_SETTINGS)
            i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            ctx.startActivity(i)
        } catch (_: Exception) { }
    }

    /** Download the update APK with progress, then hand it to the
     *  system installer. Never forces: Rust asked, user tapped.
     *  https is enforced on the initial URL and every redirect hop,
     *  and {"action":"cancel_download_update"} aborts mid-flight
     *  (critique 67). No hash check here: the shell has no trusted
     *  expected digest to compare against — that needs Rust/version
     *  metadata to publish one. */
    private fun downloadUpdate(ctx: Context, url: String) {
        fun progress(state: String, pct: Int, msg: String) {
            BridgeFiles.writeJson(ctx, "update_progress.json", JSONObject()
                .put("ts", BridgeFiles.nowStamp()).put("state", state)
                .put("pct", pct).put("msg", msg))
        }
        // Slot claimed by tryBeginUpdateDownload(); finally releases it.
        val out = File(ctx.cacheDir, "basmety_update.apk")
        try {
            if (updateCancelRequested) throw InterruptedException("cancelled")
            if (!isHttpsUrl(url)) throw Exception("رابط التحديث مش https — اترفض")
            if (Build.VERSION.SDK_INT >= 26 && !ctx.packageManager.canRequestPackageInstalls()) {
                progress("need_permission", 0, "محتاج تسمح لبصمتي بتثبيت التحديثات من الإعدادات الأول")
                main.post { openInstallSettings(ctx) }
                return
            }
            progress("downloading", 0, "بيتنزّل التحديث…")
            if (out.exists()) out.delete()
            var current = url
            var hops = 0
            while (true) {
                if (updateCancelRequested) throw InterruptedException("cancelled")
                val conn = (URL(current).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 15000
                    readTimeout = 30000
                    instanceFollowRedirects = false
                    setRequestProperty("User-Agent", "BasmetyAndroid/2.3.0")
                }
                activeUpdateConn = conn
                val code = conn.responseCode
                if (code in 300..399) {
                    val loc = conn.getHeaderField("Location")
                    conn.disconnect()
                    activeUpdateConn = null
                    if (loc.isNullOrBlank() || ++hops > 6) throw Exception("توجيهات كتير أو فاضية (HTTP $code)")
                    val next = URL(URL(current), loc).toString()
                    if (!isHttpsUrl(next)) {
                        throw Exception("التحديث حاول يروح لرابط مش https — وقفناه")
                    }
                    current = next
                    continue
                }
                if (code != 200) throw Exception("HTTP $code من سيرفر التنزيل")
                val total = conn.contentLengthLong
                var read = 0L
                var lastPct = -2
                conn.inputStream.use { input ->
                    FileOutputStream(out).use { fos ->
                        val buf = ByteArray(64 * 1024)
                        while (true) {
                            if (updateCancelRequested) throw InterruptedException("cancelled")
                            val n = input.read(buf)
                            if (n <= 0) break
                            fos.write(buf, 0, n)
                            read += n
                            val pct = if (total > 0) ((read * 100) / total).toInt().coerceIn(0, 100) else -1
                            if (pct != lastPct) {
                                lastPct = pct
                                progress("downloading", pct, "بيتنزّل التحديث…")
                            }
                        }
                    }
                }
                if (updateCancelRequested) throw InterruptedException("cancelled")
                if (total > 0 && read != total) throw Exception("التنزيل وقف بدري: $read من $total بايت")
                if (out.length() < 100_000) throw Exception("الملف اللي نزل صغير بشكل مريب (${out.length()} بايت)")
                break
            }
            progress("installing", 100, "اتنزّل — بيفتح المثبّت…")
            val uri = FileProvider.getUriForFile(ctx, "com.ahmed.basmety.fileprovider", out)
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            main.post { try { ctx.startActivity(intent) } catch (_: Exception) { } }
        } catch (e: Exception) {
            // Cancel (flag/disconnect) and real errors both drop the
            // partial APK so a half file can never be installed.
            try { if (out.exists()) out.delete() } catch (_: Exception) { }
            if (updateCancelRequested) {
                progress("cancelled", 0, "اتلغى تنزيل التحديث")
            } else {
                progress("error", 0, "فشل تنزيل التحديث: ${e.message}")
            }
        } finally {
            activeUpdateConn = null
            updateDownloading = false
            updateCancelRequested = false
        }
    }
}

/** Phase 4 Excel export hand-off: Rust generated the .xlsx into
 *  files/exports/; this Activity only shares it (FileProvider +
 *  ACTION_SEND chooser) or saves it where Ahmed picks (Storage
 *  Access Framework ACTION_CREATE_DOCUMENT). Result -> bridge. */
class ExportActivity : Activity() {
    private var launched = false
    private var pausedOnce = false

    private fun exportFile(): File? {
        val name = intent?.getStringExtra("filename") ?: return null
        // Basename only — Rust names the file, never a path.
        val safe = File(name).name
        if (safe.isBlank() || safe != name) return null
        val f = File(File(filesDir, "exports"), safe)
        return if (f.exists() && f.length() > 0) f else null
    }

    private fun report(ok: Boolean, msg: String) {
        BridgeFiles.writeJson(this, "export_result.json", JSONObject()
            .put("ts", BridgeFiles.nowStamp()).put("ok", ok).put("msg", msg))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val file = exportFile()
        if (file == null) {
            report(false, "ملف التصدير مش موجود — جرّب تولّده تاني")
            Toast.makeText(this, "ملف التصدير مش موجود", Toast.LENGTH_LONG).show()
            finish()
            return
        }
        val mime = intent?.getStringExtra("mime") ?: "application/octet-stream"
        val mode = intent?.getStringExtra("mode") ?: "share"
        launched = true
        try {
            if (mode == "save") {
                val i = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
                    addCategory(Intent.CATEGORY_OPENABLE)
                    type = mime
                    putExtra(Intent.EXTRA_TITLE, file.name)
                }
                @Suppress("DEPRECATION")
                startActivityForResult(i, 41)
            } else {
                val uri = FileProvider.getUriForFile(
                    this, "com.ahmed.basmety.fileprovider", file)
                val send = Intent(Intent.ACTION_SEND).apply {
                    type = mime
                    putExtra(Intent.EXTRA_STREAM, uri)
                    putExtra(Intent.EXTRA_SUBJECT, file.name)
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                startActivity(Intent.createChooser(send, "شارك ملف الإكسل"))
                report(true, "اتفتحت شاشة المشاركة — اختار هتبعته فين")
            }
        } catch (e: Exception) {
            report(false, "مقدرناش نفتح المشاركة/الحفظ: ${e.message}")
            Toast.makeText(this, "مقدرناش نفتح المشاركة/الحفظ", Toast.LENGTH_LONG).show()
            finish()
        }
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != 41) return
        val file = exportFile()
        val uri = data?.data
        if (resultCode == RESULT_OK && uri != null && file != null) {
            try {
                contentResolver.openOutputStream(uri)?.use { out ->
                    file.inputStream().use { it.copyTo(out) }
                } ?: throw Exception("مفيش مكان للكتابة")
                report(true, "اتحفظ ملف الإكسل في المكان اللي اخترته ✓")
                Toast.makeText(this, "اتحفظ ملف الإكسل ✓", Toast.LENGTH_SHORT).show()
            } catch (e: Exception) {
                report(false, "الحفظ فشل: ${e.message}")
                Toast.makeText(this, "الحفظ فشل", Toast.LENGTH_LONG).show()
            }
        } else {
            report(false, "الحفظ اتلغى — الملف لسه جوه التطبيق وتقدر تحاول تاني")
        }
        finish()
    }

    override fun onResume() {
        super.onResume()
        // Share mode: after returning from the chooser, close quietly.
        if (launched && pausedOnce && (intent?.getStringExtra("mode") ?: "share") != "save") {
            finish()
        }
    }

    override fun onPause() {
        super.onPause()
        if (launched) pausedOnce = true
    }
}

/** v2.9 encrypted-backup import: user picks the .basmety-backup
 *  file (SAF); bytes land in files/import_backup.bin and Rust
 *  decrypts with the password Ahmed types in-app. Result bridge. */
class ImportBackupActivity : Activity() {
    private fun report(ok: Boolean, msg: String) {
        BridgeFiles.writeJson(this, "import_result.json", JSONObject()
            .put("ts", BridgeFiles.nowStamp()).put("ok", ok).put("msg", msg))
    }
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        try {
            val i = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                type = "*/*"
            }
            @Suppress("DEPRECATION")
            startActivityForResult(i, 42)
        } catch (e: Exception) {
            report(false, "مقدرناش نفتح اختيار الملفات: ${e.message}")
            finish()
        }
    }
    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != 42) { finish(); return }
        val uri = data?.data
        if (resultCode == RESULT_OK && uri != null) {
            try {
                val bytes = contentResolver.openInputStream(uri)?.use { it.readBytes() }
                    ?: throw Exception("الملف فاضي")
                if (bytes.size > 20_000_000) throw Exception("الملف كبير أوي — دي مش نسخة بصمتي الاحتياطية")
                File(filesDir, "import_backup.bin").writeBytes(bytes)
                report(true, "الملف وصل — اكتب كلمة سر النسخة الاحتياطية عشان نسترجعها")
            } catch (e: Exception) {
                report(false, "قراءة الملف فشلت: ${e.message}")
            }
        } else {
            report(false, "اختيار الملف اتلغى")
        }
        finish()
    }
}

class ReminderReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent?) {
        val prefs = ctx.getSharedPreferences("basmety_reminder", Context.MODE_PRIVATE)
        val quietStart = prefs.getInt("quiet_start", 23 * 60)
        val quietEnd = prefs.getInt("quiet_end", 6 * 60)
        if (ShellNotifier.inQuiet(quietStart, quietEnd)) return
        val title = prefs.getString("title", "قرب ميعاد انصرافك 🏁") ?: "قرب ميعاد انصرافك 🏁"
        val body = prefs.getString("body", "متنساش بصمة الخروج.") ?: "متنساش بصمة الخروج."
        ShellNotifier.notify(ctx, 9200, title, body, alert = true)
    }
}

class BootReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent?) {
        // Reminder + persisted v2.7 alerts + hourly bg sync (the
        // manifest also routes MY_PACKAGE_REPLACED here so a manual
        // APK update re-arms everything the same way).
        ShellBridge.rescheduleAfterBoot(ctx)
    }
}

/** v2.7 one-shot alert (incl. monthly summary id 9203): quiet hours
 *  from the intent extras, exactly like ReminderReceiver. */
class AlertReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent?) {
        val id = intent?.getIntExtra("alert_id", 0) ?: 0
        if (id == 0) return
        ShellBridge.removePersistedAlert(ctx, id)
        val quietStart = intent?.getIntExtra("quiet_start", 23 * 60) ?: (23 * 60)
        val quietEnd = intent?.getIntExtra("quiet_end", 6 * 60) ?: (6 * 60)
        if (ShellNotifier.inQuiet(quietStart, quietEnd)) return
        val title = intent?.getStringExtra("alert_title")?.ifBlank { null } ?: "بصمتي"
        val body = intent?.getStringExtra("alert_body") ?: ""
        ShellNotifier.notify(ctx, id, title, body, alert = true)
    }
}

/** v2.7 hourly background sync tick. Starts PortalActivity with the
 *  exact extras/flags a Rust silent attendance sync uses
 *  (mode="sync", silent=true, excluded from recents — hidden window,
 *  alpha 0, silent abort). If a portal job is already running, or
 *  Android/OEM background-start rules block the launch, this does
 *  nothing at all: no notification, no visible record. */
class BgSyncReceiver : BroadcastReceiver() {
    override fun onReceive(ctx: Context, intent: Intent?) {
        try {
            if (!ShellBridge.bgSyncEnabled(ctx)) return
            if (ShellBridge.portalJobRunning(ctx)) return
            val i = Intent(ctx, PortalActivity::class.java)
            i.putExtra("mode", "sync")
            i.putExtra("silent", true)
            i.addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or
                    Intent.FLAG_ACTIVITY_EXCLUDE_FROM_RECENTS
            )
            ctx.startActivity(i)
        } catch (_: Exception) {
            // Background start blocked — best-effort by design.
        }
    }
}

/** v2.8 home-screen widgets (Ahmed approved all six + customize by
 *  phone): six picker entries, each instance's content can be changed
 *  in the config screen, layout adapts to the launcher size
 *  (compact = headline only, full = headline + detail + progress).
 *  Data comes only from files/widget.json written by Rust from local
 *  synced data — widgets never trigger sync. Tap opens the app;
 *  quick-action buttons deep-link to the request form (no submit). */

/** v2.8.2 portal credential store. AES-256-GCM with a key generated
 *  inside Android Keystore (never leaves the device, not exportable);
 *  only IV+ciphertext (Base64) sit in app-private SharedPreferences.
 *  allowBackup=false in the manifest, so nothing here is backed up.
 *  The password is returned only to PortalActivity's auto-login,
 *  which fills the ERP login form on the ERP origin itself. */
object CredStore {
    private const val PREFS = "basmety_creds"
    private const val ALIAS = "basmety_portal_creds"

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        gen.init(
            KeyGenParameterSpec.Builder(
                ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return gen.generateKey()
    }

    private fun encrypt(plain: String): String {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val ct = cipher.doFinal(plain.toByteArray(Charsets.UTF_8))
        return Base64.encodeToString(cipher.iv, Base64.NO_WRAP) + ":" +
            Base64.encodeToString(ct, Base64.NO_WRAP)
    }

    private fun decrypt(stored: String): String? = try {
        val (ivB64, ctB64) = stored.split(":", limit = 2)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(
            Cipher.DECRYPT_MODE, key(),
            GCMParameterSpec(128, Base64.decode(ivB64, Base64.NO_WRAP))
        )
        String(cipher.doFinal(Base64.decode(ctB64, Base64.NO_WRAP)), Charsets.UTF_8)
    } catch (_: Exception) {
        null
    }

    fun save(ctx: Context, user: String, pass: String): Boolean = try {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
            .putString("u", encrypt(user))
            .putString("p", encrypt(pass))
            .apply()
        true
    } catch (_: Exception) {
        false
    }

    /** (username, password) or null when nothing saved / undecryptable. */
    fun load(ctx: Context): Pair<String, String>? {
        val prefs = ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val u = prefs.getString("u", null)?.let { decrypt(it) } ?: return null
        val p = prefs.getString("p", null)?.let { decrypt(it) } ?: return null
        return if (u.isBlank() || p.isEmpty()) null else u to p
    }

    fun savedUsername(ctx: Context): String? = load(ctx)?.first

    fun clear(ctx: Context) {
        ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().clear().apply()
        try {
            val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
            if (ks.containsAlias(ALIAS)) ks.deleteEntry(ALIAS)
        } catch (_: Exception) {
        }
    }

    /** Username-only status for Rust Settings (never the password). */
    fun writeStatus(ctx: Context) {
        BridgeFiles.writeJson(ctx, "creds_status.json", JSONObject()
            .put("saved", savedUsername(ctx) != null)
            .put("username", savedUsername(ctx) ?: "")
            .put("ts", BridgeFiles.nowStamp()))
    }
}

object BasmetyWidgets {
    val MODES = listOf(
        "today" to "حالة اليوم",
        "permissions" to "عدّاد الأذونات",
        "month" to "ملخص الشهر",
        "quick" to "أزرار سريعة",
        "lastreq" to "حالة آخر طلب",
        "countdown" to "تنبيه الانصراف"
    )
    val PROVIDERS = listOf(
        BasmetyWidgetProvider::class.java,
        BasmetyWidgetPermissions::class.java,
        BasmetyWidgetMonth::class.java,
        BasmetyWidgetQuick::class.java,
        BasmetyWidgetLastReq::class.java,
        BasmetyWidgetCountdown::class.java
    )

    fun refreshAll(ctx: Context) {
        try {
            val mgr = AppWidgetManager.getInstance(ctx)
            for (cls in PROVIDERS) {
                val ids = mgr.getAppWidgetIds(ComponentName(ctx, cls))
                if (ids.isNotEmpty()) {
                    val provider = cls.getDeclaredConstructor().newInstance() as AppWidgetProvider
                    provider.onUpdate(ctx, mgr, ids)
                }
            }
        } catch (_: Exception) {
        }
    }

    fun modeFor(ctx: Context, id: Int, fallback: String): String =
        ctx.getSharedPreferences("basmety_widgets", Context.MODE_PRIVATE)
            .getString("mode_$id", fallback) ?: fallback

    fun setMode(ctx: Context, id: Int, mode: String) {
        ctx.getSharedPreferences("basmety_widgets", Context.MODE_PRIVATE)
            .edit().putString("mode_$id", mode).apply()
    }
}

open class BasmetyWidgetBase(private val defaultMode: String) : AppWidgetProvider() {
    override fun onUpdate(ctx: Context, mgr: AppWidgetManager, ids: IntArray) {
        for (id in ids) {
            try {
                mgr.updateAppWidget(id, buildViews(ctx, mgr, id))
            } catch (_: Exception) {
            }
        }
    }

    override fun onAppWidgetOptionsChanged(
        ctx: Context, mgr: AppWidgetManager, id: Int, newOptions: Bundle
    ) {
        try {
            mgr.updateAppWidget(id, buildViews(ctx, mgr, id))
        } catch (_: Exception) {
        }
    }

    override fun onDeleted(ctx: Context, ids: IntArray) {
        val prefs = ctx.getSharedPreferences("basmety_widgets", Context.MODE_PRIVATE).edit()
        for (id in ids) prefs.remove("mode_$id")
        prefs.apply()
    }

    private fun remainingText(target: Long): String {
        if (target <= 0) return ""
        val diff = target - System.currentTimeMillis()
        if (diff <= 0) return "عدّى ميعاد انصرافك — بصّم خروج"
        val totalMins = maxOf(1L, diff / 60_000)
        val h = totalMins / 60
        val m = totalMins % 60
        return if (h > 0) "فاضل $h س $m د على الانصراف" else "فاضل $m د على الانصراف"
    }

    /** Live countdown duration «02:15» from the target epoch, so the
     *  تنبيه الانصراف widget stays fresh between Rust payload writes. */
    private fun countdownDuration(target: Long, fallback: String): String {
        if (target <= 0) return fallback.ifBlank { "00:00" }
        val diff = target - System.currentTimeMillis()
        if (diff <= 0) return "00:00"
        val totalMins = (diff + 59_999) / 60_000
        return String.format("%02d:%02d", totalMins / 60, totalMins % 60)
    }

    /** Progress ring bitmap (proposal A): green arc on a faint track. */
    private fun ringBitmap(pct: Int): Bitmap {
        val size = 252
        val bmp = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bmp)
        val stroke = 26f
        val rect = RectF(stroke, stroke, size - stroke, size - stroke)
        val track = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = stroke
            color = Color.argb(46, 20, 48, 31)
        }
        canvas.drawArc(rect, 0f, 360f, false, track)
        val arc = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = stroke
            strokeCap = Paint.Cap.ROUND
            color = Color.rgb(22, 163, 74)
        }
        canvas.drawArc(rect, -90f, pct.coerceIn(0, 100) * 3.6f, false, arc)
        return bmp
    }

    /** Fingerprint watermark bitmap: concentric purple arcs, faint. */
    private fun watermarkBitmap(): Bitmap {
        val size = 360
        val bmp = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bmp)
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 13f
            strokeCap = Paint.Cap.ROUND
            color = Color.argb(52, 91, 59, 177)
        }
        var r = 46f
        while (r < size * 0.72f) {
            val rect = RectF(size / 2f - r, size / 2f - r, size / 2f + r, size / 2f + r)
            canvas.drawArc(rect, 118f, 304f, false, paint)
            r += 44f
        }
        return bmp
    }

    /** Layout bucket from launcher size (dp). Mirrors Rust
     *  `widget_bucket` in src/features.rs — keep thresholds in sync.
     *  v2.8.2: Ahmed's ~110dp-tall widgets clipped the essential
     *  line under the old compact/full split, so Short (70–134dp)
     *  shrinks padding/ring/fonts before dropping anything. */
    private fun widgetBucket(minW: Int, minH: Int): Int = when {
        minW < 170 || minH < 70 -> 0 // compact
        minH < 135 -> 1 // short
        else -> 2 // full
    }

    private fun buildViews(ctx: Context, mgr: AppWidgetManager, id: Int): RemoteViews {
        val mode = BasmetyWidgets.modeFor(ctx, id, defaultMode)
        val opts = mgr.getAppWidgetOptions(id)
        val minW = opts?.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 180) ?: 180
        val minH = opts?.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT, 90) ?: 90
        val bucket = widgetBucket(minW, minH)
        val compact = bucket == 0
        val short = bucket == 1
        var o: JSONObject? = null
        try {
            val f = File(ctx.filesDir, "widget.json")
            if (f.exists()) o = JSONObject(f.readText())
        } catch (_: Exception) {
        }
        var title = BasmetyWidgets.MODES.firstOrNull { it.first == mode }?.second ?: "بصمتي"
        // v2.8.3: month widget names the user's actual period dates,
        // not a bare calendar-month name.
        if (mode == "month") {
            val lbl = o?.optString("periodLabel").orEmpty()
            if (lbl.isNotBlank()) title = "ملخص الفترة · $lbl"
        }
        if (mode == "quick") {
            val views = RemoteViews(
                ctx.packageName,
                if (bucket == 2) AppR.layout.widget_basmety_quick
                else AppR.layout.widget_basmety_quick_short
            )
            views.setTextViewText(AppR.id.widget_title, title)
            views.setOnClickPendingIntent(
                AppR.id.widget_btn_perm, deepLink(ctx, id * 10 + 1, "timeOff")
            )
            views.setOnClickPendingIntent(
                AppR.id.widget_btn_mission, deepLink(ctx, id * 10 + 2, "businessTrip")
            )
            return views
        }
        val layout = when (bucket) {
            0 -> AppR.layout.widget_basmety_compact
            1 -> AppR.layout.widget_basmety_short
            else -> AppR.layout.widget_basmety
        }
        val views = RemoteViews(ctx.packageName, layout)
        // Glass: lavender only for the حالة اليوم flagship.
        views.setInt(
            AppR.id.widget_root, "setBackgroundResource",
            if (mode == "today") AppR.drawable.widget_bg_today
            else AppR.drawable.widget_bg
        )
        views.setTextViewText(AppR.id.widget_title, title)
        var primary = "افتح بصمتي عشان تتحدث البيانات"
        var secondary = ""
        var primarySp = 26f
        if (o != null) {
            val target = o.optLong("targetEpochMs", 0)
            when (mode) {
                "permissions" -> {
                    primary = o.optString("permText").ifBlank { "—" }
                    secondary = o.optString("permBigDetail")
                        .ifBlank { o.optString("permDetail") }
                    primarySp = 32f
                }
                "month" -> {
                    primary = o.optString("monthText").ifBlank { "—" }
                    secondary = o.optString("monthDetail")
                    primarySp = 17f
                }
                "lastreq" -> {
                    primary = o.optString("lastReqText").ifBlank { "لسه مفيش طلبات" }
                    secondary = o.optString("lastReqDetail")
                    primarySp = 19f
                }
                "countdown" -> {
                    // Countdown only (proposal A / ChatGPT): big
                    // duration + ONE detail line. Regression: the
                    // checked-out line was duplicated primary+secondary.
                    primary = countdownDuration(target, o.optString("countdown"))
                    secondary = o.optString("countdownDetail")
                        .ifBlank { remainingText(target) }
                    primarySp = 36f
                }
                else -> { // today flagship
                    primary = o.optString("headline")
                        .ifBlank { o.optString("status") }
                    val inL = o.optString("inLabel")
                    val outL = o.optString("outLabel")
                    secondary = when {
                        inL.isNotBlank() && outL.isNotBlank() ->
                            "دخلت $inL ← خرجت $outL"
                        inL.isNotBlank() ->
                            "دخلت $inL — " + remainingText(target)
                                .ifBlank { o.optString("status") }
                        else -> o.optString("status")
                    }
                    primarySp = 28f
                }
            }
        }
        if (secondary == primary) secondary = ""
        views.setTextViewText(AppR.id.widget_in, primary)
        views.setTextViewTextSize(
            AppR.id.widget_in, TypedValue.COMPLEX_UNIT_SP,
            when (bucket) {
                0 -> minOf(primarySp, 19f)
                // Short: shrink the headline so the essential
                // secondary line always fits under it.
                1 -> minOf(primarySp, if (mode == "countdown") 30f else 22f)
                else -> primarySp
            }
        )
        if (compact) {
            // Essential line survives even compact; at very short
            // heights the title yields before the data does.
            views.setTextViewText(AppR.id.widget_remaining, secondary)
            views.setViewVisibility(
                AppR.id.widget_remaining,
                if (secondary.isBlank()) View.GONE else View.VISIBLE
            )
            if (minH < 55) {
                views.setViewVisibility(AppR.id.widget_title, View.GONE)
            }
        }
        // «يدوي» small neutral badge (today + compact layouts have it).
        val manual = mode == "today" && (o?.optBoolean("manualIn", false) == true)
        views.setViewVisibility(
            AppR.id.widget_badge, if (manual) View.VISIBLE else View.GONE
        )
        if (!compact) {
            views.setTextViewText(AppR.id.widget_remaining, secondary)
            val pct = o?.optInt("progressPct", 0) ?: 0
            // Month chips replace the text lines when available.
            val chips = o?.optString("monthChips").orEmpty()
                .split("|").filter { it.isNotBlank() }
            val showChips = mode == "month" && chips.size >= 6
            views.setViewVisibility(
                AppR.id.widget_chips, if (showChips) View.VISIBLE else View.GONE
            )
            if (showChips) {
                val chipIds = listOf(
                    AppR.id.widget_chip1, AppR.id.widget_chip2, AppR.id.widget_chip3,
                    AppR.id.widget_chip4, AppR.id.widget_chip5, AppR.id.widget_chip6
                )
                chipIds.forEachIndexed { i, cid ->
                    views.setTextViewText(cid, chips[i])
                }
                views.setViewVisibility(AppR.id.widget_in, View.GONE)
                views.setViewVisibility(AppR.id.widget_remaining, View.GONE)
            }
            // Flagship ring + fingerprint watermark (today only).
            val flagship = mode == "today" && o != null
            views.setViewVisibility(
                AppR.id.widget_ring, if (flagship) View.VISIBLE else View.GONE
            )
            views.setViewVisibility(
                AppR.id.widget_watermark, if (flagship) View.VISIBLE else View.GONE
            )
            if (flagship) {
                views.setImageViewBitmap(AppR.id.widget_ring_img, ringBitmap(pct))
                views.setTextViewText(AppR.id.widget_ring_pct, "$pct٪")
                views.setImageViewBitmap(AppR.id.widget_watermark, watermarkBitmap())
            }
            views.setProgressBar(AppR.id.widget_progress, 100, pct, false)
            views.setViewVisibility(
                AppR.id.widget_progress,
                if (mode == "countdown") View.VISIBLE else View.GONE
            )
        }
        val open = Intent(ctx, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        val pi = PendingIntent.getActivity(
            ctx, 9205 + id, open,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        views.setOnClickPendingIntent(AppR.id.widget_root, pi)
        return views
    }

    private fun deepLink(ctx: Context, req: Int, kind: String): PendingIntent {
        val intent = Intent(ctx, BasmetyDeepLinkActivity::class.java)
            .putExtra("kind", kind)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        return PendingIntent.getActivity(
            ctx, req, intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
    }
}

class BasmetyWidgetProvider : BasmetyWidgetBase("today")
class BasmetyWidgetPermissions : BasmetyWidgetBase("permissions")
class BasmetyWidgetMonth : BasmetyWidgetBase("month")
class BasmetyWidgetQuick : BasmetyWidgetBase("quick")
class BasmetyWidgetLastReq : BasmetyWidgetBase("lastreq")
class BasmetyWidgetCountdown : BasmetyWidgetBase("countdown")

/** Quick-action target: writes bridge/deep_link.json for Rust, then
 *  opens the app. The form opens prefilled; submission still needs
 *  Ahmed's explicit in-app confirmation. */
class BasmetyDeepLinkActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        try {
            val kind = intent?.getStringExtra("kind") ?: ""
            if (kind == "timeOff" || kind == "businessTrip" || kind == "leave") {
                val dir = File(filesDir, "bridge")
                dir.mkdirs()
                File(dir, "deep_link.json")
                    .writeText(JSONObject().put("kind", kind).toString())
            }
        } catch (_: Exception) {
        }
        try {
            startActivity(
                Intent(this, MainActivity::class.java)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            )
        } catch (_: Exception) {
        }
        finish()
    }
}

/** Per-instance widget customization: choose what this widget shows.
 *  Size itself is the launcher's resize handles; layout adapts. */
class BasmetyWidgetConfigActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setResult(RESULT_CANCELED)
        val id = intent?.extras?.getInt(
            AppWidgetManager.EXTRA_APPWIDGET_ID, AppWidgetManager.INVALID_APPWIDGET_ID
        ) ?: AppWidgetManager.INVALID_APPWIDGET_ID
        if (id == AppWidgetManager.INVALID_APPWIDGET_ID) {
            finish()
            return
        }
        val layout = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(48, 48, 48, 48)
        }
        layout.addView(TextView(this).apply {
            text = "الويدجت ده يعرض إيه؟"
            textSize = 20f
        })
        for ((mode, label) in BasmetyWidgets.MODES) {
            layout.addView(Button(this).apply {
                text = label
                setOnClickListener {
                    BasmetyWidgets.setMode(this@BasmetyWidgetConfigActivity, id, mode)
                    BasmetyWidgets.refreshAll(this@BasmetyWidgetConfigActivity)
                    val result = Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
                    setResult(RESULT_OK, result)
                    finish()
                }
            })
        }
        setContentView(layout)
    }
}

// =====================================================================
// PortalActivity — separate shell-side Activity with its own WebView
// (the Dioxus UI itself lives in a WebView, so the portal cannot be
// a page inside it). Loads check_in_out (or login), keeps the session
// cookie across launches, injects assets/browser_extract.js, and
// returns the extraction JSON to Rust via bridge/portal_result.json.
// =====================================================================
class PortalActivity : Activity() {
    companion object {
        /** Live PortalActivity count, so the v2.7 hourly bg sync can
         *  skip its tick while any portal job is already running. */
        val activeInstances = java.util.concurrent.atomic.AtomicInteger(0)
    }

    private lateinit var webView: WebView
    private lateinit var domainView: TextView
    private lateinit var statusView: TextView
    // Origin tracking for the JS bridge (critique 17): updated on the
    // UI thread at every navigation; bridge methods run on a binder
    // thread and only accept results while this is the ERP origin.
    @Volatile private var currentPortalUrl: String = ""
    @Volatile private var bridgeRejectNoted = false
    private lateinit var loadingOverlay: LinearLayout
    private lateinit var loadingBar: ProgressBar
    private var loadingDone = false
    private lateinit var detailsView: TextView
    private lateinit var detailsScroll: ScrollView
    private var mode: String = "sync"
    // Silent sync: window alpha 0 + not touchable/focusable, no
    // toasts, login/failure abort silently with an honest error
    // result for Rust (last_sync_error), never a visible portal.
    private var silent: Boolean = false
    private var silentDone: Boolean = false
    private var running = false
    private var autoTried = false
    private var wantExtract = false
    private var onCheckinPage = false
    private var loadFailed = false
    private val notes = mutableListOf<String>()
    private var snapshotJson: String = ""
    private val main = Handler(Looper.getMainLooper())
    private val extractScript: String by lazy {
        try { assets.open("browser_extract.js").bufferedReader().readText() } catch (_: Exception) { "" }
    }
    private val requestsScript: String by lazy {
        try { assets.open("requests_bridge.js").bufferedReader().readText() } catch (_: Exception) { "" }
    }
    private val salaryScript: String by lazy {
        try { assets.open("salary_bridge.js").bufferedReader().readText() } catch (_: Exception) { "" }
    }
    // Phase 4 salary-slip read (read-only; no clicks, no form changes)
    private var salaryRunning = false
    private var salaryAutoTried = false

    // ---- Phase 3 request-job state (sequencing only; decisions in Rust)
    private data class JobStep(val url: String, val path: String, val action: String, val kind: String)
    private var job: JSONObject? = null
    private var jobId: String = ""
    private var jobAction: String = ""
    private val jobSteps = mutableListOf<JobStep>()
    private var stepIndex = 0
    private var stepRunning = false
    private var stepStartedAt = 0L
    private var applyClicked = false
    private var cancelClicked = false
    private var clickedAt = 0L
    private var jobFinished = false
    private var waitingLogin = false
    // v2.8.2 auto re-login: one attempt per expiry; a confirmed
    // submit that bounced to login BEFORE any click is retried once
    // after re-login (nothing was submitted, so no duplicate risk).
    private var autoLoginTried = false
    private var autoLoginPending = false
    private var submitRetriedAfterLogin = false
    private val jobResults = JSONArray()
    private var stepTimeout: Runnable? = null

    private fun isJobMode(): Boolean = jobSteps.isNotEmpty()

    private fun formPath(kind: String): String = when (kind) {
        "leave" -> "/hri/en/leave_application"
        "timeOff" -> "/hri/en/time_off_application"
        else -> "/hri/en/business_trip_application"
    }
    private fun listPath(kind: String): String = when (kind) {
        "leave" -> "/hri/en/leave_mylist"
        "timeOff" -> "/hri/en/time_off_mylist"
        else -> "/hri/en/business_trip_mylist"
    }

    private fun setupJob() {
        val raw = intent?.getStringExtra("job") ?: return
        val parsed = try { JSONObject(raw) } catch (_: Exception) { return }
        job = parsed
        jobId = parsed.optString("jobId", "")
        jobAction = parsed.optString("action", "")
        val kind = parsed.optString("kind", "businessTrip")
        when (jobAction) {
            "requests_sync" -> {
                for (k in listOf("businessTrip", "leave", "timeOff")) {
                    jobSteps.add(JobStep("https://erp.hu.edu.eg" + listPath(k), listPath(k), "mylist", k))
                }
                // balances live on the application pages
                for (k in listOf("leave", "timeOff")) {
                    jobSteps.add(JobStep("https://erp.hu.edu.eg" + formPath(k), formPath(k), "balances", k))
                }
            }
            "prepare" -> jobSteps.add(
                JobStep("https://erp.hu.edu.eg" + formPath(kind), formPath(kind), "prepare", kind))
            "submit" -> {
                jobSteps.add(JobStep("https://erp.hu.edu.eg" + formPath(kind), formPath(kind), "submit", kind))
                jobSteps.add(JobStep("https://erp.hu.edu.eg" + listPath(kind), listPath(kind), "mylist", kind))
            }
            "cancel" -> {
                jobSteps.add(JobStep("https://erp.hu.edu.eg" + listPath(kind), listPath(kind), "cancel", kind))
                jobSteps.add(JobStep("https://erp.hu.edu.eg" + listPath(kind), listPath(kind), "mylist", kind))
            }
        }
    }

    private fun stepStatusText(step: JobStep): String = when (step.action) {
        "mylist" -> "بنقرا قائمة طلباتك من البوابة…"
        "balances" -> "بنقرا رصيدك من البوابة…"
        "prepare" -> "بنفحص نموذج الطلب ونملاه ونقراه راجع — من غير تقديم…"
        "submit" -> "بنقدّم الطلب زي ما راجعته بالظبط وبنتحقق من القائمة…"
        "cancel" -> "بنلغي الطلب من القائمة وبنتحقق…"
        else -> "شغالين على البوابة…"
    }

    private fun runCurrentStep() {
        if (jobFinished || stepRunning || stepIndex >= jobSteps.size) return
        if (!isErpUrl(webView.url ?: currentPortalUrl)) {
            setStatus("⚠️ دي مش بوابة الجامعة — ارجع للبوابة الأول وبعدين دوس «▶ تنفيذ»")
            return
        }
        val step = jobSteps[stepIndex]
        if (requestsScript.isBlank()) {
            finishJob("⚠️ ملف الطلبات مش موجود في التطبيق — حدّث التطبيق")
            return
        }
        stepRunning = true
        waitingLogin = false
        stepStartedAt = System.currentTimeMillis()
        setStatus(stepStatusText(step))
        addNote("خطوة ${stepIndex + 1}/${jobSteps.size}: ${step.action} (${step.kind})")
        val stepJob = JSONObject()
            .put("jobId", jobId)
            .put("action", step.action)
            .put("kind", step.kind)
        job?.optJSONObject("payload")?.let { stepJob.put("payload", it) }
        job?.optJSONObject("expected")?.let { stepJob.put("expected", it) }
        job?.optJSONObject("match")?.let { stepJob.put("match", it) }
        webView.evaluateJavascript(
            requestsScript + "\nBasmetyErpBridge.runJob(" + JSONObject.quote(stepJob.toString()) + ");",
            null
        )
        stepTimeout?.let { main.removeCallbacks(it) }
        val timeout = Runnable { onStepTimeout() }
        stepTimeout = timeout
        main.postDelayed(timeout, 55_000)
    }


    /** Fill + submit the ERP login form with saved credentials.
     *  Only ever called on the ERP origin login page (onPageFinished
     *  guards isErpUrl first). Returns false when nothing is saved
     *  or this expiry already had its one attempt. */
    private fun tryAutoLogin(): Boolean {
        if (autoLoginTried || autoLoginPending) return false
        val creds = CredStore.load(this) ?: return false
        autoLoginTried = true
        autoLoginPending = true
        if (!silent) setStatus("جلسة البوابة انتهت — بندخل لوحدنا ببياناتك المحفوظة…")
        addNote("محاولة دخول تلقائي ببيانات محفوظة (مشفرة على الجهاز)")
        val js = """
            (function(){
              var pw=document.querySelector('input[type=password]');
              if(!pw) return 'no-pw';
              var form=pw.form||document;
              var user=form.querySelector('input[type=email],input[name*=user i],input[name*=login i],input[id*=user i],input[type=text]');
              function setVal(el,v){ if(!el) return;
                var d=Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype,'value');
                if(d&&d.set) d.set.call(el,v); else el.value=v;
                el.dispatchEvent(new Event('input',{bubbles:true}));
                el.dispatchEvent(new Event('change',{bubbles:true})); }
              setVal(user, ${'$'}USER);
              setVal(pw, ${'$'}PASS);
              var btn=form.querySelector('button[type=submit],input[type=submit],button:not([type=button])');
              if(btn){ btn.click(); return 'clicked'; }
              if(pw.form){ pw.form.submit(); return 'submitted'; }
              return 'no-btn';
            })();
        """.trimIndent()
            .replace("\$USER", JSONObject.quote(creds.first))
            .replace("\$PASS", JSONObject.quote(creds.second))
        webView.evaluateJavascript(js) { result ->
            if (result == null || result.contains("no-")) {
                autoLoginPending = false
                addNote("الدخول التلقائي ملقاش نموذج الدخول — سجّل يدوي")
                if (!silent) setStatus("سجّل دخولك في صفحة البوابة اللي قدامك")
            }
        }
        return true
    }

    /** Where to go after a successful auto re-login. */
    private fun intendedUrlAfterLogin(): String = when {
        isJobMode() -> jobSteps.getOrNull(stepIndex)?.url ?: ERP_CHECKIN_URL
        mode == "salary_sync" -> ERP_SALARY_URL
        else -> ERP_CHECKIN_URL
    }

    private fun loadCurrentStep() {
        if (stepIndex >= jobSteps.size) return
        stepRunning = false
        setStatus("بنفتح صفحة البوابة…")
        webView.loadUrl(jobSteps[stepIndex].url)
    }

    /** Record one step result and advance / finish. `result` is the JS
     *  result object (or a synthesized one on navigation/timeout). */
    private fun onStepResult(result: JSONObject) {
        if (jobFinished) return
        stepTimeout?.let { main.removeCallbacks(it) }
        stepRunning = false
        val step = jobSteps.getOrNull(stepIndex) ?: return
        jobResults.put(JSONObject()
            .put("action", step.action)
            .put("kind", step.kind)
            .put("result", result))
        val error = result.optString("error", "")
        // Login bounce before anything was clicked: stay open so Ahmed
        // can sign in, then «تنفيذ» resumes this same step. Nothing has
        // been submitted, so resuming is safe. After a click, never.
        if (error == "LOGIN_PAGE" && !applyClicked && !cancelClicked) {
            // Session expired before any click: nothing submitted.
            // With saved credentials, re-login silently and retry
            // this same confirmed step ONCE; manual login otherwise.
            jobResults.remove(jobResults.length() - 1)
            waitingLogin = true
            if (!submitRetriedAfterLogin && CredStore.load(this) != null) {
                submitRetriedAfterLogin = true
                autoLoginTried = false
                addNote("الجلسة انتهت قبل أي تقديم — دخول تلقائي وإعادة المحاولة مرة واحدة")
                if ((webView.url ?: "").contains("/login")) {
                    if (tryAutoLogin()) return
                } else {
                    webView.loadUrl(ERP_LOGIN_URL)
                    return
                }
            }
            if (silent) {
                // No saved credentials (or retry already used):
                // keep the LOGIN_PAGE result for Rust, close unseen.
                jobResults.put(JSONObject()
                    .put("action", step.action)
                    .put("kind", step.kind)
                    .put("result", result))
                finishJob(null)
                return
            }
            setStatus("جلسة البوابة انتهت — سجّل دخولك في صفحة البوابة اللي قدامك، وبعدين دوس «▶ تنفيذ»")
            addNote("دي كانت صفحة الدخول — مفيش حاجة اتقدمت")
            return
        }
        stepIndex++
        // Submit/cancel that provably did not click: no verify step needed.
        if (step.action == "submit" && !result.optBoolean("submitted", applyClicked)) {
            finishJob(null)
            return
        }
        if (step.action == "cancel" && !result.optBoolean("clicked", cancelClicked)) {
            finishJob(null)
            return
        }
        if (stepIndex >= jobSteps.size) {
            finishJob(null)
            return
        }
        val next = jobSteps[stepIndex]
        val current = webView.url ?: ""
        if (current.contains(next.path)) {
            // Already on the verify page (portal redirected there):
            // reload so the list is fresh, onPageFinished runs the step.
            webView.reload()
        } else {
            loadCurrentStep()
        }
    }

    private fun onStepTimeout() {
        if (jobFinished || !stepRunning) return
        val step = jobSteps.getOrNull(stepIndex) ?: return
        addNote("⚠️ خطوة ${step.action} عدّت المهلة")
        val result = JSONObject()
            .put("ok", false)
            .put("error", "TIMEOUT")
            .put("url", webView.url ?: "")
        when (step.action) {
            // Unknown outcome if Apply was clicked: Rust shows that
            // honestly and never auto-retries; the mylist step still
            // runs as the read-back verification.
            "submit" -> result.put("submitted", applyClicked)
            "cancel" -> result.put("clicked", cancelClicked)
        }
        onStepResult(result)
    }

    private fun finishJob(message: String?) {
        if (jobFinished) return
        jobFinished = true
        stepTimeout?.let { main.removeCallbacks(it) }
        BridgeFiles.writeJson(this, "request_result.json", JSONObject()
            .put("ts", BridgeFiles.nowStamp())
            .put("jobId", jobId)
            .put("action", jobAction)
            .put("applyClicked", applyClicked)
            .put("cancelClicked", cancelClicked)
            .put("results", jobResults))
        BridgeFiles.writeJson(this, "portal_progress.json", JSONObject()
            .put("ts", BridgeFiles.nowStamp()).put("running", false)
            .put("notes", JSONArray(notes.takeLast(30))))
        if (!silent) {
            if (message != null) {
                setStatus(message)
                Toast.makeText(this, message, Toast.LENGTH_LONG).show()
            } else {
                Toast.makeText(this, "خلصنا من البوابة ✓ — بنرجع لبصمتي", Toast.LENGTH_SHORT).show()
            }
        }
        finish()
        if (silent) overridePendingTransition(0, 0)
    }

    private fun setStatus(s: String) {
        main.post { statusView.text = s }
    }

    private fun addNote(s: String) {
        main.post {
            notes.add(s)
            detailsView.text = (notes + listOf(snapshotSummary())).joinToString("\n")
            BridgeFiles.writeJson(this, "portal_progress.json", JSONObject()
                .put("ts", BridgeFiles.nowStamp()).put("running", running)
                .put("notes", JSONArray(notes.takeLast(30))))
        }
    }

    private fun snapshotSummary(): String {
        if (snapshotJson.isBlank()) return ""
        return try {
            val o = JSONObject(snapshotJson)
            "🔍 تشخيص: ${o.optString("url")} • نص ظاهر ${o.optInt("textLength")} حرف • " +
                "تواريخ ${o.optInt("asciiDt")} • IN/OUT ${o.optInt("inOut")} (شامل المخفي ${o.optInt("inOutAll")}) • " +
                "نموذج دخول: ${if (o.optBoolean("hasLoginForm")) "أيوه" else "لأ"} • عرض الصفحة ${o.optInt("innerWidth")}"
        } catch (_: Exception) { "" }
    }

    /** Visible domain bar (critique 17): the password is typed into
     *  this WebView, so the real host + lock must always be on
     *  screen, and anything that is not the ERP origin is flagged. */
    private fun updateDomainBar(url: String?) {
        main.post {
            if (!::domainView.isInitialized) return@post
            when {
                isErpUrl(url) -> {
                    domainView.text = "🔒 $ERP_HOST"
                    domainView.setBackgroundColor(Color.rgb(20, 64, 38))
                    domainView.contentDescription =
                        "اتصال آمن ببوابة الجامعة $ERP_HOST"
                }
                hostOf(url).isNotBlank() -> {
                    domainView.text = "⚠️ ${hostOf(url)} — دي مش بوابة الجامعة"
                    domainView.setBackgroundColor(Color.rgb(122, 26, 26))
                    domainView.contentDescription =
                        "تحذير: الصفحة دي مش بوابة الجامعة"
                }
                else -> {
                    domainView.text = "🔒 $ERP_HOST"
                    domainView.setBackgroundColor(Color.rgb(20, 64, 38))
                    domainView.contentDescription = "بوابة الجامعة $ERP_HOST"
                }
            }
        }
    }

    /** BasmetyBridge is exposed to page JS, so a result is accepted
     *  only while the current page origin is erp.hu.edu.eg — a page
     *  that somehow got loaded from elsewhere cannot inject fake
     *  sync/salary/request results (critique 17). */
    private fun bridgeGuard(): Boolean {
        if (isErpUrl(currentPortalUrl)) return true
        if (!bridgeRejectNoted) {
            bridgeRejectNoted = true
            addNote("⚠️ اترفضت نتيجة جت من صفحة مش بوابة الجامعة ($ERP_HOST)")
        }
        return false
    }

    /** Navigation confinement (critique 17): only https://erp.hu.edu.eg
     *  loads inside the portal WebView. A user-tapped https link to
     *  another host (outside a request job) opens in the browser
     *  instead; script/redirect attempts and non-https schemes are
     *  blocked outright. Returns true when navigation is handled. */
    private fun confineNavigation(url: String?, hasGesture: Boolean): Boolean {
        if (url.isNullOrBlank()) return true
        if (url == "about:blank") return false
        if (isErpUrl(url)) {
            currentPortalUrl = url
            updateDomainBar(url)
            return false
        }
        addNote("⚠️ اتمنع تنقّل لبرّه البوابة: ${hostOf(url).ifBlank { url.take(60) }}")
        if (hasGesture && isHttpsUrl(url) && !isJobMode()) {
            try {
                val i = Intent(Intent.ACTION_VIEW, Uri.parse(url))
                i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                startActivity(i)
                setStatus("الرابط ده برّه بوابة الجامعة فاتفتح في المتصفح — البوابة لسه هنا زي ما هي")
            } catch (_: Exception) {
                setStatus("اتمنع فتح صفحة برّه بوابة الجامعة جوه التطبيق")
            }
        } else {
            setStatus("اتمنع فتح صفحة برّه بوابة الجامعة جوه التطبيق")
        }
        return true
    }

    inner class JsBridge {
        @JavascriptInterface
        fun progress(page: Int, found: Int) {
            if (!bridgeGuard()) return
            addNote("صفحة $page: لقينا $found بصمة جديدة")
        }
        @JavascriptInterface
        fun note(msg: String) {
            if (!bridgeGuard()) return
            addNote(msg)
        }
        @JavascriptInterface
        fun snapshot(json: String) {
            if (!bridgeGuard()) return
            snapshotJson = json
            BridgeFiles.write(this@PortalActivity, "portal_snapshot.json", json)
            addNote("اتلقط تشخيص الصفحة")
        }
        @JavascriptInterface
        fun done(json: String) {
            if (!bridgeGuard()) return
            main.post { handleDone(json) }
        }
        @JavascriptInterface
        fun requestDone(json: String) {
            if (!bridgeGuard()) return
            main.post {
                try {
                    val wrapper = JSONObject(json)
                    val result = wrapper.optJSONObject("result") ?: JSONObject()
                    // Ignore a late report from a step already advanced
                    // past (navigation synthesized its result first).
                    val step = jobSteps.getOrNull(stepIndex)
                    if (step != null &&
                        (wrapper.optString("action") != step.action ||
                         wrapper.optString("kind") != step.kind)) {
                        return@post
                    }
                    onStepResult(result)
                } catch (_: Exception) {
                    onStepResult(JSONObject().put("ok", false).put("error", "PARSE"))
                }
            }
        }
        @JavascriptInterface
        fun salaryDone(json: String) {
            if (!bridgeGuard()) return
            main.post { handleSalaryDone(json) }
        }
        @JavascriptInterface
        fun requestEvent(name: String) {
            if (!bridgeGuard()) return
            main.post {
                when (name) {
                    "apply_clicked" -> {
                        applyClicked = true
                        clickedAt = System.currentTimeMillis()
                        addNote("اتداس Apply مرة واحدة — بنتحقق من القائمة")
                    }
                    "cancel_clicked", "cancel_confirm_clicked" -> {
                        cancelClicked = true
                        clickedAt = System.currentTimeMillis()
                        addNote("اتداس إلغاء — بنتحقق من القائمة")
                    }
                }
            }
        }
    }

    /** Silent sync abort (login page / load failure): write the
     *  honest error result Rust expects for this mode, then close
     *  unseen. Rust records last_sync_error; old data preserved;
     *  last-full-sync never stamps on an abort. */
    private fun silentAbort(error: String) {
        if (silentDone) return
        silentDone = true
        when {
            isJobMode() -> {
                if (!jobFinished) {
                    val step = jobSteps.getOrNull(stepIndex)
                    if (step != null) {
                        jobResults.put(JSONObject()
                            .put("action", step.action)
                            .put("kind", step.kind)
                            .put("result", JSONObject()
                                .put("ok", false).put("error", error)
                                .put("url", webView.url ?: "")))
                    }
                    finishJob(null)
                }
            }
            mode == "salary_sync" -> {
                BridgeFiles.writeJson(this, "salary_result.json", JSONObject()
                    .put("ts", BridgeFiles.nowStamp())
                    .put("payload", JSONObject().put("error", error).toString()))
                finish()
            }
            else -> {
                BridgeFiles.writeJson(this, "portal_result.json", JSONObject()
                    .put("ts", BridgeFiles.nowStamp()).put("mode", mode)
                    .put("payload", JSONObject()
                        .put("events", JSONArray()).put("pages", 0)
                        .put("error", if (error == "LOGIN_PAGE") "login" else error)
                        .toString()))
                finish()
            }
        }
        overridePendingTransition(0, 0)
    }

    private fun handleDone(json: String) {
        running = false
        if (!isErpUrl(webView.url ?: currentPortalUrl)) {
            addNote("⚠️ اترفضت نتيجة قراءة من صفحة مش بوابة الجامعة")
            setStatus("اترفضت نتيجة من صفحة مش بوابة الجامعة — ارجع للبوابة وجرّب تاني")
            return
        }
        var eventCount = 0
        var error: String? = null
        try {
            val o = JSONObject(json)
            eventCount = o.optJSONArray("events")?.length() ?: 0
            error = o.optString("error").ifBlank { null }
        } catch (_: Exception) {
            error = "parse"
        }
        BridgeFiles.writeJson(this, "portal_result.json", JSONObject()
            .put("ts", BridgeFiles.nowStamp()).put("mode", mode).put("payload", json))
        BridgeFiles.writeJson(this, "portal_progress.json", JSONObject()
            .put("ts", BridgeFiles.nowStamp()).put("running", false)
            .put("notes", JSONArray(notes.takeLast(30))))
        when {
            eventCount > 0 -> {
                if (!silent) Toast.makeText(this, "اتقرت $eventCount بصمة ✓ — بنرجع لبصمتي", Toast.LENGTH_SHORT).show()
                silentDone = true
                finish()
                if (silent) overridePendingTransition(0, 0)
            }
            silent -> {
                // Login / zero events: portal_result already written
                // above, Rust records the honest error; close unseen.
                silentDone = true
                finish()
                overridePendingTransition(0, 0)
            }
            error == "login" -> {
                setStatus("جلسة البوابة انتهت — سجّل دخولك في صفحة البوابة اللي قدامك، وبعدين دوس «ابدأ القراءة»")
                addNote("دي كانت صفحة الدخول — مفيش بصمات اتقرت")
            }
            else -> {
                setStatus("القراءة خلصت من غير بصمات — شوف «التفاصيل» أو دوس «تشخيص»، واتأكد إنك على صفحة البصمات")
                detailsScroll.visibility = View.VISIBLE
                detailsView.visibility = View.VISIBLE
                addNote("صفر بصمات — التشخيص محفوظ وهيظهر في سجل المزامنة")
            }
        }
    }

    private fun handleSalaryDone(json: String) {
        salaryRunning = false
        if (!isErpUrl(webView.url ?: currentPortalUrl)) {
            addNote("⚠️ اترفضت نتيجة مرتب من صفحة مش بوابة الجامعة")
            setStatus("اترفضت نتيجة من صفحة مش بوابة الجامعة — ارجع للبوابة وجرّب تاني")
            return
        }
        var error: String? = null
        var tables = 0
        try {
            val o = JSONObject(json)
            error = o.optString("error").ifBlank { null }
            tables = o.optJSONArray("tables")?.length() ?: 0
        } catch (_: Exception) {
            error = "parse"
        }
        BridgeFiles.writeJson(this, "salary_result.json", JSONObject()
            .put("ts", BridgeFiles.nowStamp()).put("payload", json))
        when {
            silent -> {
                silentDone = true
                finish()
                overridePendingTransition(0, 0)
            }
            error == "LOGIN_PAGE" -> {
                setStatus("جلسة البوابة انتهت — سجّل دخولك في صفحة البوابة اللي قدامك، وبعدين دوس «▶ قراءة المرتب»")
                addNote("دي كانت صفحة الدخول — مفيش مرتب اتقرا")
            }
            error != null -> {
                setStatus("قراءة المرتب وقفت ($error) — شوف التفاصيل أو جرّب تاني")
                detailsScroll.visibility = View.VISIBLE
                detailsView.visibility = View.VISIBLE
            }
            else -> {
                Toast.makeText(this, "اتقرت صفحة المرتب ($tables جدول) ✓ — بنرجع لبصمتي", Toast.LENGTH_SHORT).show()
                finish()
            }
        }
    }

    private fun runSalary() {
        if (salaryRunning) return
        if (!isErpUrl(webView.url ?: currentPortalUrl)) {
            setStatus("⚠️ دي مش بوابة الجامعة — ارجع للبوابة الأول")
            return
        }
        if (salaryScript.isBlank()) {
            setStatus("⚠️ ملف قراءة المرتب مش موجود في التطبيق — حدّث التطبيق")
            return
        }
        salaryRunning = true
        notes.clear()
        addNote("بدأنا قراءة قسيمة المرتب من الصفحة اللي انت شايفها…")
        setStatus("بنقرا قسيمة المرتب من الصفحة…")
        webView.evaluateJavascript(
            salaryScript + "\nBasmetySalaryBridge.run();", null)
        // Safety net: if JS never reports (page navigated), say so.
        main.postDelayed({
            if (salaryRunning) {
                salaryRunning = false
                if (silent && !silentDone) {
                    silentDone = true
                    BridgeFiles.writeJson(this, "salary_result.json", JSONObject()
                        .put("ts", BridgeFiles.nowStamp())
                        .put("payload", JSONObject().put("error", "TIMEOUT").toString()))
                    finish()
                    overridePendingTransition(0, 0)
                } else {
                    setStatus("قراءة المرتب أخدت وقت طويل — دوس «▶ قراءة المرتب» تاني")
                }
            }
        }, 20_000)
    }

    private fun runExtraction() {
        if (running) return
        if (!isErpUrl(webView.url ?: currentPortalUrl)) {
            setStatus("⚠️ دي مش بوابة الجامعة — ارجع للبوابة الأول")
            return
        }
        if (extractScript.isBlank()) {
            setStatus("⚠️ ملف القراءة مش موجود في التطبيق — حدّث التطبيق")
            return
        }
        running = true
        notes.clear()
        addNote("بدأنا القراءة من الصفحة اللي انت شايفها…")
        setStatus("بنقرا البصمات من الصفحة…")
        webView.evaluateJavascript(extractScript, null)
    }

    private fun runSnapshot() {
        if (extractScript.isBlank()) return
        if (!isErpUrl(webView.url ?: currentPortalUrl)) return
        detailsView.visibility = View.VISIBLE
        webView.evaluateJavascript("window.__basmetyMode='snapshot';\n" + extractScript, null)
    }

    private fun resetSession() {
        if (running) return
        ShellBridge.clearSession(this)
        try {
            webView.stopLoading()
            webView.clearCache(true)
            webView.clearHistory()
        } catch (_: Exception) { }
        onCheckinPage = false
        autoTried = false
        autoLoginTried = false
        autoLoginPending = false
        salaryAutoTried = false
        salaryRunning = false
        wantExtract = false
        notes.clear()
        snapshotJson = ""
        addNote("اتمسحت جلسة البوابة — سجّل دخولك من جديد")
        setStatus("جلسة جديدة: سجّل دخولك في البوابة — لو بياناتك محفوظة في الإعدادات هندخل لوحدنا.")
        webView.loadUrl(ERP_CHECKIN_URL)
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        activeInstances.incrementAndGet()
        // Portal shows the ERP password field + salary/attendance:
        // always FLAG_SECURE (no screenshots, blank Recents thumb),
        // independent of the salary-tab set_secure command (16).
        window.setFlags(
            WindowManager.LayoutParams.FLAG_SECURE,
            WindowManager.LayoutParams.FLAG_SECURE
        )
        mode = intent?.getStringExtra("mode") ?: "sync"
        silent = intent?.getBooleanExtra("silent", false) == true
        if (silent) {
            // Fully invisible + non-interactive: the WebView still
            // loads/renders at full size (extraction unchanged),
            // touches and focus stay with the main app underneath.
            val lp = window.attributes
            lp.alpha = 0f
            lp.dimAmount = 0f
            window.attributes = lp
            // v2.8.6: no black surface at all — transparent window
            // background, dim flag cleared (Ahmed: screen went almost
            // black during sync).
            window.setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
            window.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
            window.addFlags(
                WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or
                    WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
            )
            overridePendingTransition(0, 0)
            // Watchdog: a silent sync must never hang invisibly.
            // Attendance/salary get an honest error result; a
            // requests job finishes with whatever steps completed
            // (Rust treats it as partial, old data preserved).
            main.postDelayed({
                if (!silentDone && !isFinishing) {
                    silentDone = true
                    when {
                        isJobMode() && !jobFinished -> finishJob(null)
                        mode == "salary_sync" -> {
                            BridgeFiles.writeJson(this, "salary_result.json", JSONObject()
                                .put("ts", BridgeFiles.nowStamp())
                                .put("payload", JSONObject().put("error", "TIMEOUT").toString()))
                            finish()
                        }
                        else -> {
                            BridgeFiles.writeJson(this, "portal_result.json", JSONObject()
                                .put("ts", BridgeFiles.nowStamp()).put("mode", mode)
                                .put("payload", JSONObject()
                                    .put("events", JSONArray()).put("pages", 0)
                                    .put("error", "مهلة المزامنة خلصت من غير نتيجة").toString()))
                            finish()
                        }
                    }
                    overridePendingTransition(0, 0)
                }
            }, 90_000)
        }
        if (!silent) {
            window.setBackgroundDrawable(ColorDrawable(Color.rgb(246, 244, 255)))
            window.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
        }
        setupJob()
        val requestedUrl = if (isJobMode()) jobSteps[0].url
            else intent?.getStringExtra("url")
                ?: when (mode) {
                    "login" -> ERP_LOGIN_URL
                    "salary_sync" -> ERP_SALARY_URL
                    else -> ERP_CHECKIN_URL
                }
        // Even a Rust-supplied start URL must be the ERP origin.
        val startUrl = if (isErpUrl(requestedUrl)) requestedUrl else ERP_CHECKIN_URL
        currentPortalUrl = startUrl

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.rgb(246, 244, 255))
        }
        domainView = TextView(this).apply {
            text = "🔒 $ERP_HOST"
            textSize = 14f
            setTypeface(null, android.graphics.Typeface.BOLD)
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.rgb(20, 64, 38))
            setPadding(28, 14, 28, 14)
            gravity = Gravity.CENTER
            textDirection = View.TEXT_DIRECTION_LTR
            contentDescription = "بوابة الجامعة $ERP_HOST"
        }
        root.addView(domainView, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
        val frame = FrameLayout(this)
        webView = WebView(this).apply {
            setBackgroundColor(Color.WHITE)
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            settings.userAgentString = BROWSER_UA
            settings.loadWithOverviewMode = true
            settings.useWideViewPort = true
            settings.setBuiltInZoomControls(true)
            settings.setDisplayZoomControls(false)
            // Critique 17: no mixed content, no file/content access,
            // no JS-opened windows, Safe Browsing on, and third-party
            // cookies OFF (the first-party ERP session cookie still
            // persists, which is all the portal needs).
            settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            settings.safeBrowsingEnabled = true
            settings.allowFileAccess = false
            settings.allowContentAccess = false
            settings.setSupportMultipleWindows(false)
            settings.javaScriptCanOpenWindowsAutomatically = false
            val cm = CookieManager.getInstance()
            cm.setAcceptCookie(true)
            cm.setAcceptThirdPartyCookies(this, false)
            addJavascriptInterface(JsBridge(), "BasmetyBridge")
            webChromeClient = object : WebChromeClient() {
                override fun onProgressChanged(view: WebView?, newProgress: Int) {
                    super.onProgressChanged(view, newProgress)
                    if (!silent && !loadingDone && ::loadingBar.isInitialized) {
                        loadingBar.progress = newProgress
                    }
                }
                override fun onJsConfirm(
                    view: WebView?, url: String?, message: String?, result: JsResult?
                ): Boolean {
                    if (applyClicked || cancelClicked) result?.confirm()
                    else result?.cancel()
                    return true
                }
                override fun onJsAlert(
                    view: WebView?, url: String?, message: String?, result: JsResult?
                ): Boolean {
                    if (message != null) addNote("رسالة من البوابة: $message")
                    result?.confirm()
                    return true
                }
            }
            webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(
                    view: WebView?, request: WebResourceRequest?
                ): Boolean = confineNavigation(
                    request?.url?.toString(), request?.hasGesture() == true)

                @Deprecated("Deprecated in Java")
                override fun shouldOverrideUrlLoading(view: WebView?, url: String?): Boolean =
                    confineNavigation(url, false)

                override fun onPageStarted(view: WebView?, url: String?, favicon: android.graphics.Bitmap?) {
                    super.onPageStarted(view, url, favicon)
                    loadFailed = false
                    // Server redirects / POST navigations can bypass
                    // shouldOverrideUrlLoading, so re-check here: a
                    // non-ERP page is stopped, flagged in the domain
                    // bar, and its bridge results are rejected.
                    if (!url.isNullOrBlank() && url != "about:blank") {
                        currentPortalUrl = url
                        updateDomainBar(url)
                        if (!isErpUrl(url)) {
                            view?.stopLoading()
                            addNote("⚠️ اتوقّف تحميل صفحة برّه البوابة: ${hostOf(url)}")
                            setStatus("⚠️ دي مش بوابة الجامعة — دوس «↻» للرجوع للبوابة أو «🏠 رجوع»")
                            return
                        }
                        bridgeRejectNoted = false
                    }
                    if (!running) setStatus("جاري تحميل صفحة البوابة…")
                }

                override fun onReceivedError(view: WebView?, request: WebResourceRequest?, error: WebResourceError?) {
                    super.onReceivedError(view, request, error)
                    if (request?.isForMainFrame == true) {
                        loadFailed = true
                        if (!silent && ::loadingOverlay.isInitialized) {
                            loadingDone = true
                            loadingOverlay.visibility = View.GONE
                        }
                        val desc = error?.description?.toString() ?: "خطأ غير معروف"
                        addNote("⚠️ فشل تحميل الصفحة: $desc — ${request.url}")
                        setStatus("⚠️ فشل تحميل صفحة البوابة — اتأكد من النت ودوس «↻»")
                    }
                }

                override fun doUpdateVisitedHistory(view: WebView?, url: String?, isReload: Boolean) {
                    super.doUpdateVisitedHistory(view, url, isReload)
                    if (!url.isNullOrBlank() && url != "about:blank") {
                        currentPortalUrl = url
                        updateDomainBar(url)
                    }
                    if (isErpUrl(url)) {
                        view?.evaluateJavascript(FORCE_DESKTOP_VIEWPORT_JS, null)
                    }
                }

                override fun onPageFinished(view: WebView?, url: String?) {
                    super.onPageFinished(view, url)
                    if (!silent && !loadingDone) {
                        loadingDone = true
                        if (::loadingOverlay.isInitialized) loadingOverlay.visibility = View.GONE
                    }
                    try { CookieManager.getInstance().flush() } catch (_: Exception) { }
                    val u = url ?: return
                    if (u != "about:blank") {
                        currentPortalUrl = u
                        updateDomainBar(u)
                    }
                    // Never inject scripts, run job steps, or trust a
                    // session hint from a non-ERP page (critique 17).
                    if (!isErpUrl(u)) {
                        onCheckinPage = false
                        if (u != "about:blank") {
                            setStatus("⚠️ دي مش بوابة الجامعة — دوس «↻» للرجوع للبوابة أو «🏠 رجوع»")
                        }
                        return
                    }
                    view?.evaluateJavascript(FORCE_DESKTOP_VIEWPORT_JS, null)
                    if (u.contains("/login")) {
                        BridgeFiles.writeJson(this@PortalActivity, "session.json", JSONObject()
                            .put("hint", "login").put("url", u).put("ts", BridgeFiles.nowStamp()))
                    } else if (u.contains("erp.hu.edu.eg")) {
                        BridgeFiles.writeJson(this@PortalActivity, "session.json", JSONObject()
                            .put("hint", "alive").put("url", u).put("ts", BridgeFiles.nowStamp()))
                    }
                    if (loadFailed) {
                        onCheckinPage = false
                        if (silent && !silentDone) {
                            silentAbort("LOAD_FAILED")
                        } else if (isJobMode() && !jobFinished) {
                            setStatus("⚠️ فشل تحميل صفحة البوابة — اتأكد من النت ودوس «▶ تنفيذ»")
                        }
                        return
                    }
                    // v2.8.2 auto re-login on any login landing
                    // (silent sync included), one attempt per expiry.
                    if (u.contains("/login") && !(applyClicked || cancelClicked)) {
                        if (autoLoginPending) {
                            // Back on login after our submit: wrong
                            // credentials / captcha / OTP — honest
                            // manual fallback below, no loop.
                            autoLoginPending = false
                            addNote("الدخول التلقائي منجحش — ممكن كلمة السر اتغيرت أو البوابة طالبة تأكيد إضافي")
                        } else if (tryAutoLogin()) {
                            return
                        }
                    } else if (autoLoginPending && !u.contains("/login")) {
                        autoLoginPending = false
                        autoLoginTried = false
                        waitingLogin = false
                        addNote("الدخول التلقائي نجح ✓")
                        val intended = intendedUrlAfterLogin()
                        if (!u.contains(intended.substringAfter("erp.hu.edu.eg"))) {
                            webView.loadUrl(intended)
                            return
                        }
                    }
                    if (isJobMode() && !jobFinished) {
                        if (u.contains("/login")) {
                            if (applyClicked || cancelClicked) {
                                // Session died after the click: outcome
                                // unknown, never retry from here.
                                onStepResult(JSONObject()
                                    .put("ok", false).put("error", "LOGIN_AFTER_CLICK")
                                    .put("submitted", applyClicked)
                                    .put("clicked", cancelClicked)
                                    .put("url", u))
                            } else if (silent) {
                                silentAbort("LOGIN_PAGE")
                            } else {
                                waitingLogin = true
                                stepRunning = false
                                setStatus("جلسة البوابة انتهت — سجّل دخولك في صفحة البوابة اللي قدامك، وبعدين دوس «▶ تنفيذ»")
                            }
                            return
                        }
                        val step = jobSteps.getOrNull(stepIndex) ?: return
                        // Full-page navigation after Apply/cancel kills
                        // the JS context before it can report: synthesize
                        // the step result and move to verification.
                        if (stepRunning && clickedAt > 0 &&
                            System.currentTimeMillis() - clickedAt > 700 &&
                            (step.action == "submit" || step.action == "cancel")) {
                            onStepResult(JSONObject()
                                .put("ok", true)
                                .put("stage", if (step.action == "submit") "submitted" else "cancelled")
                                .put("submitted", applyClicked)
                                .put("clicked", cancelClicked)
                                .put("outcome", "navigated")
                                .put("url", u))
                            return
                        }
                        if (!stepRunning && u.contains(step.path)) {
                            runCurrentStep()
                            return
                        }
                        if (!stepRunning) {
                            setStatus("تمام، انت جوه البوابة ✓ — دوس «▶ تنفيذ» عشان نكمل")
                        }
                        return
                    }
                    if (mode == "salary_sync") {
                        when {
                            silent && u.contains("/login") -> silentAbort("LOGIN_PAGE")
                            u.contains("/login") -> setStatus(
                                "سجّل دخولك في صفحة البوابة — أو احفظ بياناتك من إعدادات بصمتي وهندخل لوحدنا بعد كده. وبعدين دوس «▶ قراءة المرتب»")
                            u.contains("salary_slip") && !salaryRunning && !salaryAutoTried -> {
                                salaryAutoTried = true
                                runSalary()
                            }
                            u.contains("salary_slip") -> setStatus(
                                "وصلنا لصفحة المرتب ✓ — دوس «▶ قراءة المرتب» لو عايز تقرا تاني.")
                            else -> setStatus(
                                "تمام، انت جوه البوابة ✓ — دوس «▶ قراءة المرتب» وهنروح لصفحة المرتب ونقراها.")
                        }
                        return
                    }
                    val isCheckin = u.contains("check_in_out")
                    onCheckinPage = isCheckin
                    if (isCheckin && !running && (wantExtract || !autoTried)) {
                        autoTried = true
                        wantExtract = false
                        runExtraction()
                        return
                    }
                    if (running) return
                    if (silent && u.contains("/login")) {
                        silentAbort("login")
                        return
                    }
                    setStatus(when {
                        u.contains("/login") ->
                            "سجّل دخولك في صفحة البوابة — أو احفظ بياناتك من إعدادات بصمتي وهندخل لوحدنا بعد كده."
                        isCheckin -> "وصلنا لصفحة البصمات ✓ — دوس «ابدأ القراءة» لو عايز تقرا تاني."
                        else -> "تمام، انت جوه البوابة ✓ — دوس «ابدأ القراءة» وهنروح لصفحة البصمات ونقراها."
                    })
                }
            }
        }
        frame.addView(webView, FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        // v2.8.6 branded loading screen instead of the near-black
        // blank WebView (Ahmed complaint). Silent sync never shows it.
        loadingOverlay = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setPadding(72, 72, 72, 72)
            background = GradientDrawable(
                GradientDrawable.Orientation.TOP_BOTTOM,
                intArrayOf(Color.rgb(246, 244, 255), Color.rgb(226, 232, 255))
            )
            visibility = if (silent) View.GONE else View.VISIBLE
            addView(TextView(this@PortalActivity).apply {
                text = "بصمتي"
                textSize = 40f
                setTypeface(null, android.graphics.Typeface.BOLD)
                setTextColor(Color.rgb(36, 27, 77))
                gravity = Gravity.CENTER
            })
            addView(TextView(this@PortalActivity).apply {
                text = "جاري الاتصال ببوابة الجامعة…"
                textSize = 17f
                setTextColor(Color.rgb(74, 66, 112))
                gravity = Gravity.CENTER
                setPadding(0, 24, 0, 36)
            })
            loadingBar = ProgressBar(
                this@PortalActivity, null, android.R.attr.progressBarStyleHorizontal
            ).apply { max = 100; progress = 5 }
            addView(loadingBar, LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
            addView(TextView(this@PortalActivity).apply {
                text = "بوابة الموظف — جامعة هليوبوليس"
                textSize = 13f
                setTextColor(Color.rgb(120, 112, 150))
                gravity = Gravity.CENTER
                setPadding(0, 28, 0, 0)
            })
        }
        frame.addView(loadingOverlay, FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT))
        root.addView(frame, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        statusView = TextView(this).apply {
            text = when {
                isJobMode() -> "بيحمّل بوابة الموظف… لو طلبت دخول سجّل دخولك فيها، وبعدين دوس «▶ تنفيذ»."
                mode == "salary_sync" -> "بيحمّل صفحة المرتب… لو طلبت دخول سجّل دخولك فيها، وبعدين هنقرا القسيمة على طول."
                else -> "بيحمّل بوابة الموظف… لو طلبت دخول سجّل دخولك فيها، وبعدين هنقرا صفحة البصمات على طول."
            }
            textSize = 13f
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.argb(220, 33, 16, 74))
            setPadding(28, 16, 28, 16)
            maxLines = 3
        }
        // Index 1: between the domain bar and the WebView frame.
        root.addView(statusView, 1, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        detailsView = TextView(this).apply {
            textSize = 12f
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.argb(235, 20, 10, 48))
            setPadding(28, 20, 28, 20)
            visibility = View.GONE
        }
        detailsScroll = ScrollView(this).apply {
            addView(detailsView)
            visibility = View.GONE
        }
        // details panel toggles with its button (below); keep refs in sync
        frame.addView(detailsScroll, FrameLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, 700, Gravity.BOTTOM).apply { bottomMargin = 16 })

        fun chip(label: String, onClick: () -> Unit): Button = Button(this).apply {
            text = label
            textSize = 12f
            setOnClickListener { onClick() }
        }
        val bar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER
            setBackgroundColor(Color.argb(235, 21, 7, 36))
            setPadding(8, 8, 8, 8)
            addView(chip("↻") {
                // Reload only the portal; from a blocked foreign page
                // this chip is the way back to the ERP origin.
                if (isErpUrl(webView.url)) webView.reload()
                else webView.loadUrl(ERP_CHECKIN_URL)
            })
            if (isJobMode()) {
                addView(chip("▶ تنفيذ") {
                    if (!jobFinished && !stepRunning) {
                        val step = jobSteps.getOrNull(stepIndex)
                        val current = webView.url ?: ""
                        if (step != null && current.contains(step.path) &&
                            !current.contains("/login")) {
                            runCurrentStep()
                        } else {
                            loadCurrentStep()
                        }
                    }
                })
            } else if (mode == "salary_sync") {
                addView(chip("▶ قراءة المرتب") {
                    val current = webView.url ?: ""
                    if (current.contains("salary_slip") && !current.contains("/login")) {
                        runSalary()
                    } else {
                        salaryAutoTried = false
                        setStatus("بنروح لصفحة المرتب…")
                        webView.loadUrl(ERP_SALARY_URL)
                    }
                })
            } else {
                addView(chip("📖 ابدأ القراءة") {
                    if (onCheckinPage) runExtraction()
                    else {
                        wantExtract = true
                        setStatus("بنروح لصفحة البصمات…")
                        webView.loadUrl(ERP_CHECKIN_URL)
                    }
                })
            }
            addView(chip("🔍 تشخيص") {
                detailsScroll.visibility = View.VISIBLE
                detailsView.visibility = View.VISIBLE
                runSnapshot()
            })
            addView(chip("📋 التفاصيل") {
                val show = detailsScroll.visibility != View.VISIBLE
                detailsScroll.visibility = if (show) View.VISIBLE else View.GONE
                detailsView.visibility = if (show) View.VISIBLE else View.GONE
            })
            addView(chip("🔄 جلسة") {
                AlertDialog.Builder(this@PortalActivity)
                    .setTitle("جلسة جديدة؟")
                    .setMessage("هتسجّل خروج من البوابة جوه التطبيق وهتحتاج تسجّل دخول من جديد — متأكد؟")
                    .setPositiveButton("أيوه، جلسة جديدة") { _, _ -> resetSession() }
                    .setNegativeButton("لأ، خليها", null)
                    .show()
            })
            addView(chip("🏠 رجوع") { finish() })
        }
        root.addView(bar, LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))

        setContentView(root)
        updateDomainBar(startUrl)
        webView.loadUrl(startUrl)
    }

    override fun onPause() {
        super.onPause()
        try { CookieManager.getInstance().flush() } catch (_: Exception) { }
    }

    override fun onDestroy() {
        activeInstances.decrementAndGet()
        if (isJobMode() && !jobFinished) {
            // Ahmed left mid-job. If Apply/cancel was already clicked
            // the outcome is unknown — Rust must hear that, and must
            // never auto-resubmit. If nothing was clicked, aborted.
            jobFinished = true
            stepTimeout?.let { main.removeCallbacks(it) }
            val step = jobSteps.getOrNull(stepIndex)
            if (step != null && jobResults.length() <= stepIndex) {
                jobResults.put(JSONObject()
                    .put("action", step.action)
                    .put("kind", step.kind)
                    .put("result", JSONObject()
                        .put("ok", false)
                        .put("error", if (applyClicked || cancelClicked) "UNKNOWN_LEFT" else "ABORTED")
                        .put("submitted", applyClicked)
                        .put("clicked", cancelClicked)))
            }
            BridgeFiles.writeJson(this, "request_result.json", JSONObject()
                .put("ts", BridgeFiles.nowStamp())
                .put("jobId", jobId)
                .put("action", jobAction)
                .put("applyClicked", applyClicked)
                .put("cancelClicked", cancelClicked)
                .put("results", jobResults))
        }
        try { CookieManager.getInstance().flush() } catch (_: Exception) { }
        try {
            webView.stopLoading()
            webView.destroy()
        } catch (_: Exception) { }
        super.onDestroy()
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (webView.canGoBack()) webView.goBack() else finish()
    }
}
