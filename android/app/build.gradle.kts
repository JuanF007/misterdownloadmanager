import java.io.File
import java.net.URI
import java.security.MessageDigest
import java.util.Properties
import java.util.zip.ZipFile

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val repoRoot: File = rootProject.projectDir.parentFile

/**
 * The app's versionName: the workspace's version, Cargo.toml's first `version = ` line (its
 * `[workspace.package]` one: `0.6.0-pre.1` on main between releases, `0.6.0` for the release;
 * tools/release/version.py checks its format, and its display form is the line as it is).
 * `-Pmdm.versionName` (tools/android/build-android.mjs `--version-name`) is for exceptions only,
 * and must name the same release (X.Y.Z): no build claims another version.
 */
val cargoVersion: String = repoRoot.resolve("Cargo.toml").readLines()
    .first { it.trim().startsWith("version = ") }
    .substringAfter('"').substringBefore('"')
val mdmVersion: String = (findProperty("mdm.versionName") as String?)?.takeIf { it.isNotBlank() }
    ?.also {
        if (it.substringBefore('-') != cargoVersion.substringBefore('-')) {
            throw GradleException(
                "-Pmdm.versionName=$it isn't a build of $cargoVersion (Cargo.toml): its X.Y.Z must be " +
                    cargoVersion.substringBefore('-'),
            )
        }
    }
    ?: cargoVersion

/** A release build: its versionCode must come from git, and its signing may be required. */
val releasing: Boolean = gradle.startParameter.taskNames.any { it.contains("Release", ignoreCase = true) }

/**
 * The versionCode, derived from git and nothing else: the minutes from 2026-01-01 00:00 UTC to
 * the committer time of the commit built. The same commit gives the same code on every machine
 * and in CI, with nothing to bump; a later commit gives a higher one. Not the commit count: a
 * pull request's branch counts all its commits and its squash merge on main counts one, so a
 * build from a branch could outnumber main's next ones, and Google Play refuses a code lower
 * than one it has. tools/android/build-android.mjs reads git and passes `-Pmdm.versionCode`; a
 * build without it (Android Studio) asks git itself. A release build without git won't guess.
 */
val mdmVersionCode: Int = run {
    val epoch = 1_767_225_600L // 2026-01-01T00:00:00Z
    val fromProperty = (findProperty("mdm.versionCode") as String?)?.toIntOrNull()
    val committed: Long? = if (fromProperty != null) null else runCatching {
        providers.exec {
            workingDir = repoRoot
            commandLine("git", "log", "-1", "--format=%ct", "HEAD")
        }.standardOutput.asText.get().trim().toLong()
    }.getOrNull()
    when {
        fromProperty != null -> fromProperty
        committed != null -> ((committed - epoch) / 60).toInt()
        releasing -> throw GradleException(
            "versionCode: git's history isn't there (git log failed), and a release build won't " +
                "guess one. Build from a git checkout, or pass -Pmdm.versionCode=<n>.",
        )
        else -> 1
    }.also { check(it in 1..2_100_000_000) { "versionCode $it is outside Android's range" } }
}

/**
 * Release signing: the properties file `MDM_ANDROID_KEYSTORE_PROPS` names (storeFile,
 * storePassword, keyAlias, keyPassword), kept outside the repository beside the key it points
 * to (android/RELEASING.md). Without it a release build is unsigned (CI's), never signed with
 * the debug key; `-Pmdm.requireSigning=true` (the release script's) makes that an error.
 */
val releaseKeystore: Properties? = System.getenv("MDM_ANDROID_KEYSTORE_PROPS")
    ?.takeIf { it.isNotBlank() }
    ?.let { File(it) }
    ?.let { file ->
        check(file.isFile) { "MDM_ANDROID_KEYSTORE_PROPS names $file, which isn't there" }
        Properties().apply {
            file.inputStream().use { load(it) }
            listOf("storeFile", "storePassword", "keyAlias", "keyPassword").forEach { key ->
                check(!getProperty(key).isNullOrBlank()) { "$file has no $key" }
            }
            // A storeFile may be given relative to the properties file.
            val store = File(getProperty("storeFile")).let { if (it.isAbsolute) it else File(file.parentFile, it.path) }
            check(store.isFile) { "the keystore $store (storeFile in $file) isn't there" }
            setProperty("storeFile", store.path)
        }
    }
