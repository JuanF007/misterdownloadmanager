#!/usr/bin/env node
// Checks a release's files the way the stores and Android will read them:
//
//   node tools/android/verify-release.mjs <dir> [--unsigned] [--expect-cert <sha256>]
//       [--abis arm64-v8a,armeabi-v7a,x86_64]   (the ABIs the release was built for; all three)
//
// <dir> is what `build-android.mjs release` wrote. For the Google Play edition's AAB:
// bundletool validates it; its manifest (as bundletool reads it) targets API 36, asks for no
// REQUEST_INSTALL_PACKAGES (nor INSTALL_PACKAGES) and locks no orientation nor resizing; its
// code calls no package installer, and neither it, its manifest nor its libmdm.so holds the full
// edition's updater; every ABI carries libmdm.so and the frozen
// yt-dlp. For the full edition's one APK (universal: no APK per ABI since the release after
// 0.6.1): every ABI's libraries, no frozen yt-dlp; aapt2 reads API 36 and the same version as
// the AAB's.
// Signed (the default), every file's signature verifies and all carry one certificate
// (--expect-cert: that one). Exit 1 on any failure.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { ABIS, apksignerCommand, buildTools, resolveBundletool, resolveJdk, resolveSdk, run } from "./toolchain.mjs";

const WIN = process.platform === "win32";
const argv = process.argv.slice(2);
const dir = argv[0] && !argv[0].startsWith("--") ? path.resolve(argv[0]) : null;
if (!dir || !fs.existsSync(dir)) {
  console.error("usage: node tools/android/verify-release.mjs <dir> [--unsigned] [--expect-cert <sha256>] [--abis a,b]");
  process.exit(2);
}
const unsigned = argv.includes("--unsigned");
const abiList = argv.includes("--abis") ? argv[argv.indexOf("--abis") + 1].split(",") : Object.keys(ABIS);
const expectCert = argv.includes("--expect-cert") ? argv[argv.indexOf("--expect-cert") + 1].replaceAll(":", "").toLowerCase() : null;

let failed = 0;
const pass = (m) => console.log(`  ok    ${m}`);
const fail = (m) => {
  console.log(`  FAIL  ${m}`);
  failed++;
};
const check = (cond, m) => (cond ? pass(m) : fail(m));

const jdk = resolveJdk();
const sdk = resolveSdk();
if (!jdk || !sdk) {
  console.error("no JDK or no Android SDK: run tools/android/preflight.mjs");
  process.exit(1);
}
const jdkBin = (t) => path.join(jdk.home, "bin", `${t}${WIN ? ".exe" : ""}`);
const bt = buildTools(sdk.dir);
const apksigner = apksignerCommand(bt, jdk);
const aapt2 = path.join(bt, `aapt2${WIN ? ".exe" : ""}`);
const bundletool = await resolveBundletool();
const java = jdkBin("java");

const entriesOf = (file) => run(jdkBin("jar"), ["tf", file], { maxBuffer: 1 << 26 }).out.split(/\r?\n/);
const files = fs.readdirSync(dir);
const aabs = files.filter((f) => f.endsWith(".aab"));
const apks = files.filter((f) => f.endsWith(".apk"));
check(aabs.length === 1, `one AAB (${aabs.join(", ") || "none"})`);
check(apks.length === 1, `one APK (${apks.join(", ") || "none"})`);
const certs = new Set();
let version = null;

// The strings an updater or a package installer leaves in an app's code.
const INSTALLER = ["android/content/pm/PackageInstaller", "application/vnd.android.package-archive", "REQUEST_INSTALL_PACKAGES", "ACTION_INSTALL_PACKAGE",
  // The full edition's own (SelfUpdate.kt): its calls keep their names whatever R8 renames.
  "MANAGE_UNKNOWN_APP_SOURCES", "updateInstall", "android.UPDATE_STATUS"];
