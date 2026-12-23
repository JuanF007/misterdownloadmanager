"""tools/ci/lint_rules.py (and the english-row rule of tools/i18n/reviewed_guard.py): each rule
fires on a small violation, stays quiet on the accepted forms, and honours its exceptions; and
the repository itself passes every rule.
Run: python3 -m unittest discover -s tools/ci/tests -v
"""

from __future__ import annotations

import contextlib
import io
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools" / "ci"))
sys.path.insert(0, str(ROOT / "tools" / "i18n"))

import lint_rules as L  # noqa: E402
import reviewed_guard  # noqa: E402

# Made of parts, so this file holds no secret-shaped string or conflict marker of its own.
GH_TOKEN = "gh" + "p_" + "A1b2C3d4" * 5
KEY_HEAD = "-----BEGIN " + "RSA PRIVATE KEY-----"
OURS, THEIRS = "<" * 7 + " HEAD", ">" * 7 + " main"


def find(rule: str, files: dict[str, str], added: dict[str, set[int]] | None = None,
         allow: str = "") -> list[L.Finding]:
    tree = L.Tree(files=files, added=added)
    left, errors = L.run(tree, [L.BY_ID[rule]], allow)
    assert not errors, errors
    return left


class Sleep(unittest.TestCase):
    def test_added_sleep_in_a_test_fires(self):
        files = {"crates/engine/tests/x.rs": "fn t() {\n    std::thread::sleep(Duration::from_millis(50));\n}\n"}
        got = find("sleep", files, {"crates/engine/tests/x.rs": {2}})
        self.assertEqual([(f.path, f.line) for f in got], [("crates/engine/tests/x.rs", 2)])

    def test_the_forms(self):
        for line in ("tokio::time::sleep(Duration::from_secs(1)).await;",
                     "sleep(Duration::from_millis(10)).await;", "time.sleep(0.5)",
                     "await sleep(200);", "setTimeout(done, 100);", "Start-Sleep -Seconds 1"):
            with self.subTest(line=line):
                self.assertTrue(find("sleep", {"tools/x/tests/a.py": line}, {"tools/x/tests/a.py": {1}}))

    def test_only_added_lines_count(self):
        files = {"crates/engine/tests/x.rs": "std::thread::sleep(d);\nlet a = 1;\n"}
        self.assertEqual(find("sleep", files, {"crates/engine/tests/x.rs": {2}}), [])

    def test_not_run_without_a_base(self):
        files = {"crates/engine/tests/x.rs": "std::thread::sleep(d);\n"}
        self.assertEqual(find("sleep", files, None), [])

    def test_marker_on_the_line_or_above(self):
        for text in ("std::thread::sleep(d); // sleep-ok: the server's 1 s timeout is the test\n",
                     "// sleep-ok: a poll interval inside a deadline loop\nstd::thread::sleep(d);\n"):
            n = text.count("\n")
            self.assertEqual(find("sleep", {"crates/a/tests/x.rs": text}, {"crates/a/tests/x.rs": {n}}), [])

    def test_marker_needs_a_reason(self):
        text = "std::thread::sleep(d); // sleep-ok:\n"
        self.assertTrue(find("sleep", {"crates/a/tests/x.rs": text}, {"crates/a/tests/x.rs": {1}}))

    def test_src_only_inside_a_test_module(self):
        src = ("fn work() {\n    std::thread::sleep(d);\n}\n\n#[cfg(test)]\nmod tests {\n"
               "    fn t() { std::thread::sleep(d); }\n}\n")
        got = find("sleep", {"crates/app/src/a.rs": src}, {"crates/app/src/a.rs": {2, 7}})
        self.assertEqual([f.line for f in got], [7])

    def test_the_checkers_own_tests_are_skipped(self):
        path = "tools/ci/tests/test_lint_rules.py"
        self.assertEqual(find("sleep", {path: "time.sleep(1)"}, {path: {1}}), [])

    def test_non_test_files_ignored(self):
        self.assertEqual(find("sleep", {"tools/lab/x.ps1": "Start-Sleep 1"}, {"tools/lab/x.ps1": {1}}), [])


class PlatformCalls(unittest.TestCase):
    def test_fires_outside_the_owners(self):
        files = {"crates/app/src/a.rs": "let e = libc::ENOTSUP;\nwindows_sys::Win32::Foo();\n"}
        self.assertEqual(len(find("platform-calls", files)), 2)

    def test_owners_and_std_paths_pass(self):
        files = {"crates/app/src/unix.rs": "libc::getpid();",
                 "crates/app/src/win32.rs": "windows_sys::Win32::Foo();",
                 "crates/app/src/b.rs": "use std::os::windows::process::CommandExt; // libc:: in a comment",
                 "crates/engine/src/c.rs": "libc::getpid();"}
        self.assertEqual(find("platform-calls", files), [])