if (releasing && releaseKeystore == null && (findProperty("mdm.requireSigning") as String?) == "true") {
    throw GradleException("mdm.requireSigning: MDM_ANDROID_KEYSTORE_PROPS isn't set (android/RELEASING.md)")
}

/** The ABIs libmdm.so is built for: `-Pmdm.abis=arm64-v8a,armeabi-v7a,x86_64` (arm64 alone by default). */
val abis: List<String> = (findProperty("mdm.abis") as String? ?: "arm64-v8a").split(',').map(String::trim)

/** Rust's target for each ABI. */
val rustTriple = mapOf(
    "arm64-v8a" to "aarch64-linux-android",
    "armeabi-v7a" to "armv7-linux-androideabi",
    "x86_64" to "x86_64-linux-android",
)

/** rustls-platform-verifier's Android component must be the version Cargo.lock has. */
val verifierVersion: String = repoRoot.resolve("Cargo.lock").readLines().let { lines ->
    val at = lines.indexOfFirst { it.trim() == "name = \"rustls-platform-verifier-android\"" }
    check(at >= 0) { "rustls-platform-verifier-android isn't in Cargo.lock" }
    lines.drop(at + 1).first { it.trim().startsWith("version = ") }.substringAfter('"').substringBefore('"')
}

/**
 * The app's two editions, and the one place they differ here (the Rust side's is
 * crates/app/src/edition.rs):
 * - `full`, for GitHub and F-Droid: everything; MDM installs and updates yt-dlp itself;
 * - `play`, for Google Play: libmdm.so built with the `play` feature (no YouTube, no updating
 *   itself or its helpers from outside Play), with yt-dlp in the APK, frozen at the version
 *   pinned below (`bundleYtDlp`) and updated only with the app.
 * Both carry the helper programs (Python, QuickJS, MDM's own ffmpeg). `full` updates itself from
 * GitHub: its code is in src/full (SelfUpdate.kt), and libmdm.so leaves its part and its texts out
 * with the `play` feature.
 */
data class Edition(val cargoFeatures: List<String>, val bundledYtDlp: Boolean)

val editions = mapOf(
    "full" to Edition(cargoFeatures = emptyList(), bundledYtDlp = false),
    "play" to Edition(cargoFeatures = listOf("play"), bundledYtDlp = true),
)