// And in libmdm.so (selfupdate.rs): the release's file it looks for, its calls, its consent.
const UPDATER = ["-android-universal.apk", "updateInstall", "Update from GitHub?"];
// The full edition's manifest says so: it updates to itself only.
const EDITION = "com.misterdownloadmanager.android.EDITION";

/** Which of `marks` the archive's `entry` holds. */
function marksIn(archive, entry, marks) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "mdm-verify-"));
  try {
    run(jdkBin("jar"), ["xf", archive, entry], { cwd: tmp });
    const bytes = fs.readFileSync(path.join(tmp, entry));
    return marks.filter((m) => bytes.includes(m));
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

function dexStrings(archive, prefix) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "mdm-verify-"));
  try {
    const dex = entriesOf(archive).filter((e) => e.startsWith(prefix) && e.endsWith(".dex"));
    if (dex.length) run(jdkBin("jar"), ["xf", archive, ...dex], { cwd: tmp });
    const found = new Set();
    for (const e of dex) {
      const text = fs.readFileSync(path.join(tmp, e)).toString("latin1");
      for (const s of INSTALLER) if (text.includes(s)) found.add(s);
    }
    return { count: dex.length, found: [...found] };
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
}

for (const name of aabs) {
  const aab = path.join(dir, name);
  console.log(`\n${name}`);
  const v = run(java, ["-jar", bundletool, "validate", `--bundle=${aab}`], { maxBuffer: 1 << 26 });
  check(v.ok, `bundletool ${path.basename(bundletool)} validate${v.ok ? "" : `: ${v.out.slice(-800)}`}`);
  const m = run(java, ["-jar", bundletool, "dump", "manifest", `--bundle=${aab}`], { maxBuffer: 1 << 26 });
  const manifest = m.out;
  check(m.ok && /<manifest/.test(manifest), "manifest read by bundletool");
  const target = manifest.match(/targetSdkVersion="(\d+)"/)?.[1];
  check(target === "36", `targetSdkVersion ${target}`);
  check(!/REQUEST_INSTALL_PACKAGES|"android\.permission\.INSTALL_PACKAGES"/.test(manifest), "no REQUEST_INSTALL_PACKAGES or INSTALL_PACKAGES");
  check(!/screenOrientation/.test(manifest), "no locked orientation (screenOrientation)");
  check(!/resizeableActivity="false"/.test(manifest), 'no resizeableActivity="false"');
  check(!/UpdateReceiver/.test(manifest) && !manifest.includes(EDITION), "no updater in the manifest");
  check(!/debuggable="true"/.test(manifest), "not debuggable");
  version = { code: manifest.match(/versionCode="(\d+)"/)?.[1], name: manifest.match(/versionName="([^"]+)"/)?.[1] };
  pass(`version ${version.name} (${version.code}), package ${manifest.match(/package="([^"]+)"/)?.[1]}`);
  const entries = entriesOf(aab);
  for (const abi of abiList) {
    check(entries.includes(`base/lib/${abi}/libmdm.so`), `${abi}: libmdm.so`);
    check(entries.includes(`base/lib/${abi}/libytdlp.zip.so`), `${abi}: the frozen yt-dlp (libytdlp.zip.so)`);
    const found = marksIn(aab, `base/lib/${abi}/libmdm.so`, UPDATER);
    check(found.length === 0, `${abi}: no updater in libmdm.so${found.length ? `: found ${found.join(", ")}` : ""}`);
  }
  const dex = dexStrings(aab, "base/dex/");
  check(dex.count > 0 && dex.found.length === 0, `no updater in its code: ${dex.count} dex files, ${dex.found.length ? `found ${dex.found.join(", ")}` : "no package installer"}`);
  if (!unsigned) {
    const j = run(jdkBin("jarsigner"), ["-verify", aab], { maxBuffer: 1 << 26 });
    const ok = j.ok && /jar verified/.test(j.out);
    const cert = run(jdkBin("keytool"), ["-printcert", "-jarfile", aab]).out.match(/SHA256: ([0-9A-F:]+)/)?.[1]?.replaceAll(":", "").toLowerCase();
    check(ok && cert, `jarsigner: verified, certificate SHA-256 ${cert}`);
    if (cert) certs.add(cert);
  }
}

