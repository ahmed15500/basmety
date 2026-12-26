#!/usr/bin/env python3
"""Manual APK assembly for the Dioxus Android shell.

The Gradle daemon cannot communicate in this VM (documented in the Kotlin
app's manual-build/build_manual.sh), so this mirrors that pipeline:
download AndroidX AARs -> aapt2 compile/link resources -> kotlinc the
Dioxus Kotlin shell -> R8 (shrink+obfuscate; --no-r8 = d8) -> package native .so -> zipalign -> apksigner
with the existing Basmety keystore (password read at runtime, never printed).

Run after: dx build --platform android --release --target aarch64-linux-android
(and optionally the x86_64 build first, so both jniLibs are present).
"""
import os
import re
import shutil
import subprocess
import sys
import urllib.request
import zipfile

HOME = os.path.expanduser("~")
PROJECT = os.path.join(HOME, "workspace/basmety-rust")
GEN = os.path.join(PROJECT, "target/dx/basmety/release/android/app")
WORK = os.path.join(PROJECT, "target/manual")
DEPS = os.path.join(WORK, "deps")
SDK = os.path.join(HOME, "android-sdk")
BT = os.path.join(SDK, "build-tools/35.0.0")
AJAR = os.path.join(SDK, "platforms/android-35/android.jar")
JAVA = os.path.join(HOME, "workspace/tools/jdk17/bin/java")
JAVAC = os.path.join(HOME, "workspace/tools/jdk17/bin/javac")
JAR = os.path.join(HOME, "workspace/tools/jdk17/bin/jar")
KOTLIN_DEPS = os.path.join(HOME, "workspace/basmety/manual-build/deps")  # v2.10.2: back to Kotlin 2.1.10 stack of v2.9.0 (2.5.0 jump = black screen suspect)
KEYSTORE = os.path.join(HOME, "workspace/basmety/signing/basmety-release.jks")
SIGNING_TXT = os.path.join(HOME, "workspace/basmety/signing/SIGNING.txt")
VERSION_CODE = 40
VERSION_NAME = "2.10.5"
OUT_APK = os.path.join(PROJECT, f"Basmety-Rust-v{VERSION_NAME}.apk")
USE_R8 = "--no-r8" not in sys.argv  # R8 shrink+obfuscate by default; --no-r8 = plain d8 fallback
MAVEN = "https://dl.google.com/dl/android/maven2"

# (group path, artifact, version, ext) — Dioxus shell deps:
# appcompat 1.6.1 + webkit 1.6.1 + material 1.8.0 and their transitives.
ARTIFACTS = [
    ("androidx/appcompat", "appcompat", "1.6.1", "aar"),
    ("androidx/appcompat", "appcompat-resources", "1.6.1", "aar"),
    ("androidx/webkit", "webkit", "1.6.1", "aar"),
    # material 1.8.0 omitted: shell does not use it and its res styleables
    # conflict with appcompat under raw aapt2 link (AGP merges them).
    ("androidx/core", "core", "1.9.0", "aar"),
    ("androidx/core", "core-ktx", "1.9.0", "aar"),
    ("androidx/activity", "activity", "1.6.0", "aar"),
    ("androidx/fragment", "fragment", "1.3.6", "aar"),
    ("androidx/drawerlayout", "drawerlayout", "1.1.1", "aar"),
    ("androidx/cursoradapter", "cursoradapter", "1.0.0", "aar"),
    ("androidx/emoji2", "emoji2", "1.2.0", "aar"),
    ("androidx/emoji2", "emoji2-views-helper", "1.2.0", "aar"),
    ("androidx/lifecycle", "lifecycle-runtime", "2.5.1", "aar"),
    ("androidx/lifecycle", "lifecycle-viewmodel", "2.5.1", "aar"),
    ("androidx/lifecycle", "lifecycle-livedata-core", "2.5.1", "aar"),
    ("androidx/lifecycle", "lifecycle-process", "2.4.1", "aar"),
    ("androidx/lifecycle", "lifecycle-common", "2.5.1", "jar"),
    ("androidx/savedstate", "savedstate", "1.2.0", "aar"),
    ("androidx/collection", "collection-jvm", "1.7.0", "jar"),
    # annotation-jvm (annotation 1.3.0 lacked OptIn; >=1.6 plain jar is
    # an empty multiplatform stub) + annotation-experimental (OptIn/
    # RequiresOptIn) — R8 errors on missing referenced classes.
    ("androidx/annotation", "annotation-jvm", "1.7.0", "jar"),
    ("androidx/annotation", "annotation-experimental", "1.4.0", "aar"),
    ("androidx/vectordrawable", "vectordrawable", "1.2.0", "aar"),
    ("androidx/vectordrawable", "vectordrawable-animated", "1.2.0", "aar"),
    ("androidx/resourceinspection", "resourceinspection-annotation", "1.0.1", "jar"),
    ("androidx/cardview", "cardview", "1.0.0", "aar"),
    ("androidx/coordinatorlayout", "coordinatorlayout", "1.1.0", "aar"),
    ("androidx/recyclerview", "recyclerview", "1.2.1", "aar"),
    ("androidx/transition", "transition", "1.2.0", "aar"),
    ("androidx/viewpager2", "viewpager2", "1.0.0", "aar"),
    ("androidx/dynamicanimation", "dynamicanimation", "1.1.0", "aar"),
    ("androidx/customview", "customview", "1.2.0", "aar"),
    ("androidx/viewpager", "viewpager", "1.1.0", "aar"),
    ("androidx/loader", "loader", "1.2.0", "aar"),
    ("androidx/arch/core", "core-runtime", "2.2.0", "aar"),
    ("androidx/arch/core", "core-common", "2.2.0", "jar"),
    ("androidx/versionedparcelable", "versionedparcelable", "1.2.1", "aar"),
    ("androidx/tracing", "tracing", "1.2.0", "aar"),
    ("androidx/profileinstaller", "profileinstaller", "1.3.0", "aar"),
    ("androidx/startup", "startup-runtime", "1.1.1", "aar"),
    ("androidx/interpolator", "interpolator", "1.0.0", "aar"),
    ("androidx/documentfile", "documentfile", "1.1.0", "aar"),
    ("androidx/localbroadcastmanager", "localbroadcastmanager", "1.1.0", "aar"),
    ("androidx/print", "print", "1.1.0", "aar"),
    ("androidx/concurrent", "concurrent-futures", "1.3.0", "jar"),
    ("androidx/exifinterface", "exifinterface", "1.4.2", "aar"),
    # CRASH FIX round 2: transitive deps Gradle would pull but the manual
    # list omitted. Dex type check on v2.0.1 showed exactly 3 referenced-
    # but-undefined non-framework classes: SavedStateHandleSupport +
    # SavedStateViewModelFactory (this AAR) and
    # com.google.common.util.concurrent.ListenableFuture (jar below,
    # concurrent-futures' compile dep, implemented by ResolvableFuture).
    ("androidx/lifecycle", "lifecycle-viewmodel-savedstate", "2.5.1", "aar"),
    ("com/google/guava", "listenablefuture", "1.0", "jar"),
    # activity 1.13 / lifecycle 2.11 new transitives
]


def run(args, **kw):
    print("+", " ".join(str(a) for a in args)[:200])
    subprocess.run(args, check=True, **kw)


def download_deps():
    os.makedirs(DEPS, exist_ok=True)
    paths = []
    for group, artifact, version, ext in ARTIFACTS:
        name = f"{artifact}-{version}.{ext}"
        dest = os.path.join(DEPS, name)
        if not os.path.exists(dest):
            url = f"{MAVEN}/{group}/{artifact}/{version}/{name}"
            print("download", url)
            try:
                urllib.request.urlretrieve(url, dest)
            except Exception:
                # guava listenablefuture lives on Maven Central, not Google Maven
                url = f"https://repo1.maven.org/maven2/{group}/{artifact}/{version}/{name}"
                print("download", url)
                urllib.request.urlretrieve(url, dest)
        paths.append(dest)
    return paths


def extract_aars(paths):
    """Return (classes jars, res dirs, library package names)."""
    jars, res_dirs, packages = [], [], []
    for p in paths:
        if p.endswith(".jar"):
            jars.append(p)
            continue
        out = os.path.join(WORK, "aar", os.path.basename(p)[:-4])
        if not os.path.exists(out):
            os.makedirs(out, exist_ok=True)
            with zipfile.ZipFile(p) as z:
                z.extractall(out)
        cj = os.path.join(out, "classes.jar")
        if os.path.exists(cj):
            jars.append(cj)
        # libs/*.jar inside AARs (e.g. emoji2, material)
        libs = os.path.join(out, "libs")
        if os.path.isdir(libs):
            for f in os.listdir(libs):
                if f.endswith(".jar"):
                    jars.append(os.path.join(libs, f))
        if os.path.isdir(os.path.join(out, "res")):
            res_dirs.append(os.path.join(out, "res"))
        # library package name from the AAR manifest, for --extra-packages
        mf = os.path.join(out, "AndroidManifest.xml")
        if os.path.exists(mf):
            m = re.search(r'package="([^"]+)"', open(mf, errors="ignore").read())
            if m and m.group(1) not in packages:
                packages.append(m.group(1))
    return jars, res_dirs, packages