android {
    namespace = "com.misterdownloadmanager.android"
    compileSdk = 36
    // The NDK cargo-ndk builds libmdm.so with; AGP strips the libraries with its tools.
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "com.misterdownloadmanager.android"
        minSdk = 26
        targetSdk = 36
        versionCode = mdmVersionCode
        versionName = mdmVersion
        ndk { abiFilters += abis }
    }

    flavorDimensions += "edition"
    productFlavors {
        editions.keys.forEach { name ->
            create(name) { dimension = "edition" }
        }
    }

    signingConfigs {
        releaseKeystore?.let { props ->
            create("release") {
                storeFile = File(props.getProperty("storeFile"))
                storePassword = props.getProperty("storePassword")
                keyAlias = props.getProperty("keyAlias")
                keyPassword = props.getProperty("keyPassword")
                // APK Signature Scheme v2 and v3, and v1 (JAR signing) too: Android 7 and later
                // need only v2, but some package installers still read only v1.
                enableV1Signing = true
                enableV2Signing = true
                enableV3Signing = true
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // The maintainer's release key when MDM_ANDROID_KEYSTORE_PROPS names it (also
            // Google Play's upload key); unsigned otherwise, never the debug key.
            signingConfig = if (releaseKeystore != null) signingConfigs.getByName("release") else null
        }
        debug {
            applicationIdSuffix = ".debug"
        }
    }

    // No APK split per ABI: an APK carries every ABI it is built for (`mdm.abis`), so a release's
    // full edition is one universal APK, the only one GitHub and the website offer. Google Play
    // makes each phone's own APK from the AAB itself.

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        // GameActivity's own glue is android-activity's (crates/android): no prefab C++ layer.
        prefab = false
        // BuildConfig.DEBUG: MainActivity's smoke-test extra, in debug builds only.
        buildConfig = true
    }

    sourceSets {
        getByName("main") {
            // 7-Zip, built from its source (build7zip, below), in both editions.
            jniLibs.srcDir(layout.buildDirectory.dir("generated/sevenZipJniLibs"))
            // yt-dlp's Python and QuickJS (unpackHelpers, below), in both editions.
            jniLibs.srcDir(layout.buildDirectory.dir("generated/helperJniLibs"))
            // MDM's own ffmpeg (slimFfmpeg, below), in both editions.
            jniLibs.srcDir(layout.buildDirectory.dir("generated/ffmpegJniLibs"))
            // The licences the app carries (noticeAssets, build7zip and slimFfmpeg, below).
            assets.srcDir(layout.buildDirectory.dir("generated/noticeAssets"))
            assets.srcDir(layout.buildDirectory.dir("generated/sevenZipAssets"))
            assets.srcDir(layout.buildDirectory.dir("generated/ffmpegAssets"))
        }
        editions.forEach { (name, edition) ->
            getByName(name) {
                // libmdm.so as this edition builds it (cargoBuild<Edition>, below).
                jniLibs.srcDir(layout.buildDirectory.dir("generated/rust/$name"))
                // The frozen yt-dlp (bundleYtDlp, below).
                if (edition.bundledYtDlp) jniLibs.srcDir(layout.buildDirectory.dir("generated/ytdlpJniLibs"))
            }
        }
    }

    packaging {
        // The helper programs (python, ffmpeg, ffprobe, 7zz) are executables packed as lib*.so:
        // they must be extracted to nativeLibraryDir to run (Android 10+ runs no file the app
        // writes itself).
        jniLibs {
            useLegacyPackaging = true
            // Zips under a library's name (the helpers' files), not programs: nothing to strip.
            keepDebugSymbols += "**/*.zip.so"
        }
    }
}

kotlin {
    compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) }
}

dependencies {
    // The activity the app draws in (android-activity's `game-activity` backend): its version is
    // the one android-activity supports (its README).
    implementation("androidx.games:games-activity:4.4.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.core:core-ktx:1.17.0")
    // The phone's browser (BrowserActivity): WebView's newer calls where the phone's WebView has
    // them (private tabs' own profile, the cosmetic filter's document-start script, dark pages),
    // and WebView's start out of the main thread's way (BrowserStart: startUpWebView, 1.18).
    implementation("androidx.webkit:webkit:1.18.0")
    implementation("org.rustls:rustls-platform-verifier:$verifierVersion")
    // The launch's state machine (StartupMachine) on the JVM, with no phone: StartupMachineTest.
    testImplementation("junit:junit:4.13.2")
}

/** `full` → `Full`, as AGP names a flavor's tasks. */
fun String.cap() = replaceFirstChar(Char::uppercase)