class UnsafeCode(unittest.TestCase):
    def test_fires_and_allowlist(self):
        files = {"crates/engine/src/x.rs": "#[allow(unsafe_code)]\nfn f() {}\n",
                 "crates/app/src/win32.rs": "#![allow(unsafe_code)]\n"}
        self.assertEqual([f.path for f in find("unsafe-code", files)], ["crates/engine/src/x.rs"])
        allow = "unsafe-code | crates/engine/src/x.rs | | owns one call\n"
        self.assertEqual(find("unsafe-code", files, allow=allow), [])


class Loopback(unittest.TestCase):
    def test_fires(self):
        for path, line in (("crates/a/tests/x.rs", 'TcpListener::bind("0.0.0.0:0")'),
                           ("crates/a/tests/x.rs", "TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))"),
                           ("tools/x/serve.py", 'ThreadingHTTPServer(("", port), H)'),
                           ("tools/x/serve.mjs", "server.listen(port);"),
                           ("tools/x/serve.mjs", "server.listen(0, () => {});"),
                           ("tools/x/serve.mjs", 'server.listen(8080, "localhost");'),
                           ("tools/x/serve.sh", "python3 -m http.server 8000"),
                           ("crates/labserver/src/x.rs", 'TcpListener::bind("[::]:80")')):
            with self.subTest(line=line):
                self.assertTrue(find("loopback", {path: line}))

    def test_loopback_and_out_of_scope_pass(self):
        files = {"crates/a/tests/x.rs": 'TcpListener::bind("127.0.0.1:0")',
                 "tools/x/serve.mjs": 'server.listen(0, "127.0.0.1", () => {});',
                 "tools/x/serve.sh": "python3 -m http.server -b 127.0.0.1 8000",
                 "tools/x/cookies.py": "jar.set('localhost', 'a')",
                 "crates/remote/src/server.rs": 'bind("0.0.0.0:80")'}
        self.assertEqual(find("loopback", files), [])


class DataDir(unittest.TestCase):
    def test_fires_without_a_data_folder(self):
        for path, text in (("crates/app/tests/x.rs", 'Command::new(env!("CARGO_BIN_EXE_misterdownloadmanager"))'),
                           ("tools/lab/x.ps1", "& $root\\target\\release\\misterdownloadmanager.exe /show options"),
                           ("tools/lab/x.sh", '"$APP/Contents/MacOS/misterdownloadmanager" &'),
                           ("tools/x.sh", "cargo run -p mdm-app -- --cli get $url")):
            with self.subTest(path=path):
                self.assertEqual(len(find("data-dir", {path: text})), 1)

    def test_passes_with_one_or_another_program(self):
        files = {"crates/app/tests/x.rs": 'Command::new(APP).env("MDM_DATA_DIR", d)\nconst APP: &str = env!("CARGO_BIN_EXE_misterdownloadmanager");',
                 "tools/x.sh": "cargo run -p mdm-app -- --cli --data \"$d\" get $url",
                 "tools/y.sh": '"$APP/Contents/MacOS/misterdownloadmanager-nmhost" --version',
                 "crates/nmhost/tests/x.rs": 'env!("CARGO_BIN_EXE_misterdownloadmanager-nmhost")'}
        self.assertEqual(find("data-dir", files), [])


class DeletePath(unittest.TestCase):
    def test_fires(self):
        for path, line in (("tools/x.sh", "rm -f $d/logs/*"), ("tools/x.sh", "rm -rf build"),
                           ("tools/x.sh", "cd /tmp && rm -rf out"), ("tools/x.sh", "find . -name '*.o' -delete"),
                           ("tools/x.ps1", "Remove-Item out -Recurse"),
                           ("tools/x.ps1", 'Remove-Item "$dir\\*.log"'),
                           ("tools/x.ps1", "Remove-Item -Path o*.bin -Force")):
            with self.subTest(line=line):
                self.assertTrue(find("delete-path", {path: line}))

    def test_rooted_forms_pass(self):
        files = {"tools/x.sh": '\n'.join([
            'rm -rf "$WORK"', "rm -f -- \"$full\"", "adb shell rm -rf /sdcard/Download/X",
            'find "$work" -mindepth 1 -exec rm -rf {} +', 'find "$d/logs" -maxdepth 1 -type f -delete',
            "rm -rf ~/lab/bin/$label", "# rm -rf build (a comment)", 'echo "then rm it"']),
            "tools/x.ps1": '\n'.join([
                "Remove-Item -LiteralPath $dir -Recurse -Force",
                'Remove-Item -LiteralPath (Join-Path $dir "_locales/si") -Recurse -Force',
                "Remove-Item Env:MDM_DATA_DIR, Env:MDM_ZOOM -ErrorAction SilentlyContinue",
                "Remove-Item $msg, $out -ErrorAction SilentlyContinue",
                "ForEach-Object { Remove-Item -Recurse -Force $_.FullName }",
                'Remove-Item "C:\\work\\x" -Recurse'])}
        self.assertEqual(find("delete-path", files), [])