MANIFEST = """<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="com.ahmed.basmety">
    <uses-permission android:name="android.permission.INTERNET" />
    <uses-permission android:name="android.permission.ACCESS_NETWORK_STATE" />
    <uses-permission android:name="android.permission.POST_NOTIFICATIONS" />
    <uses-permission android:name="android.permission.RECEIVE_BOOT_COMPLETED" />
    <uses-permission android:name="android.permission.SCHEDULE_EXACT_ALARM" />
    <uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES" />
    <uses-permission android:name="android.permission.USE_BIOMETRIC" />
    <uses-permission android:name="android.permission.VIBRATE" />
    <application android:name="dev.dioxus.main.CrashApplication" android:hasCode="true" android:supportsRtl="true"
        android:icon="@mipmap/ic_launcher"
        android:extractNativeLibs="true"
        android:allowBackup="false"
        android:usesCleartextTraffic="false"
        android:allowNativeHeapPointerTagging="false"
        android:label="@string/app_name"
        android:theme="@style/AppTheme"
        android:networkSecurityConfig="@xml/network_security_config">
        <activity android:configChanges="orientation|screenLayout|screenSize|smallestScreenSize|keyboardHidden|keyboard|uiMode|fontScale|density|locale|layoutDirection|navigation|touchscreen|mcc|mnc"
            android:launchMode="singleTask"
            android:exported="true"
            android:label="@string/app_name" android:name="dev.dioxus.main.MainActivity">
            <meta-data android:name="android.app.lib_name" android:value="dioxusmain" />
            <meta-data android:name="android.app.func_name" android:value="ANativeActivity_onCreate" />
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
        <!-- v2.10.3 diagnostic-first: native Arabic screen (no WebView /
             Dioxus) is the launcher entry, so a black main UI can never
             hide the evidence. One tap opens the real app. -->
        <activity android:name="dev.dioxus.main.DiagnosticActivity"
            android:exported="false" android:label="@string/app_name"
            android:theme="@android:style/Theme.Material.Light.NoActionBar" />
        <activity android:name="dev.dioxus.main.CrashActivity"
            android:exported="false" android:label="بصمتي — خطأ"
            android:theme="@android:style/Theme.Material.Light.NoActionBar" />
        <activity android:name="dev.dioxus.main.PortalActivity"
            android:exported="false" android:label="بوابة الموظف"
            android:theme="@android:style/Theme.Translucent.NoTitleBar"
            android:configChanges="orientation|screenLayout|screenSize|smallestScreenSize|keyboardHidden|keyboard|uiMode|fontScale|density|locale|layoutDirection" />
        <activity android:name="dev.dioxus.main.ImportBackupActivity"
            android:exported="false" android:label="استرجاع نسخة احتياطية"
            android:theme="@android:style/Theme.Translucent.NoTitleBar" />
        <activity android:name="dev.dioxus.main.ExportActivity"
            android:exported="false" android:label="تصدير إكسل"
            android:theme="@android:style/Theme.Translucent.NoTitleBar" />
        <receiver android:name="dev.dioxus.main.ReminderReceiver" android:exported="false" />
        <receiver android:name="dev.dioxus.main.AlertReceiver" android:exported="false" />
        <receiver android:name="dev.dioxus.main.BgSyncReceiver" android:exported="false" />
        <receiver android:name="dev.dioxus.main.BasmetyWidgetProvider"
            android:exported="true" android:label="بصمتي — حالة اليوم">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_UPDATE" />
            </intent-filter>
            <meta-data android:name="android.appwidget.provider"
                android:resource="@xml/widget_basmety_info" />
        </receiver>
        <receiver android:name="dev.dioxus.main.BasmetyWidgetPermissions"
            android:exported="true" android:label="بصمتي — عدّاد الأذونات">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_UPDATE" />
            </intent-filter>
            <meta-data android:name="android.appwidget.provider"
                android:resource="@xml/widget_basmety_info" />
        </receiver>
        <receiver android:name="dev.dioxus.main.BasmetyWidgetMonth"
            android:exported="true" android:label="بصمتي — ملخص الشهر">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_UPDATE" />
            </intent-filter>
            <meta-data android:name="android.appwidget.provider"
                android:resource="@xml/widget_basmety_info" />
        </receiver>
        <receiver android:name="dev.dioxus.main.BasmetyWidgetQuick"
            android:exported="true" android:label="بصمتي — أزرار سريعة">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_UPDATE" />
            </intent-filter>
            <meta-data android:name="android.appwidget.provider"
                android:resource="@xml/widget_basmety_info" />
        </receiver>
        <receiver android:name="dev.dioxus.main.BasmetyWidgetLastReq"
            android:exported="true" android:label="بصمتي — حالة آخر طلب">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_UPDATE" />
            </intent-filter>
            <meta-data android:name="android.appwidget.provider"
                android:resource="@xml/widget_basmety_info" />
        </receiver>
        <receiver android:name="dev.dioxus.main.BasmetyWidgetCountdown"
            android:exported="true" android:label="بصمتي — تنبيه الانصراف">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_UPDATE" />
            </intent-filter>
            <meta-data android:name="android.appwidget.provider"
                android:resource="@xml/widget_basmety_info" />
        </receiver>
        <receiver android:name="dev.dioxus.main.BasmetyWidgetPunch"
            android:exported="true" android:label="بصمتي — بصمة يدوية">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_UPDATE" />
            </intent-filter>
            <meta-data android:name="android.appwidget.provider"
                android:resource="@xml/widget_basmety_punch_info" />
        </receiver>
        <!-- Punch-button target: non-exported so no other app can
             forge a manual punch broadcast. -->
        <receiver android:name="dev.dioxus.main.BasmetyPunchReceiver"
            android:exported="false" />
        <activity android:name="dev.dioxus.main.BasmetyWidgetConfigActivity"
            android:exported="true" android:label="تخصيص ويدجت بصمتي">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_CONFIGURE" />
            </intent-filter>
        </activity>
        <activity android:name="dev.dioxus.main.BasmetyDeepLinkActivity"
            android:exported="false" android:label="بصمتي"
            android:theme="@android:style/Theme.Translucent.NoTitleBar" />
        <receiver android:name="dev.dioxus.main.BootReceiver" android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.BOOT_COMPLETED" />
                <action android:name="android.intent.action.MY_PACKAGE_REPLACED" />
            </intent-filter>
        </receiver>
        <provider android:name="androidx.core.content.FileProvider"
            android:authorities="com.ahmed.basmety.fileprovider"
            android:exported="false" android:grantUriPermissions="true">
            <meta-data android:name="android.support.FILE_PROVIDER_PATHS"
                android:resource="@xml/file_paths" />
        </provider>
    </application>
</manifest>
"""

FILE_PATHS = """<?xml version="1.0" encoding="utf-8"?>
<paths>
    <cache-path name="cache" path="." />
    <files-path name="files" path="." />
    <external-cache-path name="external_cache" path="." />
    <external-files-path name="external_files" path="." />
</paths>
"""