// libmdm.so from crates/android, built with cargo-ndk for each edition with its features, before
// its native libraries are merged. `-Pmdm.cargoProfile=dev` builds a quicker, larger one;
// `-Pmdm.skipCargo=true` uses what an earlier build left in build/generated/rust/<edition>.
val cargoProfile: String = findProperty("mdm.cargoProfile") as String? ?: "release"
editions.forEach { (name, edition) ->
    val cargo = tasks.register<Exec>("cargoBuild${name.cap()}") {
        group = "build"
        description = "Builds libmdm.so (crates/android, the $name edition) for ${abis.joinToString()} with cargo-ndk"
        workingDir = repoRoot
        val out = layout.buildDirectory.dir("generated/rust/$name").get().asFile
        // libmdm.so needs libc++_shared.so (BoringSSL is C++): copied beside it.
        val args = mutableListOf("cargo", "ndk", "--platform", "26", "--link-libcxx-shared")
        abis.forEach { args += listOf("-t", it) }
        args += listOf("-o", out.path, "build", "-p", "mdm-android")
        if (edition.cargoFeatures.isNotEmpty()) args += listOf("--features", edition.cargoFeatures.joinToString(","))
        if (cargoProfile == "release") args += "--release" else args += listOf("--profile", cargoProfile)
        // Windows: cargo-ndk names the NDK's compilers without their .exe (CC_<target>, enough
        // for the cc crate), and CMake refuses that path when BoringSSL's build (btls-sys) hands
        // it on as CMAKE_C_COMPILER, as clang-sys does for CLANG_PATH. The same compilers with
        // their .exe, over cargo-ndk's.
        if (System.getProperty("os.name").startsWith("Windows")) {
            // The canonical path (no 8.3 short names), as the NDK's CMake toolchain names its
            // compilers: any other spelling of them makes BoringSSL's second CMake run (its
            // crypto target after ssl) see "changed" compilers, wipe its cache and configure
            // for Windows.
            val ndkBin = androidComponents.sdkComponents.ndkDirectory.get()
                .dir("toolchains/llvm/prebuilt/windows-x86_64/bin").asFile.canonicalPath.replace('\\', '/')
            // cargo-ndk sets CC_aarch64-linux-android (the triple as it is), which build scripts
            // read before CC_aarch64_linux_android: both forms.
            // CLANG_PATH too (bindgen's clang-sys, which finds clang's own headers through it).
            args += listOf("--config", "env.CLANG_PATH.value='$ndkBin/clang.exe'", "--config", "env.CLANG_PATH.force=true")
            abis.mapNotNull { rustTriple[it] }.forEach { triple ->
                listOf(triple, triple.replace('-', '_')).forEach { key ->
                    listOf("CC" to "clang.exe", "CXX" to "clang++.exe").forEach { (tool, exe) ->
                        args += listOf("--config", "env.${tool}_$key.value='$ndkBin/$exe'", "--config", "env.${tool}_$key.force=true")
                    }
                }
            }
        }
        // Each edition in its own target folder: their features differ, and one build mustn't
        // leave its libmdm.so for the other. Under CARGO_TARGET_DIR when it is set (a build
        // folder outside the checkout), else under the repository's target/.
        val targetBase = System.getenv("CARGO_TARGET_DIR")?.takeIf { it.isNotBlank() }?.let(::File)
            ?: repoRoot.resolve("target")
        environment("CARGO_TARGET_DIR", targetBase.resolve("android-$name").path)
        commandLine(args)
        onlyIf { (findProperty("mdm.skipCargo") as String?) != "true" }
    }
    tasks.matching {
        it.name.startsWith("merge${name.cap()}") && it.name.endsWith("JniLibFolders")
    }.configureEach { dependsOn(cargo) }
}

// The helper programs video downloads need, as youtubedl-android (GPL-3.0) builds them for
// Android: Python 3.12 (libpython.so, its standard library in libpython.zip.so) and QuickJS
// (libqjs.so). Only their native files are taken, not the library's Java code: the core runs them
// itself (crates/tools/src/android.rs). In both editions. ffmpeg is MDM's own (slimFfmpeg, below).
val helpers: Configuration by configurations.creating { isTransitive = false }
dependencies {
    helpers("io.github.junkfood02.youtubedl-android:library:0.18.1@aar")
}
val unpackHelpers by tasks.registering(Sync::class) {
    description = "Takes the helper programs' native files out of the youtubedl-android AAR"
    from(provider { helpers.files.map { zipTree(it) } }) {
        include("jni/**")
        exclude("**/libaria2c*")
        eachFile { path = path.removePrefix("jni/") }
    }
    includeEmptyDirs = false
    into(layout.buildDirectory.dir("generated/helperJniLibs"))
}