for (const name of apks) {
  const apk = path.join(dir, name);
  console.log(`\n${name}`);
  const libs = new Set(entriesOf(apk).filter((e) => e.startsWith("lib/")).map((e) => e.split("/")[1]));
  const want = abiList;
  check(want.every((a) => libs.has(a)) && libs.size === want.length, `libraries for ${[...libs].sort().join(", ")}`);
  const entries = entriesOf(apk);
  check(want.every((a) => entries.includes(`lib/${a}/libmdm.so`)), "libmdm.so");
  check(!entries.some((e) => e.endsWith("/libytdlp.zip.so")), "no frozen yt-dlp (the full edition updates its own)");
  // What is looked for in the Google Play edition is all here, so that look can't pass for a
  // name that changed.
  for (const abi of want) {
    const marks = marksIn(apk, `lib/${abi}/libmdm.so`, UPDATER);
    check(marks.length === UPDATER.length, `${abi}: the updater in libmdm.so (${marks.length} of ${UPDATER.length} marks)`);
  }
  const inCode = dexStrings(apk, "classes").found;
  check(INSTALLER.slice(-3).every((s) => inCode.includes(s)), `the updater in its code (${inCode.join(", ")})`);
  const xml = run(aapt2, ["dump", "xmltree", "--file", "AndroidManifest.xml", apk], { maxBuffer: 1 << 26 }).out;
  check(xml.includes(EDITION) && xml.includes("REQUEST_INSTALL_PACKAGES"), "its manifest names the edition and asks to install packages");
  const badging = run(aapt2, ["dump", "badging", apk], { maxBuffer: 1 << 26 }).out;
  // A debuggable build takes a test's update feed (selfupdate.rs set_test_feed): a release never.
  check(badging.includes("package:") && !badging.includes("application-debuggable"), "not debuggable: no test's update feed is taken");
  const target = badging.match(/targetSdkVersion:'(\d+)'/)?.[1];
  check(target === "36", `targetSdkVersion ${target}`);
  const code = badging.match(/versionCode='(\d+)'/)?.[1];
  const vname = badging.match(/versionName='([^']+)'/)?.[1];
  check(!version || (code === version.code && vname === version.name), `version ${vname} (${code})`);
  if (!unsigned) {
    // --min-sdk-version 23: apksigner checks v1 only for an Android older than 7 (minSdk is 26).
    const s = run(apksigner[0], [...apksigner[1], "verify", "--print-certs", "-v", "--min-sdk-version", "23", apk], { maxBuffer: 1 << 26 });
    const cert = s.out.match(/certificate SHA-256 digest: ([0-9a-f]+)/)?.[1];
    // v1 (JAR signing) as well: some phone makers' install checks refuse an APK without it.
    const schemes = [
      ["v1", /Verified using v1 scheme \(JAR signing\): true/],
      ["v2", /Verified using v2 scheme \(APK Signature Scheme v2\): true/],
      ["v3", /Verified using v3 scheme \(APK Signature Scheme v3\): true/],
    ].filter(([, re]) => re.test(s.out)).map(([v]) => v);
    check(s.ok && cert && schemes.length === 3, `apksigner: verified (${schemes.join(", ")}), certificate SHA-256 ${cert}`);
    if (cert) certs.add(cert);
  }
}

if (!unsigned) {
  console.log("");
  check(certs.size === 1, `one certificate for every file (${[...certs].join(", ")})`);
  if (expectCert) check(certs.has(expectCert) && certs.size === 1, `it is the expected one (${expectCert})`);
}
console.log(failed ? `\n${failed} check(s) failed` : "\nAll checks passed");
process.exit(failed ? 1 : 0);