# v2.8.1 «زجاجي» glass widgets (Ahmed chose proposal A, 21 Dec 2026):
# frosted translucent cards (semi-transparent drawable gradient +
# thin light border; RemoteViews has no backdrop blur), حالة اليوم
# flagship in royal lavender with fingerprint watermark + progress
# ring bitmaps drawn by the shell, other widgets neutral glass,
# «يدوي» small neutral badge, big numerals / small titles.
WIDGET_LAYOUT = """<?xml version="1.0" encoding="utf-8"?>
<FrameLayout xmlns:android="http://schemas.android.com/apk/res/android"
    android:id="@+id/widget_root"
    android:layout_width="match_parent"
    android:layout_height="match_parent"
    android:background="@drawable/widget_bg"
    android:layoutDirection="rtl">
    <ImageView
        android:id="@+id/widget_watermark"
        android:layout_width="120dp"
        android:layout_height="120dp"
        android:layout_gravity="bottom|left"
        android:visibility="gone" />
    <LinearLayout
        android:layout_width="match_parent"
        android:layout_height="match_parent"
        android:gravity="center_vertical"
        android:layoutDirection="rtl"
        android:orientation="horizontal"
        android:padding="16dp">
        <LinearLayout
            android:layout_width="0dp"
            android:layout_height="wrap_content"
            android:layout_weight="1"
            android:layoutDirection="rtl"
            android:orientation="vertical">
            <TextView
                android:id="@+id/widget_title"
                android:layout_width="wrap_content"
                android:layout_height="wrap_content"
                android:fontFamily="@font/basmety_kufi"
                android:text="بصمتي"
                android:textColor="#1E4633"
                android:textSize="14sp"
                android:textStyle="bold" />
            <TextView
                android:id="@+id/widget_in"
                android:layout_width="wrap_content"
                android:layout_height="wrap_content"
                android:layout_marginTop="2dp"
                android:fontFamily="@font/basmety_kufi"
                android:text="افتح بصمتي عشان تتحدث البيانات"
                android:textColor="#14301F"
                android:textSize="26sp"
                android:textStyle="bold" />
            <LinearLayout
                android:layout_width="wrap_content"
                android:layout_height="wrap_content"
                android:layout_marginTop="4dp"
                android:layoutDirection="rtl"
                android:gravity="center_vertical"
                android:orientation="horizontal">
                <TextView
                    android:id="@+id/widget_badge"
                    android:layout_width="wrap_content"
                    android:layout_height="wrap_content"
                    android:layout_marginEnd="6dp"
                    android:background="@drawable/widget_badge_bg"
                    android:fontFamily="@font/basmety_kufi"
                    android:paddingStart="8dp"
                    android:paddingEnd="8dp"
                    android:paddingTop="1dp"
                    android:paddingBottom="1dp"
                    android:text="يدوي"
                    android:textColor="#5B3BB1"
                    android:textSize="11sp"
                    android:textStyle="bold"
                    android:visibility="gone" />
                <TextView
                    android:id="@+id/widget_remaining"
                    android:layout_width="wrap_content"
                    android:layout_height="wrap_content"
                    android:fontFamily="@font/basmety_kufi"
                    android:textColor="#2C5540"
                    android:textSize="14sp" />
            </LinearLayout>
            <LinearLayout
                android:id="@+id/widget_chips"
                android:layout_width="wrap_content"
                android:layout_height="wrap_content"
                android:layout_marginTop="4dp"
                android:layoutDirection="rtl"
                android:orientation="vertical"
                android:visibility="gone">
                <LinearLayout android:layout_width="wrap_content" android:layout_height="wrap_content" android:layoutDirection="rtl" android:orientation="horizontal">
                    <TextView android:id="@+id/widget_chip1" android:layout_width="wrap_content" android:layout_height="wrap_content" android:layout_margin="3dp" android:background="@drawable/widget_chip_bg" android:fontFamily="@font/basmety_kufi" android:paddingStart="10dp" android:paddingEnd="10dp" android:paddingTop="4dp" android:paddingBottom="4dp" android:textColor="#1E4633" android:textSize="13sp" />
                    <TextView android:id="@+id/widget_chip2" android:layout_width="wrap_content" android:layout_height="wrap_content" android:layout_margin="3dp" android:background="@drawable/widget_chip_bg" android:fontFamily="@font/basmety_kufi" android:paddingStart="10dp" android:paddingEnd="10dp" android:paddingTop="4dp" android:paddingBottom="4dp" android:textColor="#1E4633" android:textSize="13sp" />
                    <TextView android:id="@+id/widget_chip3" android:layout_width="wrap_content" android:layout_height="wrap_content" android:layout_margin="3dp" android:background="@drawable/widget_chip_bg" android:fontFamily="@font/basmety_kufi" android:paddingStart="10dp" android:paddingEnd="10dp" android:paddingTop="4dp" android:paddingBottom="4dp" android:textColor="#1E4633" android:textSize="13sp" />
                </LinearLayout>
                <LinearLayout android:layout_width="wrap_content" android:layout_height="wrap_content" android:layoutDirection="rtl" android:orientation="horizontal">
                    <TextView android:id="@+id/widget_chip4" android:layout_width="wrap_content" android:layout_height="wrap_content" android:layout_margin="3dp" android:background="@drawable/widget_chip_bg" android:fontFamily="@font/basmety_kufi" android:paddingStart="10dp" android:paddingEnd="10dp" android:paddingTop="4dp" android:paddingBottom="4dp" android:textColor="#1E4633" android:textSize="13sp" />
                    <TextView android:id="@+id/widget_chip5" android:layout_width="wrap_content" android:layout_height="wrap_content" android:layout_margin="3dp" android:background="@drawable/widget_chip_bg" android:fontFamily="@font/basmety_kufi" android:paddingStart="10dp" android:paddingEnd="10dp" android:paddingTop="4dp" android:paddingBottom="4dp" android:textColor="#1E4633" android:textSize="13sp" />
                    <TextView android:id="@+id/widget_chip6" android:layout_width="wrap_content" android:layout_height="wrap_content" android:layout_margin="3dp" android:background="@drawable/widget_chip_bg" android:fontFamily="@font/basmety_kufi" android:paddingStart="10dp" android:paddingEnd="10dp" android:paddingTop="4dp" android:paddingBottom="4dp" android:textColor="#1E4633" android:textSize="13sp" />
                </LinearLayout>
            </LinearLayout>
            <ProgressBar
                android:id="@+id/widget_progress"
                style="?android:attr/progressBarStyleHorizontal"
                android:layout_width="match_parent"
                android:layout_height="6dp"
                android:layout_marginTop="10dp"
                android:max="100"
                android:progress="0"
                android:progressBackgroundTint="#4014301F"
                android:progressTint="#16A34A"
                android:visibility="gone" />
        </LinearLayout>
        <FrameLayout
            android:id="@+id/widget_ring"
            android:layout_width="84dp"
            android:layout_height="84dp"
            android:layout_marginStart="10dp"
            android:visibility="gone">
            <ImageView
                android:id="@+id/widget_ring_img"
                android:layout_width="match_parent"
                android:layout_height="match_parent" />
            <TextView
                android:id="@+id/widget_ring_pct"
                android:layout_width="wrap_content"
                android:layout_height="wrap_content"
                android:layout_gravity="center"
                android:fontFamily="@font/basmety_kufi"
                android:gravity="center"
                android:textColor="#14301F"
                android:textSize="17sp"
                android:textStyle="bold" />
        </FrameLayout>
    </LinearLayout>
</FrameLayout>
"""

# v2.8.2 Short bucket (70-134dp tall, e.g. Ahmed's ~110dp realme
# widgets): same glass layout, smaller padding/ring/chips/fonts so
# the essential line (entry->checkout, countdown detail, 2nd chip
# row) fits instead of clipping. Derived from WIDGET_LAYOUT.
WIDGET_LAYOUT_SHORT = (
    WIDGET_LAYOUT
    .replace('android:padding="16dp"', 'android:padding="10dp"')
    .replace('android:layout_width="120dp"', 'android:layout_width="80dp"')
    .replace('android:layout_height="120dp"', 'android:layout_height="80dp"')
    .replace('android:layout_width="84dp"', 'android:layout_width="58dp"')
    .replace('android:layout_height="84dp"', 'android:layout_height="58dp"')
    .replace('android:textSize="13sp"', 'android:textSize="11sp"')
    .replace('android:textSize="17sp"', 'android:textSize="13sp"')
    .replace('android:paddingStart="10dp"', 'android:paddingStart="7dp"')
    .replace('android:paddingEnd="10dp"', 'android:paddingEnd="7dp"')
    .replace('android:paddingTop="4dp"', 'android:paddingTop="2dp"')
    .replace('android:paddingBottom="4dp"', 'android:paddingBottom="2dp"')
    .replace('android:layout_margin="3dp"', 'android:layout_margin="2dp"')
    .replace('android:layout_marginTop="10dp"', 'android:layout_marginTop="6dp"')
)

WIDGET_LAYOUT_COMPACT = """<?xml version="1.0" encoding="utf-8"?>
<LinearLayout xmlns:android="http://schemas.android.com/apk/res/android"
    android:id="@+id/widget_root"
    android:layout_width="match_parent"
    android:layout_height="match_parent"
    android:background="@drawable/widget_bg"
    android:gravity="center"
    android:layoutDirection="rtl"
    android:orientation="vertical"
    android:padding="6dp">
    <TextView
        android:id="@+id/widget_title"
        android:layout_width="wrap_content"
        android:layout_height="wrap_content"
        android:fontFamily="@font/basmety_kufi"
        android:text="بصمتي"
        android:textColor="#1E4633"
        android:textSize="11sp"
        android:textStyle="bold" />
    <TextView
        android:id="@+id/widget_in"
        android:layout_width="wrap_content"
        android:layout_height="wrap_content"
        android:fontFamily="@font/basmety_kufi"
        android:gravity="center"
        android:text="افتح بصمتي"
        android:textColor="#14301F"
        android:textSize="20sp"
        android:textStyle="bold" />
    <TextView
        android:id="@+id/widget_badge"
        android:layout_width="wrap_content"
        android:layout_height="wrap_content"
        android:layout_marginTop="2dp"
        android:background="@drawable/widget_badge_bg"
        android:fontFamily="@font/basmety_kufi"
        android:paddingStart="8dp"
        android:paddingEnd="8dp"
        android:text="يدوي"
        android:textColor="#5B3BB1"
        android:textSize="11sp"
        android:textStyle="bold"
        android:visibility="gone" />
    <TextView
        android:id="@+id/widget_remaining"
        android:layout_width="wrap_content"
        android:layout_height="wrap_content"
        android:fontFamily="@font/basmety_kufi"
        android:gravity="center"
        android:textColor="#2C5540"
        android:textSize="11sp"
        android:visibility="gone" />
</LinearLayout>
"""