class PsAlias(unittest.TestCase):
    def test_fires_on_alias_names(self):
        text = "function cli { }\nfunction script:Rm($p) { }\nfunction Get-Thing { }\nfilter sc { }\n"
        self.assertEqual([f.line for f in find("ps-alias", {"tools/x.ps1": text})], [1, 2, 4])

    @unittest.skipUnless(shutil.which("powershell"), "Windows PowerShell's own alias list")
    def test_list_matches_windows_powershell(self):
        out = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command",
                              "Get-Alias | ForEach-Object Name"], capture_output=True, text=True,
                             timeout=60).stdout.split()
        missing = sorted({a.lower() for a in out} - L.PS_ALIASES)
        self.assertEqual(missing, [], "add these to PS_ALIASES")


class Secret(unittest.TestCase):
    def test_fires(self):
        for line in (f"token = '{GH_TOKEN}'", KEY_HEAD, "AKIA" + "ABCDEFGHIJKLMNOP",
                     "key: sk-" + "x" * 40):
            with self.subTest(line=line[:12]):
                self.assertTrue(find("secret", {"tools/x.py": line}))

    def test_quiet_and_marked(self):
        files = {"a.json": '"integrity": "sha512-' + "A" * 80 + '"',
                 "b.py": f"FAKE = '{GH_TOKEN}'  # secret-ok: a made-up token for the parser's test"}
        self.assertEqual(find("secret", files), [])


class AndroidExported(unittest.TestCase):
    MANIFEST = """<manifest>
  <application>
    <activity
        android:name=".MainActivity"
        android:exported="true" />
    <service android:name=".Job" android:exported="false" />
    <receiver android:name=".Hook" />
    <provider android:name=".Files" android:exported="true" />
  </application>
</manifest>
"""

    def test_fires_and_allowlist(self):
        files = {"android/app/src/main/AndroidManifest.xml": self.MANIFEST}
        got = find("android-exported", files)
        self.assertEqual([f.text for f in got], [".MainActivity", ".Hook", ".Files"])
        allow = "android-exported | android/**/AndroidManifest.xml | .MainActivity | launcher\n"
        self.assertEqual([f.text for f in find("android-exported", files, allow=allow)], [".Hook", ".Files"])


class AndroidDownloadTarget(unittest.TestCase):
    WEB = """      <intent-filter>
        <action android:name="android.intent.action.VIEW" />
        <data android:scheme="https" />
      </intent-filter>
"""
    TYPED = """      <intent-filter>
        <action android:name="android.intent.action.VIEW" />
        <data android:scheme="https" />
        <data android:mimeType="*/*" />
      </intent-filter>
"""

    def manifest(self, main: str, alias: str = "") -> dict[str, str]:
        text = (f'<manifest><application>\n    <activity android:name=".MainActivity">\n{main}'
                f'    </activity>\n')
        if alias:
            text += (f'    <activity-alias android:name=".DownloadLink" android:targetActivity=".MainActivity">\n'
                     f'{alias}    </activity-alias>\n')
        return {"android/app/src/main/AndroidManifest.xml": text + "</application></manifest>\n"}

    def test_browser_activity_with_typed_filter_fires(self):
        got = find("android-download-target", self.manifest(self.WEB + self.TYPED))
        self.assertEqual([f.text for f in got], [".MainActivity"])

    def test_typed_filter_on_an_alias_is_quiet(self):
        self.assertEqual(find("android-download-target", self.manifest(self.WEB, self.TYPED)), [])
        self.assertEqual(find("android-download-target", self.manifest(self.TYPED)), [])


class AndroidAliasLibName(unittest.TestCase):
    LIB = '      <meta-data android:name="android.app.lib_name" android:value="mdm" />\n'

    def manifest(self, alias_body: str) -> dict[str, str]:
        text = ('<manifest><application>\n'
                f'    <activity android:name=".MainActivity">\n{self.LIB}    </activity>\n'
                '    <activity-alias android:name=".DownloadLink" android:targetActivity=".MainActivity">\n'
                f'{alias_body}    </activity-alias>\n'
                '    <activity-alias android:name=".Other" android:targetActivity=".Plain">\n'
                '    </activity-alias>\n'
                '</application></manifest>\n')
        return {"android/app/src/main/AndroidManifest.xml": text}

    def test_alias_without_lib_name_fires(self):
        got = find("android-alias-lib-name", self.manifest(""))
        self.assertEqual([f.text for f in got], [".DownloadLink"])

    def test_alias_with_lib_name_is_quiet(self):
        self.assertEqual(find("android-alias-lib-name", self.manifest(self.LIB)), [])

    def test_alias_before_an_activity_is_still_an_alias(self):
        text = ('<manifest><application>\n'
                f'    <activity android:name=".MainActivity">\n{self.LIB}    </activity>\n'
                '    <activity-alias android:name=".DownloadLink" android:targetActivity=".MainActivity">\n'
                '    </activity-alias>\n'
                '    <activity android:name=".Later">\n      <intent-filter />\n    </activity>\n'
                '</application></manifest>\n')
        got = find("android-alias-lib-name", {"android/app/src/main/AndroidManifest.xml": text})
        self.assertEqual([f.text for f in got], [".DownloadLink"])