// MDM's own ffmpeg (#2349): ffmpeg built with only what MDM uses, from the same recipe as
// Windows' (tools/ffmpeg/build.sh android-<abi>, tools/ffmpeg/components.txt). Each ABI's zip
// holds lib/<abi>/: the programs as libffmpeg.so and libffprobe.so (Android installs them into
// nativeLibraryDir, where it lets them run) and their libraries (libavcodec.so...), with no zip
// inside to unpack again on the phone; and licenses/, carried in the APK's assets. The zips come
// from the folder `-Pmdm.ffmpeg=<dir>` or MDM_ANDROID_FFMPEG names (CI's, from
// .github/actions/ffmpeg-android: `<dir>/<abi>/mdm-ffmpeg-*-android-<abi>.zip`, any depth), else
// are built here (Linux and macOS, with build.sh's tools). Each must be this checkout's recipe:
// its recipe.sha256 is checked against tools/ffmpeg's own files.
val ffmpegRecipe: String = run {
    val md = MessageDigest.getInstance("SHA-256")
    listOf("build.sh", "components.txt").forEach { name ->
        md.update(repoRoot.resolve("tools/ffmpeg/$name").readBytes().filter { it != '\r'.code.toByte() }.toByteArray())
    }
    md.digest().joinToString("") { "%02x".format(it) }
}
val ffmpegZips: File? = ((findProperty("mdm.ffmpeg") as String?)?.takeIf { it.isNotBlank() }
    ?: System.getenv("MDM_ANDROID_FFMPEG")?.takeIf { it.isNotBlank() })?.let(::File)
val slimFfmpeg by tasks.registering {
    description = "Puts MDM's own ffmpeg (tools/ffmpeg/build.sh) in each ABI's libraries"
    val out = layout.buildDirectory.dir("generated/ffmpegJniLibs")
    val notices = layout.buildDirectory.dir("generated/ffmpegAssets/licenses/ffmpeg")
    val built = layout.buildDirectory.dir("ffmpeg")
    val recipe = repoRoot.resolve("tools/ffmpeg")
    outputs.dir(out)
    outputs.dir(notices)
    inputs.property("abis", abis)
    inputs.property("recipe", ffmpegRecipe)
    inputs.property("zips", ffmpegZips?.path ?: "")
    doLast {
        /** The zip's recipe.sha256, or null when it has none. */
        fun recipeOf(zip: File): String? = ZipFile(zip).use { z ->
            z.entries().asSequence().firstOrNull { it.name.endsWith("/recipe.sha256") }
                ?.let { z.getInputStream(it).bufferedReader().readText().trim() }
        }
        fun zipsIn(dir: File, abi: String): List<File> = dir.walkTopDown()
            .filter { it.isFile && it.name.startsWith("mdm-ffmpeg-") && it.name.endsWith("-android-$abi.zip") }
            .toList()
        val jni = out.get().asFile.apply { deleteRecursively(); mkdirs() }
        val notes = notices.get().asFile.apply { deleteRecursively(); mkdirs() }
        val os = System.getProperty("os.name")
        abis.forEach { abi ->
            val given = ffmpegZips?.let { dir ->
                check(dir.isDirectory) { "mdm.ffmpeg / MDM_ANDROID_FFMPEG: no folder $dir" }
                val found = zipsIn(dir, abi)
                found.firstOrNull { recipeOf(it) == ffmpegRecipe } ?: throw GradleException(
                    if (found.isEmpty()) "no mdm-ffmpeg-*-android-$abi.zip in $dir"
                    else "${found.joinToString { it.name }} in $dir: built from another recipe than this " +
                        "checkout's tools/ffmpeg (recipe $ffmpegRecipe); build it again or take CI's for this commit",
                )
            }
            val zip = given ?: run {
                val cache = built.get().dir("out/$abi").asFile
                zipsIn(cache, abi).firstOrNull { recipeOf(it) == ffmpegRecipe } ?: run {
                    if (os.startsWith("Windows")) {
                        throw GradleException(
                            "MDM's ffmpeg for Android is built on Linux or macOS (tools/ffmpeg/build.sh " +
                                "android-$abi): pass its zips' folder with -Pmdm.ffmpeg=<dir> (or " +
                                "MDM_ANDROID_FFMPEG), e.g. CI's ffmpeg-android-$abi artifact of this commit " +
                                "(android/README.md)",
                        )
                    }
                    cache.deleteRecursively()
                    val work = built.get().dir("work-$abi").asFile
                    val building = providers.exec {
                        isIgnoreExitValue = true
                        environment("ANDROID_NDK_ROOT", androidComponents.sdkComponents.ndkDirectory.get().asFile.path)
                        environment("WORK", work.path)
                        System.getenv("CARGO_BUILD_JOBS")?.let { environment("JOBS", it) }
                        commandLine("bash", recipe.resolve("build.sh").path, "android-$abi", cache.path)
                    }
                    val result = building.result.get().exitValue
                    work.deleteRecursively()
                    check(result == 0) {
                        "tools/ffmpeg/build.sh android-$abi failed:\n" + building.standardError.asText.get().takeLast(8000)
                    }
                    zipsIn(cache, abi).single()
                }
            }
            logger.lifecycle("ffmpeg for $abi: ${zip.name} (${zip.length()} bytes)")
            ZipFile(zip).use { z ->
                z.entries().asSequence().filter { !it.isDirectory }.forEach { e ->
                    val parts = e.name.split('/')
                    val into = when {
                        parts.size == 4 && parts[1] == "lib" && parts[2] == abi && parts[3].endsWith(".so") ->
                            File(jni, "$abi/${parts[3]}")
                        parts.size == 3 && parts[1] == "licenses" -> File(notes, parts[2])
                        else -> null
                    } ?: return@forEach
                    into.parentFile.mkdirs()
                    z.getInputStream(e).use { i -> into.outputStream().use { o -> i.copyTo(o) } }
                }
            }
            check(File(jni, "$abi/libffmpeg.so").isFile && File(jni, "$abi/libffprobe.so").isFile) {
                "${zip.name} has no lib/$abi/libffmpeg.so and libffprobe.so"
            }
        }
    }
}