WIDGET_LAYOUT_QUICK = """<?xml version="1.0" encoding="utf-8"?>
<LinearLayout xmlns:android="http://schemas.android.com/apk/res/android"
    android:id="@+id/widget_root"
    android:layout_width="match_parent"
    android:layout_height="match_parent"
    android:background="@drawable/widget_bg"
    android:gravity="center"
    android:layoutDirection="rtl"
    android:orientation="vertical"
    android:padding="14dp">
    <TextView
        android:id="@+id/widget_title"
        android:layout_width="wrap_content"
        android:layout_height="wrap_content"
        android:fontFamily="@font/basmety_kufi"
        android:text="أزرار سريعة"
        android:textColor="#1E4633"
        android:textSize="14sp"
        android:textStyle="bold" />
    <LinearLayout
        android:layout_width="match_parent"
        android:layout_height="wrap_content"
        android:layout_marginTop="10dp"
        android:layoutDirection="rtl"
        android:orientation="horizontal">
        <Button
            android:id="@+id/widget_btn_perm"
            android:layout_width="0dp"
            android:layout_height="52dp"
            android:layout_marginEnd="6dp"
            android:layout_weight="1"
            android:background="@drawable/widget_btn_bg"
            android:fontFamily="@font/basmety_kufi"
            android:text="إذن راحة"
            android:textAllCaps="false"
            android:textColor="#1E4633"
            android:textSize="16sp"
            android:textStyle="bold" />
        <Button
            android:id="@+id/widget_btn_mission"
            android:layout_width="0dp"
            android:layout_height="52dp"
            android:layout_marginStart="6dp"
            android:layout_weight="1"
            android:background="@drawable/widget_btn_bg"
            android:fontFamily="@font/basmety_kufi"
            android:text="مأمورية"
            android:textAllCaps="false"
            android:textColor="#1E4633"
            android:textSize="16sp"
            android:textStyle="bold" />
    </LinearLayout>
</LinearLayout>
"""

# Short/compact quick actions: smaller padding + buttons so the
# title and both buttons fit ~110dp-tall widgets without clipping.
WIDGET_LAYOUT_QUICK_SHORT = (
    WIDGET_LAYOUT_QUICK
    .replace('android:padding="14dp"', 'android:padding="8dp"')
    .replace('android:layout_marginTop="10dp"', 'android:layout_marginTop="6dp"')
    .replace('android:layout_height="52dp"', 'android:layout_height="44dp"')
    .replace('android:textSize="14sp"', 'android:textSize="12sp"')
)

# «بصمة يدوية» punch widget (Ahmed, 22 Dec 2026): today's state
# from days.json (shell ManualPunch) + one big tap button that
# records entry, then exit, without opening the app. Same glass
# card; green filled button, muted «تمام ✓» once the day is done
# (drawable/text colour swapped by the shell per state).
WIDGET_LAYOUT_PUNCH = """<?xml version="1.0" encoding="utf-8"?>
<LinearLayout xmlns:android="http://schemas.android.com/apk/res/android"
    android:id="@+id/widget_root"
    android:layout_width="match_parent"
    android:layout_height="match_parent"
    android:background="@drawable/widget_bg"
    android:gravity="center"
    android:layoutDirection="rtl"
    android:orientation="vertical"
    android:padding="16dp">
    <LinearLayout
        android:layout_width="wrap_content"
        android:layout_height="wrap_content"
        android:layoutDirection="rtl"
        android:gravity="center_vertical"
        android:orientation="horizontal">
        <TextView
            android:id="@+id/widget_title"
            android:layout_width="wrap_content"
            android:layout_height="wrap_content"
            android:fontFamily="@font/basmety_kufi"
            android:text="بصمة يدوية"
            android:textColor="#1E4633"
            android:textSize="14sp"
            android:textStyle="bold" />
        <TextView
            android:id="@+id/widget_badge"
            android:layout_width="wrap_content"
            android:layout_height="wrap_content"
            android:layout_marginStart="6dp"
            android:background="@drawable/widget_badge_bg"
            android:fontFamily="@font/basmety_kufi"
            android:paddingStart="8dp"
            android:paddingEnd="8dp"
            android:paddingTop="1dp"
            android:paddingBottom="1dp"
            android:text="يدوي"
            android:textColor="#5B3BB1"
            android:textSize="11sp"
            android:textStyle="bold"
            android:visibility="gone" />
    </LinearLayout>
    <TextView
        android:id="@+id/widget_in"
        android:layout_width="wrap_content"
        android:layout_height="wrap_content"
        android:layout_marginTop="4dp"
        android:fontFamily="@font/basmety_kufi"
        android:gravity="center"
        android:text="لسه ما دخلتش النهارده"
        android:textColor="#14301F"
        android:textSize="24sp"
        android:textStyle="bold" />
    <TextView
        android:id="@+id/widget_remaining"
        android:layout_width="wrap_content"
        android:layout_height="wrap_content"
        android:layout_marginTop="2dp"
        android:fontFamily="@font/basmety_kufi"
        android:gravity="center"
        android:textColor="#2C5540"
        android:textSize="13sp" />
    <Button
        android:id="@+id/widget_btn_punch"
        android:layout_width="match_parent"
        android:layout_height="56dp"
        android:layout_marginTop="12dp"
        android:background="@drawable/widget_btn_punch_bg"
        android:fontFamily="@font/basmety_kufi"
        android:text="تسجيل دخول"
        android:textAllCaps="false"
        android:textColor="#FFFFFF"
        android:textSize="18sp"
        android:textStyle="bold" />
</LinearLayout>
"""

# Short/compact punch buckets, derived like the quick ones; the
# replaced sizes are unique to this layout. Compact keeps the
# button (the whole point) and drops the detail line in the shell.
WIDGET_LAYOUT_PUNCH_SHORT = (
    WIDGET_LAYOUT_PUNCH
    .replace('android:padding="16dp"', 'android:padding="10dp"')
    .replace('android:textSize="24sp"', 'android:textSize="20sp"')
    .replace('android:layout_height="56dp"', 'android:layout_height="48dp"')
    .replace('android:layout_marginTop="12dp"', 'android:layout_marginTop="8dp"')
)
WIDGET_LAYOUT_PUNCH_COMPACT = (
    WIDGET_LAYOUT_PUNCH
    .replace('android:padding="16dp"', 'android:padding="8dp"')
    .replace('android:textSize="14sp"', 'android:textSize="11sp"')
    .replace('android:textSize="24sp"', 'android:textSize="16sp"')
    .replace('android:layout_height="56dp"', 'android:layout_height="44dp"')
    .replace('android:textSize="18sp"', 'android:textSize="16sp"')
    .replace('android:layout_marginTop="12dp"', 'android:layout_marginTop="6dp"')
)

WIDGET_INFO = """<?xml version="1.0" encoding="utf-8"?>
<appwidget-provider xmlns:android="http://schemas.android.com/apk/res/android"
    android:minWidth="180dp"
    android:minHeight="90dp"
    android:minResizeWidth="110dp"
    android:minResizeHeight="40dp"
    android:updatePeriodMillis="1800000"
    android:initialLayout="@layout/widget_basmety"
    android:resizeMode="horizontal|vertical"
    android:targetCellWidth="4"
    android:targetCellHeight="2"
    android:description="@string/widget_desc"
    android:configure="dev.dioxus.main.BasmetyWidgetConfigActivity"
    android:widgetCategory="home_screen" />
"""

# Punch provider: same size/configure, punch layout + description
# in the picker.
WIDGET_INFO_PUNCH = (
    WIDGET_INFO
    .replace('android:initialLayout="@layout/widget_basmety"',
             'android:initialLayout="@layout/widget_basmety_punch"')
    .replace('android:description="@string/widget_desc"',
             'android:description="@string/widget_desc_punch"')
)

def _glass(start, center, end):
    return ('<?xml version="1.0" encoding="utf-8"?>\n'
            '<shape xmlns:android="http://schemas.android.com/apk/res/android"'
            ' android:shape="rectangle">\n'
            '    <corners android:radius="24dp" />\n'
            '    <gradient android:angle="135"'
            ' android:startColor="' + start + '"'
            ' android:centerColor="' + center + '"'
            ' android:endColor="' + end + '"'
            ' android:type="linear" />\n'
            '    <stroke android:width="1dp" android:color="#B3FFFFFF" />\n'
            '</shape>\n')

# Neutral frosted glass for the non-flagship widgets;
# royal-lavender glass only for the حالة اليوم flagship (not every
# widget purple).
WIDGET_BG = _glass("#E6FFFFFF", "#D9F4F8EC", "#CCEDF5E2")
WIDGET_BG_TODAY = _glass("#E8D9C6F7", "#E3E4DFF2", "#DCEAF4DE")
WIDGET_BTN_BG = """<?xml version="1.0" encoding="utf-8"?>
<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">
    <corners android:radius="16dp" />
    <solid android:color="#F2FFFFFF" />
    <stroke android:width="1dp" android:color="#B3FFFFFF" />
</shape>
"""
# Punch button: solid green while it records, muted once the day
# is done («تمام ✓»); the shell swaps drawable + text colour.
WIDGET_BTN_PUNCH_BG = """<?xml version="1.0" encoding="utf-8"?>
<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">
    <corners android:radius="16dp" />
    <solid android:color="#16A34A" />
    <stroke android:width="1dp" android:color="#66FFFFFF" />
</shape>
"""
WIDGET_BTN_DONE_BG = """<?xml version="1.0" encoding="utf-8"?>
<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">
    <corners android:radius="16dp" />
    <solid android:color="#D9E8DE" />
    <stroke android:width="1dp" android:color="#99FFFFFF" />
</shape>
"""
WIDGET_BADGE_BG = """<?xml version="1.0" encoding="utf-8"?>
<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">
    <corners android:radius="999dp" />
    <solid android:color="#EDE6FF" />
</shape>
"""
WIDGET_CHIP_BG = """<?xml version="1.0" encoding="utf-8"?>
<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">
    <corners android:radius="999dp" />
    <solid android:color="#D9FFFFFF" />
    <stroke android:width="1dp" android:color="#99FFFFFF" />
</shape>
"""
WIDGET_FONT = """<?xml version="1.0" encoding="utf-8"?>
<font-family xmlns:android="http://schemas.android.com/apk/res/android">
    <font android:fontStyle="normal" android:fontWeight="400"
        android:font="@font/basmety_kufi_regular" />
    <font android:fontStyle="normal" android:fontWeight="700"
        android:font="@font/basmety_kufi_bold" />
</font-family>
"""