class RoadmapCut(unittest.TestCase):
    def test_entry_stopping_at_in(self):
        text = "- \u2705 A thing ([#1](u), in\n- \u2705 Another ([#2](u), in\n  [#9](u))\n"
        self.assertEqual([f.line for f in find("roadmap-cut", {"ROADMAP.md": text})], [1])

    def test_last_line_and_plain_in(self):
        self.assertTrue(find("roadmap-cut", {"ROADMAP.md": "- A ([#1](u), in\n"}))
        self.assertEqual(find("roadmap-cut", {"ROADMAP.md": "- what they pull in\n- B\n"}), [])


class RoadmapFiles(unittest.TestCase):
    LINK = "([#9](https://github.com/anefzaoui/misterdownloadmanager/issues/9))"
    PAGE = f"# Roadmap\n\n## Done since 0.1.0\n\n- \u2705 Old {LINK}\n\n## Planned\n\n### Downloads\n\n- \U0001f4cb Mirrors {LINK}\n"

    def test_good_files_and_the_readme_pass(self):
        files = {"ROADMAP.md": self.PAGE, "roadmap/README.md": "# How\n",
                 "roadmap/a.md": f"### Done\n\nReplaces: Mirrors\n\n- Mirrors {self.LINK}\n"}
        self.assertEqual(find("roadmap", files), [])
        self.assertEqual(find("roadmap-item", files, {"roadmap/a.md": {1}}), [])

    def test_bad_files_say_what_to_write(self):
        files = {"roadmap/cut.md": f"### Done\n\n- A thing {self.LINK[:-1]}, in\n",
                 "roadmap/deep/x.md": "x\n",
                 "roadmap/head.md": f"### Finished\n\n- A thing {self.LINK}\n",
                 "roadmap/link.md": "### Done\n\n- A thing\n"}
        got = {f.path: (f.line, f.what) for f in find("roadmap", files)}
        for path, line, says in (("roadmap/cut.md", 3, "cut short"), ("roadmap/deep/x.md", 0, "sit directly in"),
                                 ("roadmap/head.md", 1, "one of `### Done`"),
                                 ("roadmap/link.md", 3, "no link to an issue")):
            with self.subTest(path):
                self.assertEqual(got[path][0], line)
                self.assertIn(says, got[path][1])

    def test_an_item_it_cant_replace_fails_only_the_change_that_adds_it(self):
        files = {"ROADMAP.md": self.PAGE,
                 "roadmap/a.md": f"### Done\n\nReplaces: Gone\n\n- A {self.LINK}\n",
                 "roadmap/b.md": f"### Done\n\nReplaces: Mirrors\n\n- B {self.LINK}\n",
                 "roadmap/c.md": f"### Done\n\nReplaces: Mirrors\n\n- C {self.LINK}\n"}
        got = find("roadmap-item", files, {"roadmap/a.md": {3}, "roadmap/c.md": {3}})
        self.assertEqual([(f.path, f.line) for f in got], [("roadmap/a.md", 3), ("roadmap/c.md", 3)])
        self.assertEqual(find("roadmap-item", files, {"crates/x.rs": {1}}), [])


class ConflictMarker(unittest.TestCase):
    def test_fires(self):
        text = f"a\n{OURS}\nb\n{'=' * 7}\nc\n{THEIRS}\n"
        self.assertEqual([f.line for f in find("conflict-marker", {"ROADMAP.md": text})], [2, 4, 6])

    def test_a_heading_underline_alone_passes(self):
        self.assertEqual(find("conflict-marker", {"a.md": "Title\n=======\n"}), [])