// The Google Play edition's yt-dlp: the release's zipapp (Python code, run by the bundled
// Python), pinned by the SHA-256 its release's SHA2-256SUMS gives, carried as libytdlp.zip.so in
// each ABI's libraries so that the system installs it read-only with them. MDM never updates it
// (mdm_tools::freeze_helpers): a new version comes with an app update, by changing these two.
val ytDlpVersion = "2026.11.23"
val ytDlpSha256 = "e8665ed64d6b9172773e812f891fb707a0cb1ee8d9ef4fc1acb00cabee4c5256"
val bundleYtDlp by tasks.registering {
    description = "Puts yt-dlp $ytDlpVersion, checked against its pinned SHA-256, in the Play edition's libraries"
    val out = layout.buildDirectory.dir("generated/ytdlpJniLibs")
    val cached = layout.buildDirectory.file("ytdlp/yt-dlp-$ytDlpVersion")
    outputs.dir(out)
    inputs.property("version", ytDlpVersion)
    inputs.property("sha256", ytDlpSha256)
    inputs.property("abis", abis)
    doLast {
        val file = cached.get().asFile.apply { parentFile.mkdirs() }
        fun digest(f: File) = MessageDigest.getInstance("SHA-256").digest(f.readBytes())
            .joinToString("") { "%02x".format(it) }
        if (!file.exists() || digest(file) != ytDlpSha256) {
            URI("https://github.com/yt-dlp/yt-dlp/releases/download/$ytDlpVersion/yt-dlp").toURL()
                .openStream().use { i -> file.outputStream().use { o -> i.copyTo(o) } }
        }
        check(digest(file) == ytDlpSha256) { "yt-dlp $ytDlpVersion doesn't match its pinned SHA-256" }
        abis.forEach { abi ->
            val dir = out.get().dir(abi).asFile.apply { mkdirs() }
            file.copyTo(File(dir, "libytdlp.zip.so"), overwrite = true)
        }
    }
}
tasks.matching { it.name.startsWith("merge") && it.name.endsWith("JniLibFolders") }.configureEach {
    dependsOn(unpackHelpers, slimFfmpeg)
}
editions.filterValues { it.bundledYtDlp }.keys.forEach { name ->
    tasks.matching {
        it.name.startsWith("merge${name.cap()}") && it.name.endsWith("JniLibFolders")
    }.configureEach { dependsOn(bundleYtDlp) }
}