CRASH_KT = """package dev.dioxus.main

import android.app.Activity
import android.app.Application
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import java.io.File
import java.io.PrintWriter
import java.io.StringWriter
import kotlin.system.exitProcess

/** Crash capture safety net (round-2 fix): any uncaught Java/Kotlin
 *  exception is written to files/crash-java.txt and shown on screen in
 *  CrashActivity instead of the bare "keeps stopping" dialog, so a
 *  screenshot carries the actual stack trace. Rust panics write
 *  files/crash-native.txt from the panic hook; checkPrevious() shows
 *  either file on the next launch. */
object CrashGuard {
    /** App version + device line for the trace header (critique 68),
     *  so a copied/shared trace says which build crashed where. */
    fun header(ctx: Context): String {
        val version = try {
            val info = ctx.packageManager.getPackageInfo(ctx.packageName, 0)
            @Suppress("DEPRECATION")
            val code = if (Build.VERSION.SDK_INT >= 28) info.longVersionCode
                else info.versionCode.toLong()
            (info.versionName ?: "?") + " (" + code + ")"
        } catch (_: Throwable) {
            "?"
        }
        return "Basmety " + version + " crash_epoch=" +
            (System.currentTimeMillis() / 1000) + " | " + Build.MANUFACTURER + " " +
            Build.MODEL + " | Android " + Build.VERSION.RELEASE +
            " (SDK " + Build.VERSION.SDK_INT + ")"
    }

    /** v2.10.1 startup stage markers: each launch stage appends a
     *  line to files/startup-stages.txt BEFORE the risky call, so a
     *  native crash / hard kill still leaves Arabic diagnostics
     *  naming the last stage reached. */
    fun mark(ctx: Context, stage: String) {
        try {
            val f = File(ctx.filesDir, "startup-stages.txt")
            val prev = if (stage == "attach") "" else try { f.readText() } catch (_: Throwable) { "" }
            f.writeText(prev + stage + " @" + (System.currentTimeMillis() / 1000) + "\\n")
        } catch (_: Throwable) {}
    }

    fun stages(ctx: Context): String = try {
        File(ctx.filesDir, "startup-stages.txt").readText().trim()
    } catch (_: Throwable) { "" }

    fun record(ctx: Context, threadName: String, e: Throwable): String {
        val sw = StringWriter()
        e.printStackTrace(PrintWriter(sw))
        val trace = header(ctx) + "\\nThread: " + threadName +
            "\\nمراحل التشغيل:\\n" + stages(ctx) + "\\n" + sw.toString()
        try { File(ctx.filesDir, "crash-java.txt").writeText(trace) } catch (_: Throwable) {}
        return trace
    }

    fun install(app: Application) {
        // v2.10.1: do NOT delegate to the previous handler — the
        // system handler is what shows the bare "keeps stopping"
        // dialog Ahmed saw. Show our Arabic crash screen instead.
        Thread.setDefaultUncaughtExceptionHandler { thread, e ->
            try {
                val trace = record(app, thread.name, e)
                val i = Intent(app, CrashActivity::class.java)
                i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
                i.putExtra("trace", trace)
                app.startActivity(i)
            } catch (_: Throwable) {
            }
            exitProcess(1)
        }
    }

    @Volatile private var shownThisProcess = false

    private fun currentVersionName(ctx: Context): String = try {
        ctx.packageManager.getPackageInfo(ctx.packageName, 0).versionName ?: "?"
    } catch (_: Throwable) { "?" }

    /** Returns true if a previous crash file was shown (caller must not
     *  continue normal startup).
     *  v2.8.6 anti-loop: a crash recorded by an OLDER build (or a legacy
     *  unstamped trace) is stale — the update may already fix it — so it
     *  is cleared and startup proceeds instead of crash-screening every
     *  launch. Only a crash stamped with THIS version is shown, and at
     *  most once per process. */
    fun checkPrevious(activity: Activity): Boolean {
        if (shownThisProcess) return false
        val current = currentVersionName(activity)
        for (name in listOf("crash-java.txt", "crash-native.txt")) {
            val f = File(activity.filesDir, name)
            if (!f.exists()) continue
            val trace = try { f.readText() } catch (_: Throwable) { "" }
            if (trace.isBlank()) { try { f.delete() } catch (_: Throwable) {}; continue }
            val stamped = Regex("Basmety ([0-9]+\\\\.[0-9]+\\\\.[0-9]+)").find(trace)?.groupValues?.get(1)
            if (stamped != current) {
                try { f.delete() } catch (_: Throwable) {}
                continue
            }
            shownThisProcess = true
            val i = Intent(activity, CrashActivity::class.java)
            i.putExtra("trace", trace)
            activity.startActivity(i)
            activity.finish()
            return true
        }
        return false
    }

    fun clear(context: Context) {
        for (name in listOf("crash-java.txt", "crash-native.txt")) {
            try { File(context.filesDir, name).delete() } catch (_: Throwable) {}
        }
    }
}

class CrashApplication : Application() {
    override fun attachBaseContext(base: Context) {
        super.attachBaseContext(base)
        CrashGuard.install(this)
        CrashGuard.mark(this, "attach")
    }
    override fun onCreate() {
        super.onCreate()
        CrashGuard.mark(this, "application-oncreate")
        // v2.10.4: ShellBridge.start deferred to MainActivity.onResume
        // so nothing heavy runs before the first frame can draw.
    }
}

class CrashActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val rawTrace = intent?.getStringExtra("trace") ?: ""
        // Native (Rust) traces arrive without the header; add it here
        // so copy/share always carry version + device (critique 68).
        val trace = if (rawTrace.startsWith("Basmety ")) rawTrace
            else CrashGuard.header(this) + "\\n\\n" + rawTrace
        val layout = LinearLayout(this)
        layout.orientation = LinearLayout.VERTICAL
        layout.setPadding(56, 72, 56, 56)
        layout.setBackgroundColor(0xFFF6F4FF.toInt())
        val title = TextView(this)
        title.text = "بصمتي وقعت — انسخ الخطأ أو شاركه"
        title.textSize = 20f
        title.setTextColor(0xFF241B4D.toInt())
        title.setTypeface(null, android.graphics.Typeface.BOLD)
        layout.addView(title)
        val btn = Button(this)
        btn.text = "مسح الخطأ وإعادة المحاولة"
        btn.setOnClickListener {
            CrashGuard.clear(this)
            val i = Intent(this, MainActivity::class.java)
            i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
            startActivity(i)
            finish()
        }
        layout.addView(btn)
        val row = LinearLayout(this)
        row.orientation = LinearLayout.HORIZONTAL
        val copyBtn = Button(this)
        copyBtn.text = "نسخ الخطأ"
        copyBtn.setOnClickListener {
            try {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                cm.setPrimaryClip(ClipData.newPlainText("Basmety crash", trace))
                Toast.makeText(this, "اتنسخ الخطأ — الصقه في أي مكان", Toast.LENGTH_SHORT).show()
            } catch (_: Throwable) {
                Toast.makeText(this, "النسخ فشل", Toast.LENGTH_SHORT).show()
            }
        }
        row.addView(copyBtn)
        val shareBtn = Button(this)
        shareBtn.text = "مشاركة الخطأ"
        shareBtn.setOnClickListener {
            try {
                val send = Intent(Intent.ACTION_SEND)
                send.type = "text/plain"
                send.putExtra(Intent.EXTRA_SUBJECT, "Basmety crash")
                send.putExtra(Intent.EXTRA_TEXT, trace)
                startActivity(Intent.createChooser(send, "ابعت الخطأ"))
            } catch (_: Throwable) {
                Toast.makeText(this, "المشاركة فشلت", Toast.LENGTH_SHORT).show()
            }
        }
        row.addView(shareBtn)
        layout.addView(row)
        val tv = TextView(this)
        tv.text = trace
        tv.textSize = 11f
        tv.setTextColor(0xFF4A4270.toInt())
        tv.setTextIsSelectable(true)
        val scroll = ScrollView(this)
        scroll.addView(tv)
        layout.addView(scroll)
        setContentView(layout)
    }
}

/** v2.10.3 diagnostic-first launcher: pure native Android (no WebView,
 *  no Dioxus, no Rust) so it renders even when the main UI is black.
 *  Shows startup stages from the last launch and offers: open the app,
 *  clear crash/stage state, clear WebView cache+portal session cookies
 *  (saved credentials in prefs are NOT touched), share diagnostics. */
class DiagnosticActivity : Activity() {
    private fun diagText(): String {
        val sb = StringBuilder()
        sb.append(CrashGuard.header(this)).append("\\n\\n")
        val wv = try {
            if (Build.VERSION.SDK_INT >= 26)
                android.webkit.WebView.getCurrentWebViewPackage()?.let {
                    it.packageName + " " + it.versionName
                } ?: "غير معروف"
            else "غير معروف"
        } catch (_: Throwable) { "غير معروف" }
        sb.append("WebView: ").append(wv).append("\\n\\n")
        sb.append("مراحل آخر تشغيل:\\n")
        sb.append(CrashGuard.stages(this).ifBlank { "(لا توجد مراحل مسجلة)" })
        for (name in listOf("crash-java.txt", "crash-native.txt")) {
            val f = File(filesDir, name)
            if (f.exists()) {
                sb.append("\\n\\n").append(name).append(":\\n")
                sb.append(try { f.readText().take(3000) } catch (_: Throwable) { "" })
            }
        }
        return sb.toString()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // v2.10.4 bulletproof: draw a white screen FIRST, before any
        // file IO / WebView query / bridge work.
        val first = TextView(this)
        first.text = "بصمتي — شاشة تشخيص"
        first.textSize = 22f
        first.setTextColor(0xFF241B4D.toInt())
        first.setBackgroundColor(0xFFFFFFFF.toInt())
        first.setPadding(56, 72, 56, 56)
        setContentView(first)
        CrashGuard.mark(this, "diagnostic-open")
        val layout = LinearLayout(this)
        layout.orientation = LinearLayout.VERTICAL
        layout.setPadding(56, 72, 56, 56)
        layout.setBackgroundColor(0xFFF6F4FF.toInt())
        val title = TextView(this)
        title.text = "بصمتي — شاشة تشخيص"
        title.textSize = 22f
        title.setTextColor(0xFF241B4D.toInt())
        title.setTypeface(null, android.graphics.Typeface.BOLD)
        layout.addView(title)
        val hint = TextView(this)
        hint.text = "لو الشاشة دي ظهرت يبقى البرنامج نفسه سليم، والمشكلة في واجهة العرض. دوس «فتح بصمتي»."
        hint.textSize = 15f
        hint.setTextColor(0xFF4A4270.toInt())
        layout.addView(hint)
        val openBtn = Button(this)
        openBtn.text = "فتح بصمتي"
        openBtn.setOnClickListener {
            CrashGuard.mark(this, "diagnostic-open-app")
            startActivity(Intent().setClassName(this, "dev.dioxus.main.MainActivity"))
        }
        layout.addView(openBtn)
        val clearBtn = Button(this)
        clearBtn.text = "مسح حالة التشغيل والكراش"
        clearBtn.setOnClickListener {
            CrashGuard.clear(this)
            try { File(filesDir, "startup-stages.txt").delete() } catch (_: Throwable) {}
            Toast.makeText(this, "اتمسحت حالة التشغيل", Toast.LENGTH_SHORT).show()
            recreate()
        }
        layout.addView(clearBtn)
        val cacheBtn = Button(this)
        cacheBtn.text = "مسح كاش الواجهة وجلسة البوابة"
        cacheBtn.setOnClickListener {
            try { cacheDir.deleteRecursively() } catch (_: Throwable) {}
            try { android.webkit.WebStorage.getInstance().deleteAllData() } catch (_: Throwable) {}
            try {
                android.webkit.CookieManager.getInstance().removeAllCookies(null)
                android.webkit.CookieManager.getInstance().flush()
            } catch (_: Throwable) {}
            Toast.makeText(this, "اتمسح الكاش والجلسة — بيانات الدخول المحفوظة زي ما هي", Toast.LENGTH_LONG).show()
        }
        layout.addView(cacheBtn)
        val shareBtn = Button(this)
        shareBtn.text = "مشاركة التشخيص"
        shareBtn.setOnClickListener {
            try {
                val send = Intent(Intent.ACTION_SEND)
                send.type = "text/plain"
                send.putExtra(Intent.EXTRA_SUBJECT, "Basmety diagnostics")
                send.putExtra(Intent.EXTRA_TEXT, diagText())
                startActivity(Intent.createChooser(send, "ابعت التشخيص"))
            } catch (_: Throwable) {
                Toast.makeText(this, "المشاركة فشلت", Toast.LENGTH_SHORT).show()
            }
        }
        layout.addView(shareBtn)
        val tv = TextView(this)
        tv.text = diagText()
        tv.textSize = 12f
        tv.setTextColor(0xFF4A4270.toInt())
        tv.setTextIsSelectable(true)
        val scroll = ScrollView(this)
        scroll.addView(tv)
        layout.addView(scroll)
        setContentView(layout)
    }
}
"""