class TranslationPlaceholders(unittest.TestCase):
    HEAD = "# a comment\n@id\tlanguage.name\tDeutsch\n"

    def test_fires_on_a_dropped_renamed_or_doubled_placeholder(self):
        for row in ("menu\tDelete {name}?\tLöschen?",
                    "menu\tDelete {name}?\t{file} löschen?",
                    "menu\tDelete {name}?\t{name} {name} löschen?",
                    "@plural\t{n} file|{n} files\t{n} Datei|Dateien",
                    "@plural\tOne file|{n} files\tEine Datei|{n} Dateien"):
            with self.subTest(row=row):
                got = find("translation-placeholders", {"i18n/de.tsv": self.HEAD + row + "\n"})
                self.assertEqual([f.line for f in got], [3])

    def test_same_placeholders_in_any_order_pass(self):
        rows = ("menu\t{name}: {error}\t{error} ({name})", "menu\tOptions\tOptionen",
                "@plural\tAdd {n} file|Add {n} files\t{n} Datei hinzufügen|{n} Dateien hinzufügen",
                "#. {n} = a number\n#, machine\nmenu\t{n} left\tnoch {n}")
        files = {"i18n/de.tsv": self.HEAD + "\n".join(rows) + "\n",
                 "i18n/en.tsv": "menu\tDelete {name}?\tDelete?\n",
                 "i18n/languages.tsv": "x\t{a}\t\n"}
        self.assertEqual(find("translation-placeholders", files), [])

    def test_extension_locales(self):
        en = '{"never": {"message": "Never on $site$"}, "ok": {"message": "OK $A$"}}'
        de = '{\n  "never": {"message": "Nie"},\n  "ok": {"message": "OK $a$"},\n  "x": {"message": "$y$"}\n}'
        got = find("translation-placeholders", {"extension/_locales/en/messages.json": en,
                                                "extension/_locales/de/messages.json": de})
        self.assertEqual([(f.line, f.text) for f in got], [(2, "never")])

    def test_allowlist_by_english_text(self):
        files = {"i18n/de.tsv": self.HEAD + "menu\tDelete {name}?\tLöschen?\n"}
        allow = "translation-placeholders | i18n/*.tsv | Delete {name}? | a follow-up fixes it\n"
        self.assertEqual(find("translation-placeholders", files, allow=allow), [])


class DebugCode(unittest.TestCase):
    TOML = {"crates/a/Cargo.toml": "[dependencies]\ntracing.workspace = true\n",
            "crates/b/Cargo.toml": "[dependencies]\nserde = \"1\"\n[dev-dependencies]\ntracing = \"0.1\"\n"}

    def lines(self, files: dict[str, str]) -> list[tuple[str, int]]:
        return [(f.path, f.line) for f in find("debug-code", {**self.TOML, **files})]

    def test_fires_on_leftovers_and_prints_where_the_crate_logs(self):
        src = ("fn f() {\n    dbg!(x);\n    todo!()\n}\nfn g() { unimplemented!(\"later\") }\n"
               "fn h() { eprintln!(\"took {} ms\", t); }\nfn i() { print!(\"x\"); }\n")
        self.assertEqual(self.lines({"crates/a/src/x.rs": src}),
                         [("crates/a/src/x.rs", n) for n in (2, 3, 5, 6, 7)])

    def test_prints_pass_where_the_crate_has_no_log_and_in_programs(self):
        files = {"crates/b/src/x.rs": "fn f() { println!(\"done\"); }\n",
                 "crates/a/src/main.rs": "fn main() { println!(\"usage\"); }\n",
                 "crates/a/src/bin/tool.rs": "fn main() { eprintln!(\"usage\"); }\n"}
        self.assertEqual(self.lines(files), [])
        self.assertEqual(self.lines({"crates/b/src/x.rs": "fn f() { dbg!(1); }\n"}),
                         [("crates/b/src/x.rs", 1)])

    def test_test_code_comments_and_strings_pass(self):
        src = ("fn work() {}\n"
               "// dbg!(x) in a comment, \"todo!()\" in a string\n"
               "const HELP: &str = \"println!(\\\"x\\\")\";\n"
               "const RAW: &str = r#\"dbg!(\"{\")\"#;\n"
               "const BRACE: char = '{';\n"
               "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() { println!(\"{}\", 1); dbg!(2); }\n}\n"
               "#[cfg(all(test, unix))]\nfn helper() { eprintln!(\"x\"); }\n"
               "#[tokio::test(flavor = \"multi_thread\")]\nasync fn u() { println!(\"y\"); }\n"
               "fn after() { println!(\"real\"); }\n")
        self.assertEqual(self.lines({"crates/a/src/x.rs": src}), [("crates/a/src/x.rs", 15)])

    def test_test_module_files_pass(self):
        files = {"crates/a/src/lib.rs": "#[cfg(test)]\nmod tests;\n",
                 "crates/a/src/tests.rs": "fn t() { dbg!(1); }\n",
                 "crates/a/src/net.rs": "#[cfg(test)]\n#[path = \"net_cases.rs\"]\nmod cases;\n",
                 "crates/a/src/net_cases.rs": "fn t() { dbg!(1); }\n",
                 "crates/a/src/whole.rs": "#![cfg(test)]\nfn t() { dbg!(1); }\n",
                 "crates/a/tests/it.rs": "fn t() { dbg!(1); }\n"}
        self.assertEqual(self.lines(files), [])

    def test_marker(self):
        src = "fn f() {\n    // debug-code-ok: the command line's answer, on its terminal\n    println!(\"ok\");\n}\n"
        self.assertEqual(self.lines({"crates/a/src/x.rs": src}), [])