// 7-Zip for 7z and RAR archives (crates/extract runs it as its own program, as on the desktop:
// UnRAR's licence keeps it out of a GPL program's code). Built here from 7-Zip's own source with
// the NDK, against Android's libc: its official Linux builds are linked with glibc, whose system
// calls Android's app sandbox (seccomp) kills with SIGSYS. The source is 7-Zip's release on its
// author's GitHub, checked against its pinned SHA-256 (the digest GitHub publishes for it).
val sevenZipVersion = "26.06"
val sevenZipSource = "7z${sevenZipVersion.replace(".", "")}-src.tar.xz" to
    "a4e374c8f864f51df48c2cfd0e1413ec3b2ea030deae852d6a655402ebb61ac4"
val sevenZipTarget = mapOf(
    "arm64-v8a" to "aarch64-linux-android26",
    "armeabi-v7a" to "armv7a-linux-androideabi26",
    "x86_64" to "x86_64-linux-android26",
)
val ndkDir = androidComponents.sdkComponents.ndkDirectory
// `-Pmdm.sevenZipRar=false` builds 7-Zip without its RAR code (7-Zip's DISABLE_RAR): no unRAR
// code in the APK, and no RAR archives extracted.
val sevenZipRar = (findProperty("mdm.sevenZipRar") as String?) != "false"
val build7zip by tasks.registering {
    description = "Builds 7-Zip's 7zz from source with the NDK as lib7zz.so for each ABI"
    val out = layout.buildDirectory.dir("generated/sevenZipJniLibs")
    val licence = layout.buildDirectory.file("generated/sevenZipAssets/licenses/7-Zip.txt")
    val work = layout.buildDirectory.dir("7zip")
    outputs.dir(out)
    outputs.file(licence)
    inputs.property("abis", abis)
    inputs.property("source", sevenZipSource)
    inputs.property("rar", sevenZipRar)
    doLast {
        val (name, sha) = sevenZipSource
        val archive = work.get().file(name).asFile
        archive.parentFile.mkdirs()
        fun digest(f: File) = MessageDigest.getInstance("SHA-256").digest(f.readBytes())
            .joinToString("") { "%02x".format(it) }
        if (!archive.exists() || digest(archive) != sha) {
            URI("https://github.com/ip7z/7zip/releases/download/$sevenZipVersion/$name").toURL()
                .openStream().use { i -> archive.outputStream().use { o -> i.copyTo(o) } }
        }
        check(digest(archive) == sha) { "$name doesn't match its pinned SHA-256" }
        val src = work.get().dir("src").asFile
        src.deleteRecursively()
        src.mkdirs()
        val os = System.getProperty("os.name")
        val windows = os.startsWith("Windows")
        // Windows: its own tar (bsdtar reads .xz; an MSYS tar would take C: for a host name).
        val tar = if (windows) File(System.getenv("SystemRoot") ?: "C:\\Windows", "System32\\tar.exe").path else "tar"
        providers.exec { commandLine(tar, "-xJf", archive.path, "-C", src.path) }.result.get()
        val host = when {
            os.startsWith("Mac") -> "darwin-x86_64"
            windows -> "windows-x86_64"
            else -> "linux-x86_64"
        }
        val bin = ndkDir.get().dir("toolchains/llvm/prebuilt/$host/bin").asFile
        val bundle = src.resolve("CPP/7zip/Bundles/Alone2")
        // Windows: the NDK's own make, with a POSIX shell for 7-Zip's makefile (sh, rm, mkdir:
        // Git's, MDM_ANDROID_POSIX_BIN, which tools/android/build-android.mjs finds), and the
        // compilers by name from PATH, as a path with a space (C:\Users\First Last) would split.
        val posixBin = if (windows) {
            File(System.getenv("MDM_ANDROID_POSIX_BIN") ?: "C:\\Program Files\\Git\\usr\\bin").also {
                check(it.resolve("sh.exe").isFile) { "no POSIX shell at $it: set MDM_ANDROID_POSIX_BIN to Git's usr\\bin" }
            }
        } else null
        val makeProgram = if (windows) ndkDir.get().file("prebuilt/windows-x86_64/bin/make.exe").asFile.path else "make"
        val cc = if (windows) "clang" else bin.resolve("clang").path
        val cxx = if (windows) "clang++" else bin.resolve("clang++").path
        // At most the build's own job limit (CARGO_BUILD_JOBS), else every processor.
        val jobs = System.getenv("CARGO_BUILD_JOBS")?.toIntOrNull() ?: Runtime.getRuntime().availableProcessors()
        abis.forEach { abi ->
            val target = sevenZipTarget[abi] ?: return@forEach
            // arm64 takes 7-Zip's own assembly (GNU syntax, as clang reads it); the others its C.
            val mak = if (abi == "arm64-v8a") "../../cmpl_clang_arm64.mak" else "../../cmpl_clang.mak"
            // -D_GNU_SOURCE for bionic's sched.h; libc++ linked in, so 7zz needs no other library;
            // warnings not errors, since a newer NDK may warn where 7-Zip's compilers don't.
            val flags = "--target=$target -D_GNU_SOURCE -Wno-unused-command-line-argument"
            val make = providers.exec {
                workingDir = bundle
                isIgnoreExitValue = true
                if (posixBin != null) {
                    environment("PATH", listOf(bin.path, posixBin.path, System.getenv("PATH")).joinToString(File.pathSeparator))
                }
                commandLine(
                    makeProgram, "-j$jobs", "-f", mak,
                    "CC=$cc $flags",
                    "CXX=$cxx $flags -static-libstdc++",
                    "CFLAGS_WARN_WALL=-Wall", "O=b/$abi", "LIB2=-ldl",
                    *(if (sevenZipRar) emptyArray() else arrayOf("DISABLE_RAR=1")),
                    // 7-Zip's makefile takes a Windows build for MinGW's when SystemDrive is set.
                    *(if (windows) arrayOf("SystemDrive=", "SYSTEMDRIVE=") else emptyArray()),
                )
            }
            check(make.result.get().exitValue == 0) {
                "7-Zip didn't build for $abi:\n" + make.standardError.asText.get().takeLast(8000)
            }
            val dir = out.get().dir(abi).asFile.apply { mkdirs() }
            bundle.resolve("b/$abi/7zz").copyTo(File(dir, "lib7zz.so"), overwrite = true)
        }
        // Its licence, carried in the APK.
        src.resolve("DOC/License.txt").copyTo(licence.get().asFile, overwrite = true)
    }
}
tasks.matching { it.name.startsWith("merge") && it.name.endsWith("JniLibFolders") }.configureEach {
    dependsOn(build7zip)
}

// The licences the APK carries: MDM's own; 7-Zip's comes from its source (build7zip), ffmpeg's
// and its libraries' with its build (slimFfmpeg); the bundled programs' and libraries' texts are
// kept in android/licenses, with a README saying which component each one covers.
val noticeAssets by tasks.registering(Copy::class) {
    from(repoRoot.resolve("LICENSE")) { rename { "GPL-3.0.txt" } }
    from(repoRoot.resolve("android/licenses")) {
        exclude("README.md")
    }
    into(layout.buildDirectory.dir("generated/noticeAssets/licenses"))
}
tasks.matching { it.name.startsWith("merge") && it.name.endsWith("Assets") }.configureEach {
    dependsOn(noticeAssets, build7zip, slimFfmpeg)
}
// Lint reads every source folder too, generated ones included.
tasks.matching { it.name.contains("Lint") || it.name.startsWith("lint") }.configureEach {
    dependsOn(noticeAssets, build7zip, unpackHelpers, slimFfmpeg)
}