# v2.8.6: WryActivity is rewritten wholesale (not patched) with a
# native-lifecycle guard. Root cause of the crash loop: when
# CrashGuard.checkPrevious() suppressed create() in onCreate, the
# generated activity STILL called native start/resume/destroy, and
# tao destroy() -> ndk_context::release_android_context() asserted
# on a context that was never initialized; a recreated activity in
# the same process likewise re-ran tao create() ->
# initialize_android_context asserted previous.is_none() BEFORE Rust
# main() (where the v2.8.5 claim_app_launch guard lives) ever ran.
# Guard: an instance whose create() was suppressed never touches
# native lifecycle; vendored ndk-context is idempotent as backstop.
WRY_KT = """package dev.dioxus.main

import dev.dioxus.main.RustWebView
import android.annotation.SuppressLint
import android.os.Build
import android.os.Bundle
import android.webkit.WebView
import android.view.KeyEvent
import androidx.appcompat.app.AppCompatActivity
import androidx.activity.OnBackPressedCallback

abstract class WryActivity : AppCompatActivity() {
    private lateinit var mWebView: RustWebView
    open val handleBackNavigation: Boolean = true

    // True when CrashGuard suppressed native startup for THIS instance
    // (previous-crash screen). Such an instance must never call native
    // lifecycle functions: tao destroy() would release an ndk-context
    // that was never initialized and panic (v2.8.6 crash-loop fix).
    private var nativeSuppressed = false

    open fun onWebViewCreate(webView: WebView) {
        CrashGuard.mark(this, "webview-created")
        try { webView.setBackgroundColor(0xFFF6F4FF.toInt()) } catch (_: Throwable) {}
        // v2.9: respect the system font-size setting in the WebView UI.
        try {
            val scale = resources.configuration.fontScale
            webView.settings.textZoom = (scale * 100).toInt().coerceIn(85, 160)
        } catch (_: Throwable) { }
    }

    fun setWebView(webView: RustWebView) {
        mWebView = webView
        onWebViewCreate(webView)
    }

    val version: String
        @SuppressLint("WebViewApiAvailability", "ObsoleteSdkInt")
        get() {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                return WebView.getCurrentWebViewPackage()?.versionName ?: ""
            }
            var webViewPackage = "com.google.android.webview"
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                webViewPackage = "com.android.chrome"
            }
            try {
                @Suppress("DEPRECATION")
                val info = packageManager.getPackageInfo(webViewPackage, 0)
                return info.versionName.toString()
            } catch (ex: Exception) {
                Logger.warn("Unable to get package info for '$webViewPackage'$ex")
            }
            try {
                @Suppress("DEPRECATION")
                val info = packageManager.getPackageInfo("com.android.webview", 0)
                return info.versionName.toString()
            } catch (ex: Exception) {
                Logger.warn("Unable to get package info for 'com.android.webview'$ex")
            }
            return ""
        }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Android 16 (targetSdk 36): predictive back is default and
        // KEYCODE_BACK is no longer dispatched — route back through
        // OnBackPressedDispatcher (WebView history first, else finish).
        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (handleBackNavigation && ::mWebView.isInitialized && mWebView.canGoBack()) {
                    mWebView.goBack()
                } else {
                    isEnabled = false
                    onBackPressedDispatcher.onBackPressed()
                }
            }
        })
        CrashGuard.mark(this, "mainactivity-oncreate")
        if (CrashGuard.checkPrevious(this)) {
            nativeSuppressed = true
            return
        }
        // v2.10.2 black-screen watchdog: light window bg forced, and
        // if no WebView is attached within 6s show Arabic diagnostics
        // on a light screen instead of a silent black window.
        try { window.setBackgroundDrawableResource(android.R.color.white) } catch (_: Throwable) {}
        android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({
            if (!nativeSuppressed && !isFinishing &&
                (!::mWebView.isInitialized || mWebView.parent == null ||
                 !CrashGuard.stages(this).contains("rust-app-render"))) {
                CrashGuard.mark(this, "watchdog-no-webview")
                val tv = android.widget.TextView(this)
                tv.text = "بصمتي ما قدرتش ترسم الواجهة\\nمراحل التشغيل:\\n" + CrashGuard.stages(this) +
                    "\\n\\nاقفل البرنامج وافتحه تاني، ولو فضلت كده ابعت صورة الشاشة دي."
                tv.textSize = 16f
                tv.setTextColor(0xFF241B4D.toInt())
                tv.setBackgroundColor(0xFFF6F4FF.toInt())
                tv.setPadding(56, 72, 56, 56)
                setContentView(tv)
            }
        }, 8000)
        CrashGuard.mark(this, "native-create")
        try {
            create(this)
            CrashGuard.mark(this, "native-create-ok")
        } catch (t: Throwable) {
            // v2.10.1: never rethrow into the system dialog; record
            // Arabic diagnostics and show the crash screen directly
            // (foreground activity, so the launch is allowed).
            nativeSuppressed = true
            val trace = CrashGuard.record(this, Thread.currentThread().name, t)
            try {
                val i = android.content.Intent(this, CrashActivity::class.java)
                i.putExtra("trace", trace)
                startActivity(i)
            } catch (_: Throwable) {}
            finish()
        }
    }

    override fun onStart() {
        super.onStart()
        if (!nativeSuppressed) start()
    }

    override fun onResume() {
        super.onResume()
        try { ShellBridge.start(this) } catch (_: Throwable) {}
        ShellBridge.mainActivity = java.lang.ref.WeakReference(this)
        try { ShellBridge.onMainResume(this) } catch (_: Throwable) {}
        if (!nativeSuppressed) resume()
    }

    override fun onPause() {
        super.onPause()
        if (!nativeSuppressed) pause()
    }

    override fun onStop() {
        super.onStop()
        if (!nativeSuppressed) stop()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (!nativeSuppressed) focus(hasFocus)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        if (!nativeSuppressed) save()
    }

    override fun onDestroy() {
        super.onDestroy()
        if (!nativeSuppressed) {
            destroy()
            onActivityDestroy()
        }
    }

    override fun onLowMemory() {
        super.onLowMemory()
        if (!nativeSuppressed) memory()
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent?): Boolean {
        if (handleBackNavigation && keyCode == KeyEvent.KEYCODE_BACK &&
            ::mWebView.isInitialized && mWebView.canGoBack()) {
            mWebView.goBack()
            return true
        }
        return super.onKeyDown(keyCode, event)
    }

    fun getAppClass(name: String): Class<*> {
        return Class.forName(name)
    }

    companion object {
        init {
            System.loadLibrary("dioxusmain")
        }
    }

    private external fun create(activity: WryActivity)
    private external fun start()
    private external fun resume()
    private external fun pause()
    private external fun stop()
    private external fun save()
    private external fun destroy()
    private external fun onActivityDestroy()
    private external fun memory()
    private external fun focus(focus: Boolean)

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        try { ShellBridge.writePermStatus(this) } catch (_: Throwable) {}
    }
}
"""