class TestApp(unittest.TestCase):
    def lines(self, src: str) -> list[int]:
        return [f.line for f in find("test-app", {"crates/app/src/x.rs": src})]

    def test_fires_on_an_app_or_a_runtime_that_never_ends(self):
        for src in ("fn app() -> std::mem::ManuallyDrop<App> {",
                    "fn app() -> ManuallyDrop<crate::app::App> {",
                    "    std::mem::ManuallyDrop::new(App::assemble(",
                    "    ManuallyDrop::new(\n        App::assemble(",
                    "    std::mem::forget(app);",
                    "    let rt = Box::leak(Box::new(\n        tokio::runtime::Builder::new_current_thread()",
                    "    Box::leak(Box::new(tokio::runtime::Builder::new_multi_thread()",
                    "    Box::leak(Box::new(Runtime::new().unwrap()));"):
            with self.subTest(src=src):
                self.assertEqual(self.lines(src), [1])

    def test_one_that_ends_and_other_leaks_pass(self):
        src = ("fn app() -> TestApp {\n    TestApp::new(TestRuntime::idle(), loaded, start)\n}\n"
               "// never a ManuallyDrop<App>\n"
               "let gate: &'static Mutex<()> = Box::leak(Box::new(Mutex::new(())));\n"
               "let job = ManuallyDrop::new(job);\nstd::mem::forget(unasked);\n"
               "let rt = tokio::runtime::Runtime::new().unwrap();\n")
        self.assertEqual(self.lines(src), [])

    def test_marker(self):
        src = ("// test-app-ok: its look-up threads outlive the test\n"
               "Box::leak(Box::new(tokio::runtime::Runtime::new().unwrap()));\n")
        self.assertEqual(self.lines(src), [])


class PrivatePath(unittest.TestCase):
    def test_fires(self):
        for line in ("see C:\\Users\\" + "Kimberly\\Documents\\x.txt", "c:/users/" + "jdoe/AppData/x",
                     "C:\\Users\\" + "KIMBER~1\\AppData\\Local\\Temp", "cd C:\\" + "mdm-wt\\task",
                     "D:/" + "mdm-wt/rd", "read notes/" + "CLAUDE.private.md",
                     "E:\\dev\\" + ".mdm-dev\\a.key", "/home/" + "ann/.mdm-dev/openrouter.key",
                     "the key in `k/" + "amo.txt`", "copy ./k\\" + "sign.p12",
                     "D:\\Projects\\misterdownloadmanager\\" + "k\\x"):
            with self.subTest(line=line):
                self.assertTrue(find("private-path", {"docs/a.md": line}), line)

    def test_examples_and_variables_pass(self):
        lines = ["C:\\Users\\you\\AppData\\Local\\MDM", "C:\\Users\\a\\Downloads",
                 "C:\\Users\\Someone\\file.zip", "C:\\Users\\%USERNAME%\\x", "C:\\Users\\<name>\\x",
                 "%USERPROFILE%\\.mdm-dev\\openrouter.key", "$env:USERPROFILE\\.mdm-dev\\zig",
                 "Path.home() / \".mdm-dev\"", "https://web.telegram.org/k/d/1", "a = b/k/c",
                 "(`k/` at the root) is ignored", "/k/", "1k/s"]
        self.assertEqual(find("private-path", {"docs/a.md": "\n".join(lines)}), [])

    def test_vendored_code_is_skipped(self):
        self.assertEqual(find("private-path", {"website/vendor/x.min.js": "a(k/" + "_)"}), [])

    def test_message_is_generic(self):
        line = "C:\\Users\\" + "Kimberly\\x"
        got = find("private-path", {"docs/a.md": line})
        self.assertNotIn("Kimberly", got[0].what)
        self.assertIn("a local private path", got[0].what)