BUILD_CONFIG = f"""package com.ahmed.basmety;
public final class BuildConfig {{
    public static final boolean DEBUG = false;
    public static final String APPLICATION_ID = "com.ahmed.basmety";
    public static final String BUILD_TYPE = "release";
    public static final int VERSION_CODE = {VERSION_CODE};
    public static final String VERSION_NAME = "{VERSION_NAME}";
}}
"""


def main():
    os.environ["PATH"] = os.path.join(HOME, "workspace/tools/jdk17/bin") + ":" + os.environ["PATH"]
    os.environ["JAVA_HOME"] = os.path.join(HOME, "workspace/tools/jdk17")
    if os.path.isdir(WORK):
        shutil.rmtree(WORK)
    os.makedirs(WORK)
    # patch generated project (name/icons) like build-apk.py did
    subprocess.run([sys.executable, "-c",
                    "import importlib.util; s=importlib.util.spec_from_file_location('b',"
                    f"'{PROJECT}/build-apk.py'); m=importlib.util.module_from_spec(s);"
                    "s.loader.exec_module(m); m.patch_generated()"], check=True)


    # crash-capture shell additions + hook into generated WryActivity
    kotlin_dir = os.path.join(GEN, "app/src/main/kotlin/dev/dioxus/main")
    with open(os.path.join(kotlin_dir, "CrashGuard.kt"), "w") as f:
        f.write(CRASH_KT)
    # Phase 2+3+4 shell bridge (portal, alarms, updater, requests, salary, export) — source
    # of truth in shell/BasmetyShell.kt, copied into the generated shell.
    shutil.copy(os.path.join(PROJECT, "shell/BasmetyShell.kt"),
                os.path.join(kotlin_dir, "BasmetyShell.kt"))
    # Portal extraction script + holidays as APK assets (Ahmed's own
    # proven reader; PortalActivity loads it from assets).
    gen_assets = os.path.join(GEN, "app/src/main/assets")
    os.makedirs(gen_assets, exist_ok=True)
    for asset in ("browser_extract.js", "egypt_holidays.json", "requests_bridge.js", "salary_bridge.js"):
        shutil.copy(os.path.join(PROJECT, "assets", asset),
                    os.path.join(gen_assets, asset))
    wry = os.path.join(kotlin_dir, "WryActivity.kt")
    with open(wry, "w") as f:
        f.write(WRY_KT)
    paths = download_deps()
    jars, res_dirs, lib_packages = extract_aars(paths)
    app_res = os.path.join(GEN, "app/src/main/res")
    # adaptive-icon background colour referenced by the Kotlin icons
    # v2.8.6: light window background so app open / portal entry never
    # flashes black (Ahmed complaint).
    with open(os.path.join(app_res, "values/styles.xml"), "w") as f:
        f.write("""<resources>
    <style name="AppTheme" parent="@style/Theme.AppCompat.Light.NoActionBar">
        <item name="android:windowBackground">@drawable/basmety_splash</item>
        <item name="android:statusBarColor">#F6F4FF</item>
        <item name="android:navigationBarColor">#F6F4FF</item>
        <item name="android:windowLightStatusBar">true</item>
    </style>
</resources>
""")
    colors = os.path.join(app_res, "values/colors.xml")
    cc = open(colors).read()
    if "ic_launcher_background" not in cc:
        cc = cc.replace("</resources>",
            '    <color name="ic_launcher_background">#1B0B38</color>\n</resources>')
        open(colors, "w").write(cc)
    # file_paths for FileProvider
    with open(os.path.join(app_res, "xml/file_paths.xml"), "w") as f:
        f.write(FILE_PATHS)
    # v2.9.0 Basmety-identity splash: light brand background + centred
    # launcher mark, shown by the window before the WebView paints —
    # no black/white flash on open.
    os.makedirs(os.path.join(app_res, "drawable"), exist_ok=True)
    with open(os.path.join(app_res, "drawable/basmety_splash.xml"), "w") as f:
        f.write("""<?xml version="1.0" encoding="utf-8"?>
<layer-list xmlns:android="http://schemas.android.com/apk/res/android">
    <item><shape android:shape="rectangle"><solid android:color="#F6F4FF" /></shape></item>
    <item android:width="160dp" android:height="160dp" android:gravity="center">
        <bitmap android:src="@mipmap/ic_launcher" android:gravity="center" />
    </item>
</layer-list>
""")
    # v2.7.0 home-screen widget resources
    for sub, name, content in (
        ("layout", "widget_basmety.xml", WIDGET_LAYOUT),
        ("layout", "widget_basmety_short.xml", WIDGET_LAYOUT_SHORT),
        ("layout", "widget_basmety_compact.xml", WIDGET_LAYOUT_COMPACT),
        ("layout", "widget_basmety_quick.xml", WIDGET_LAYOUT_QUICK),
        ("layout", "widget_basmety_quick_short.xml", WIDGET_LAYOUT_QUICK_SHORT),
        ("layout", "widget_basmety_punch.xml", WIDGET_LAYOUT_PUNCH),
        ("layout", "widget_basmety_punch_short.xml", WIDGET_LAYOUT_PUNCH_SHORT),
        ("layout", "widget_basmety_punch_compact.xml", WIDGET_LAYOUT_PUNCH_COMPACT),
        ("xml", "widget_basmety_info.xml", WIDGET_INFO),
        ("xml", "widget_basmety_punch_info.xml", WIDGET_INFO_PUNCH),
        ("drawable", "widget_bg.xml", WIDGET_BG),
        ("drawable", "widget_bg_today.xml", WIDGET_BG_TODAY),
        ("drawable", "widget_btn_bg.xml", WIDGET_BTN_BG),
        ("drawable", "widget_btn_punch_bg.xml", WIDGET_BTN_PUNCH_BG),
        ("drawable", "widget_btn_done_bg.xml", WIDGET_BTN_DONE_BG),
        ("drawable", "widget_badge_bg.xml", WIDGET_BADGE_BG),
        ("drawable", "widget_chip_bg.xml", WIDGET_CHIP_BG),
        ("font", "basmety_kufi.xml", WIDGET_FONT),
        ("values", "basmety_widget_strings.xml",
         '<?xml version="1.0" encoding="utf-8"?>\n<resources>\n'
         '    <string name="widget_desc">حالة يومك وأذوناتك وطلباتك من الشاشة الرئيسية — قابل للتكبير والتصغير وتغيير المحتوى</string>\n'
         '    <string name="widget_desc_punch">سجّل دخولك وخروجك يدويًا من الشاشة الرئيسية من غير ما تفتح التطبيق — بصمة محلية مش بتتبعت للبوابة</string>\n'
         '</resources>\n'),
    ):
        os.makedirs(os.path.join(app_res, sub), exist_ok=True)
        with open(os.path.join(app_res, sub, name), "w") as f:
            f.write(content)

    # subset Noto Kufi Arabic (OFL) for widget text; ~76KB each
    os.makedirs(os.path.join(app_res, "font"), exist_ok=True)
    for _f in ("basmety_kufi_regular.ttf", "basmety_kufi_bold.ttf"):
        shutil.copy(os.path.join(PROJECT, "assets/widget-font", _f),
                    os.path.join(app_res, "font", _f))
    # 1) aapt2 compile + link
    compiled = []
    for i, res in enumerate([app_res] + res_dirs):
        out_zip = os.path.join(WORK, f"res-{i}.zip")
        run([os.path.join(BT, "aapt2"), "compile", "--dir", res, "-o", out_zip])
        compiled.append(out_zip)
    manifest = os.path.join(WORK, "AndroidManifest.xml")
    with open(manifest, "w") as f:
        f.write(MANIFEST)
    gen_dir = os.path.join(WORK, "gen")
    os.makedirs(gen_dir)
    base_apk = os.path.join(WORK, "base.apk")
    run([os.path.join(BT, "aapt2"), "link", "-o", base_apk, "-I", AJAR,
         "--manifest", manifest, "--java", gen_dir,
         "--auto-add-overlay",
         "--min-sdk-version", "26", "--target-sdk-version", "35",
         "--version-code", str(VERSION_CODE), "--version-name", VERSION_NAME,
         # aapt2 emits keep rules for manifest entry points + resources
         "--proguard", os.path.join(WORK, "aapt-rules.txt"),
         # CRASH FIX (v2.0.0 launch crash): AndroidX library classes
         # reference their own R classes (androidx.appcompat.R$styleable
         # etc.). AGP generates an R.java per library package; raw aapt2
         # only generated com.ahmed.basmety.R, so AppCompatActivity died
         # with NoClassDefFoundError on launch. --extra-packages makes
         # aapt2 emit the same R.java under every library package name.
         "--extra-packages", ":".join(lib_packages)] + compiled)

    # 2) kotlinc the Dioxus shell + javac R/BuildConfig
    bc_dir = os.path.join(gen_dir, "com/ahmed/basmety")
    os.makedirs(bc_dir, exist_ok=True)
    with open(os.path.join(bc_dir, "BuildConfig.java"), "w") as f:
        f.write(BUILD_CONFIG)
    classes = os.path.join(WORK, "classes")
    os.makedirs(classes)
    kotlin_stdlib = os.path.join(KOTLIN_DEPS, "kotlin-stdlib.jar")
    cp = ":".join(jars + [kotlin_stdlib, AJAR])
    sources = []
    for root, _d, files in os.walk(os.path.join(GEN, "app/src/main/kotlin")):
        sources += [os.path.join(root, f) for f in files if f.endswith(".kt")]
    for root, _d, files in os.walk(gen_dir):
        sources += [os.path.join(root, f) for f in files if f.endswith(".java")]
    src_list = os.path.join(WORK, "sources.txt")
    with open(src_list, "w") as f:
        f.write("\n".join(sources))
    compiler_cp = ":".join(os.path.join(KOTLIN_DEPS, j) for j in [
        "kotlin-compiler-embeddable.jar", "kotlin-stdlib.jar", "trove4j.jar",
        "org.jetbrains.kotlinx_kotlinx-coroutines-core-jvm_1.7.3.jar",
        "org.jetbrains_annotations_13.0.jar"])
    run([JAVA, "-Xmx2g", "-cp", compiler_cp,
         "org.jetbrains.kotlin.cli.jvm.K2JVMCompiler",
         "-cp", cp, "-jvm-target", "1.8", "-d", classes, "@" + src_list])
    java_sources = [s for s in sources if s.endswith(".java")]
    run([JAVAC, "-source", "8", "-target", "8", "-cp", AJAR,
         "-d", classes] + java_sources)
    classes_jar = os.path.join(WORK, "classes.jar")
    run([JAR, "cf", classes_jar, "-C", classes, "."])

    # 3) d8
    dex_dir = os.path.join(WORK, "dex")
    os.makedirs(dex_dir)
    # kotlinx-coroutines: lifecycle/fragment reference
    # kotlinx.coroutines.flow.* types; without the jars the dex
    # missing-class check reports 4 referenced-but-undefined classes
    # (pre-existing in v2.0.2). Include core+android so the check is 0.
    coroutines = [os.path.join(KOTLIN_DEPS, j) for j in (
        "org.jetbrains.kotlinx_kotlinx-coroutines-core-jvm_1.7.3.jar",
        "org.jetbrains.kotlinx_kotlinx-coroutines-android_1.7.3.jar",
        "org.jetbrains_annotations_13.0.jar")]
    dex_inputs = [classes_jar, kotlin_stdlib] + jars + coroutines
    if USE_R8:
        # R8 (in build-tools' d8.jar) replaces plain d8: shrinking +
        # obfuscation + optimisation of the Kotlin/AndroidX shell.
        # Keep rules = project proguard-rules.pro + aapt2 manifest/
        # resource keeps + each AAR's consumer proguard.txt + Wry's own
        # proguard-wry.pro. Mapping saved next to the APK for
        # deobfuscating crash-screen traces. --no-r8 falls back to d8.
        rules = os.path.join(WORK, "r8-rules.pro")
        with open(rules, "w") as out:
            out.write(open(os.path.join(PROJECT, "proguard-rules.pro")).read())
            out.write("\n# --- aapt2 manifest/resource keeps ---\n")
            out.write(open(os.path.join(WORK, "aapt-rules.txt")).read())
            wry_pro = os.path.join(kotlin_dir, "proguard-wry.pro")
            if os.path.exists(wry_pro):
                out.write("\n# --- Dioxus/Wry keeps ---\n")
                wry_rules = open(wry_pro).read()
                # Wry's blanket `-keep class dev.dioxus.main.*` preserves
                # EVERY shell class name, defeating obfuscation of our
                # own shell (ShellBridge etc.). Our proguard-rules.pro
                # already keeps native-method holders by name, so drop
                # the blanket block, keep the specific Wry keeps.
                wry_rules = wry_rules.replace(
                    "-keep class dev.dioxus.main.* {\n  native <methods>;\n}\n", "")
                out.write(wry_rules)
            for root, _d, files in os.walk(os.path.join(WORK, "aar")):
                if "proguard.txt" in files:
                    out.write(f"\n# --- consumer rules: {os.path.basename(root)} ---\n")
                    out.write(open(os.path.join(root, "proguard.txt")).read())
        mapping = os.path.join(PROJECT, f"mapping-v{VERSION_NAME}.txt")
        run([JAVA, "-Xmx2g", "-cp", os.path.join(BT, "lib/d8.jar"),
             "com.android.tools.r8.R8", "--release", "--lib", AJAR,
             "--min-api", "26", "--pg-conf", rules,
             "--pg-map-output", mapping,
             "--output", dex_dir] + dex_inputs)
        print(f"R8 mapping -> {mapping}")
    else:
        run([os.path.join(BT, "d8"), "--lib", AJAR, "--min-api", "26",
             "--output", dex_dir] + dex_inputs)

    # 4) package dex + native libs + assets
    unsigned = os.path.join(WORK, "unsigned.apk")
    shutil.copy(base_apk, unsigned)
    with zipfile.ZipFile(unsigned, "a", zipfile.ZIP_DEFLATED) as z:
        for f in sorted(os.listdir(dex_dir)):
            z.write(os.path.join(dex_dir, f), f)
        jni = os.path.join(GEN, "app/src/main/jniLibs")
        for root, _d, files in os.walk(jni):
            for f in files:
                full = os.path.join(root, f)
                arc = "lib/" + os.path.relpath(full, jni)
                # native libs stored uncompressed for direct mmap loading
                z.write(full, arc, compress_type=zipfile.ZIP_STORED)
        # v2.10.1: kotlinx-coroutines finds its Android Main
        # dispatcher via META-INF/services; manual packaging dropped
        # it, which can crash lifecycle/coroutine startup.
        z.writestr("META-INF/services/kotlinx.coroutines.internal.MainDispatcherFactory",
                   "kotlinx.coroutines.android.AndroidDispatcherFactory\n")
        z.writestr("META-INF/services/kotlinx.coroutines.CoroutineExceptionHandler",
                   "kotlinx.coroutines.android.AndroidExceptionPreHandler\n")
        assets = os.path.join(GEN, "app/src/main/assets")
        for root, _d, files in os.walk(assets):
            for f in files:
                full = os.path.join(root, f)
                z.write(full, "assets/" + os.path.relpath(full, assets))

    # 5) align + sign
    aligned = os.path.join(WORK, "aligned.apk")
    run([os.path.join(BT, "zipalign"), "-f", "-p", "4", unsigned, aligned])
    pwd = ""
    for line in open(SIGNING_TXT):
        if line.startswith("Store/Key password:"):
            pwd = line.split(":", 1)[1].strip()
    if not pwd:
        sys.exit("keystore password not found")
    env = dict(os.environ, JAVA_HOME=os.path.join(HOME, "workspace/tools/jdk17"),
               KS_PASS=pwd)
    run([os.path.join(BT, "apksigner"), "sign", "--ks", KEYSTORE,
         "--ks-key-alias", "basmety", "--ks-pass", "env:KS_PASS",
         "--key-pass", "env:KS_PASS", "--out", OUT_APK, aligned], env=env)
    print(f"DONE {OUT_APK} {os.path.getsize(OUT_APK)} bytes")


if __name__ == "__main__":
    main()