class SecurityWording(unittest.TestCase):
    def test_warns_on_added_changelog_lines_only(self):
        text = "- Fixed a path traversal in archives.\n- An old CVE-2024-1234 note.\n- Proxies honour their bypass list.\n"
        got = find("security-wording", {"CHANGELOG.md": text}, {"CHANGELOG.md": {1, 3}})
        self.assertEqual([f.line for f in got], [1])
        self.assertEqual(L.BY_ID["security-wording"].level, "warning")

    def test_fragments_and_other_files(self):
        files = {"changes/123.md": "Closes an XSS in the page.\n", "docs/a.md": "an exploit\n"}
        got = find("security-wording", files, {"changes/123.md": {1}, "docs/a.md": {1}})
        self.assertEqual([f.path for f in got], ["changes/123.md"])

    def test_a_warning_never_fails_the_run(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            git = lambda *a: subprocess.run(["git", *a], cwd=root, check=True, capture_output=True)
            git("init", "-q")
            git("config", "user.email", "t@example.com")
            git("config", "user.name", "t")
            (root / "CHANGELOG.md").write_text("# Changes\n", encoding="utf-8")
            git("add", "-A")
            git("commit", "-qm", "base")
            (root / "CHANGELOG.md").write_text("# Changes\n- Fixed an injection.\n", encoding="utf-8")
            git("commit", "-qam", "change")
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                code = L.main(["--root", d, "--base", "HEAD^", "--only", "security-wording"])
            self.assertEqual(code, 0, out.getvalue())
            self.assertIn("(a warning only)", out.getvalue())


class BidiJoin(unittest.TestCase):
    def test_fires_on_a_value_joined_to_translated_text(self):
        for line in ('let s = format!("{}: {}", crate::i18n::t("Error"), e);',
                     'let s = format!("{label} ({})", tc("menu", "Open"), site);',
                     'out.push(format!("{} {name}", t("Name")));'):
            with self.subTest(line=line):
                got = find("bidi-join", {"crates/app/src/x.rs": line + "\n"}, {"crates/app/src/x.rs": {1}})
                self.assertEqual([f.line for f in got], [1])

    def test_quiet_on_isolated_values_fmt_and_one_placeholder(self):
        lines = [
            'format!("{}: {}", crate::i18n::t("Error"), crate::i18n::isolate(e))',
            'format!("{} {}", t("Size"), crate::i18n::ltr(&size))',
            'crate::i18n::fmt(crate::i18n::t("Free: {size}"), &[("size", &s)])',
            'format!("{} ...", crate::i18n::t("Open"))',
            'format!("{a}{{b}}", a = name)',
            'format!("{}: {}", self.t(x), y)',
        ]
        files = {"crates/app/src/x.rs": "\n".join(lines) + "\n"}
        self.assertEqual(find("bidi-join", files, {"crates/app/src/x.rs": set(range(1, 7))}), [])

    def test_marked_tests_and_other_crates(self):
        line = 'format!("{} {}", crate::i18n::t("Done"), n)'
        files = {
            "crates/app/src/a.rs": f"// bidi-join-ok: a count, no letters\n{line}\n",
            "crates/app/src/b.rs": f"fn f() {{}}\n#[cfg(test)]\nmod tests {{\n    {line}\n}}\n",
            "crates/engine/src/c.rs": line + "\n",
        }
        added = {"crates/app/src/a.rs": {2}, "crates/app/src/b.rs": {4}, "crates/engine/src/c.rs": {1}}
        self.assertEqual(find("bidi-join", files, added), [])


class DocLinks(unittest.TestCase):
    DOCS = {"docs/a.md": "# Proxy / Socks\n## Proxy / Socks\n### `--cli` and [more](a.md)\n"
                         "## Own {#not-running}\n<a id=\"old\"></a>\n```\n# not a heading\n```\n",
            "docs/images/x.webp": "", "README.md": "", "website/content/features/rss.md": "# RSS\n"}

    def bad(self, link: str, where: str = "docs/b.md") -> list[str]:
        return [f.what for f in find("doc-links", {**self.DOCS, where: link})]

    def test_good_links_pass(self):
        for link in ("[a](a.md)", "[a](a.md#proxy--socks)", "[a](a.md#proxy--socks-1)",
                     "[a](a.md#--cli-and-more)", "[a](a.md#not-running)", "[a](a.md#old)",
                     "![x](images/x.webp)", "[r](../README.md)", "[s](https://x.org/nope)",
                     "[t](#top)\n# Top", "`[c](nowhere.md)`", "[f](/features/rss.html)",
                     "[h](/help/a.html#proxy--socks)", "[u](/news.html)", "[g]({{REPO}}/x)",
                     "[d](images/)", "[ref]: a.md#old", "<a href=\"a.md\">a</a>"):
            with self.subTest(link=link):
                self.assertEqual(self.bad(link), [])

    def test_dead_links_fire(self):
        for link in ("[a](c.md)", "[a](a.md#proxy-socks)", "[a](a.md#not-a-heading)",
                     "![x](images/y.webp)", "[t](#nowhere)", "[f](/features/nope.html)",
                     "[h](/help/a.html#nope)", "[ref]: gone.md"):
            with self.subTest(link=link):
                self.assertEqual(len(self.bad(link)), 1, link)

    def test_site_pages_resolve_as_the_site_does(self):
        self.assertEqual(self.bad("[r](rss.html)", "website/content/features/x.md"), [])
        self.assertEqual(len(self.bad("[r](gone.html)", "website/content/features/x.md")), 1)
        self.assertEqual(self.bad('<svg><use href="#i-star"/></svg>', "website/index.html"), [])

    def test_out_of_scope_files_skipped(self):
        self.assertEqual(self.bad("[a](c.md)", "tools/x/README.md"), [])
        self.assertEqual(self.bad("[a](c.md)", "website/vendor/x.md"), [])


class Changelog(unittest.TestCase):
    LOG = "# Changelog\n\n## [Unreleased]\n\nA note.\n\n## [0.1.0] - 2026-01-01\n\n### Added\n\n- Old.\n"

    def test_fragments_and_a_clean_unreleased_pass(self):
        files = {"CHANGELOG.md": self.LOG, "changes/README.md": "# How to add one\n",
                 "changes/fix-x.md": "### Fixed\n\n- **X**: fixed.\n  wrapped\n"}
        self.assertEqual(find("changelog", files), [])

    def test_fires_on_bad_fragments_and_entries_in_unreleased(self):
        files = {"CHANGELOG.md": self.LOG.replace("A note.\n", "A note.\n\n### Fixed\n\n- Here.\n"),
                 "changes/two.md": "### Fixed\n\n- One.\n- Two.\n",
                 "changes/fixes.md": "### Fixes\n\n- One.\n",
                 "changes/deep/x.md": "### Fixed\n\n- One.\n"}
        got = [(f.path, f.line, f.what.split(";")[0]) for f in find("changelog", files)]
        self.assertEqual(got, [
            ("changes/deep/x.md", 0, "a file in a folder of changes/"),
            ("changes/fixes.md", 1, "`### Fixes` isn't a section the changelog has: one of `### Added`, `### Changed`, `### Deprecated`, `### Removed`, `### Fixed`, `### Security`"),
            ("changes/two.md", 4, "a second entry"),
            ("CHANGELOG.md", 7, "an entry written in CHANGELOG.md's [Unreleased]"),
            ("CHANGELOG.md", 9, "an entry written in CHANGELOG.md's [Unreleased]"),
        ])


class Allowlist(unittest.TestCase):
    FILES = {"crates/engine/src/x.rs": "#[allow(unsafe_code)]\n"}

    def test_stale_entry_fails(self):
        allow = "unsafe-code | crates/engine/src/gone.rs | | was removed\n"
        _, errors = L.run(L.Tree(files=self.FILES), [L.BY_ID["unsafe-code"]], allow)
        self.assertTrue(any("matches nothing" in e for e in errors), errors)

    def test_entry_needs_a_reason_and_a_rule(self):
        _, errors = L.run(L.Tree(files={}), L.RULES, "unsafe-code | a.rs | |\nno-such | a | b | c\n")
        self.assertEqual(len(errors), 2, errors)

    def test_needle_must_be_on_the_line(self):
        allow = "unsafe-code | crates/engine/src/x.rs | something else | a reason\n"
        left, _ = L.run(L.Tree(files=self.FILES), [L.BY_ID["unsafe-code"]], allow)
        self.assertEqual(len(left), 1)


class Diff(unittest.TestCase):
    def test_added_lines(self):
        diff = ("diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -1,0 +2,3 @@\n+a\n+b\n+c\n"
                "@@ -9 +12 @@\n-x\n+y\ndiff --git a/gone.rs b/gone.rs\n--- a/gone.rs\n+++ /dev/null\n"
                "@@ -1 +0,0 @@\n-z\n")
        self.assertEqual(L.added_lines(diff), {"x.rs": {2, 3, 4, 12}})

    def test_report_says_why_and_how(self):
        f = L.Finding("data-dir", "tools/x.sh", 3, "starts MDM", "run it")
        text = L.report([f], [], annotate=True)
        self.assertIn("tools/x.sh:3: [data-dir]", text)
        self.assertIn("why: ", text)
        self.assertIn("fix: ", text)
        self.assertIn("data-dir-ok: <reason>", text)
        self.assertIn("::error file=tools/x.sh,line=3", text)


class EnglishRow(unittest.TestCase):
    def test_new_unmarked_english_row_fails(self):
        new = {("menu", "Open the folder"): ("Open the folder", False)}
        self.assertEqual(len(reviewed_guard.english_rows("de.tsv", {}, new, [])), 1)

    def test_machine_changed_translated_and_allowed_pass(self):
        new = {("menu", "Open the folder"): ("Open the folder", True),
               ("menu", "&Open"): ("Ö&ffnen", False),
               ("menu", "{name}: {error}"): ("{name}: {error}", False),
               ("menu", "Mister Download Manager"): ("Mister Download Manager", False),
               ("menu", "Status"): ("Status", False)}
        old = {("menu", "Status"): ("Status", True)}
        allowed = reviewed_guard.english_allowed(
            "english-row | i18n/*.tsv | Mister Download Manager | the program's name\n")
        self.assertEqual(reviewed_guard.english_rows("de.tsv", old, new, allowed), [])

    def test_accelerator_does_not_hide_a_copy(self):
        new = {("menu", "&Open the folder"): ("Open the &folder", False)}
        self.assertEqual(len(reviewed_guard.english_rows("fr.tsv", {}, new, [])), 1)


class Repository(unittest.TestCase):
    def test_the_tree_passes_every_rule(self):
        allow = (ROOT / L.ALLOWLIST).read_text(encoding="utf-8")
        left, errors = L.run(L.Tree(root=ROOT), L.RULES, allow)
        self.assertEqual((left, errors), ([], []), L.report(left, errors, annotate=False))


if __name__ == "__main__":
    unittest.main()
