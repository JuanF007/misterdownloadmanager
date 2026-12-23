// Link the GUI with Windows subsystem version 5.02 (D-008). Windows gives windows of programs
// linked this way the legacy frame metrics — dialogs get IDM's fixed frame (3 px borders,
// 26 px caption, measured: 566×122 outer for a 560×93 client) instead of the padded modern
// frame (8 px, 31 px). Resizable windows keep their 8 px frame, as IDM's main window has.
//
// Also embeds the exe's icon (Explorer, taskbar before the window sets its own) and version
// info.
fn main() {
    catalogs();
    commit();
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let windows = os == "windows";
    // `cfg(gpu)`: wgpu is built, with this system's own graphics API (renderer.rs, #89, #206):
    // Direct3D 12 on Windows, Vulkan on Linux, Metal on macOS (Cargo.toml). Not in Windows 7's
    // builds (target vendor `win7`): no Direct3D 12 there, OpenGL only (docs/windows-7.md).
    println!("cargo::rustc-check-cfg=cfg(gpu)");
    // `cfg(self_update)`: Android's own updater (android/selfupdate.rs, phoneupdate.rs), in the
    // full edition's build and its tests here, never in the Google Play edition's.
    println!("cargo::rustc-check-cfg=cfg(self_update)");
    if (os == "android" || std::env::var_os("CARGO_FEATURE_ANDROID_CORE").is_some()) && !play() {
        println!("cargo::rustc-cfg=self_update");
    }
    let win7 = std::env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("win7");
    if matches!(os.as_str(), "windows" | "linux" | "macos") && !win7 {
        println!("cargo::rustc-cfg=gpu");
    }
    if windows && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/SUBSYSTEM:WINDOWS,5.02");
        // OpenGL's DLL is loaded at its first use, not as the program starts (#476): where there
        // is no graphics card, MDM can load Mesa's software OpenGL (llvmpipe) from its data
        // folder first, and every OpenGL call goes to it (win32.rs `load_mesa`). Loaded at
        // start, Windows' own would be the one in use, whatever MDM loaded after.
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:opengl32.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
    // The icon and version info (a Windows program's only; the resource compiler runs on Windows
    // only), shared with the helper programs' build scripts.
    #[cfg(windows)]
    mdm_version::winres::embed("assets/icons/app/mdm.ico", "Mister Download Manager");
}

/// The Google Play edition's build (edition.rs).
fn play() -> bool {
    std::env::var_os("CARGO_FEATURE_PLAY").is_some()
}

/// The context of Android's updater's own texts (`tc("updater", …)`): their rows are left out of
/// the Google Play edition, which has no updater.
const UPDATER: &str = "updater";

/// Embed every translation catalog, `i18n/<locale>.tsv` at the repository root (craft-i18n's
/// format; D-019), each language packed on its own, so MDM unpacks only the one it shows
/// (`i18n::load`, #2445; all of them unpacked took 22 MB):
///
/// - `OUT_DIR/catalogs.br`: brotli streams (quality 11) one after the other. First the context
///   and source text of every row, once for all languages (the two columns each catalog
///   repeats), one per line; then each language's rows, each as `\x1f<n>\t<translation>`, `<n>`
///   the line of its context and source text in the first stream, left out when it is the line
///   after the previous row's. 23 MB of text in 2.9 MB, a little less than one stream of them all;
/// - `OUT_DIR/catalogs.rs`: each locale's code and the range of its stream in `catalogs.br`;
///   `OUT_DIR/catalog_keys.rs` the range of the first one.
///
/// The comment lines (`#`: translators' notes, `#, machine`) are more than half of the text and
/// craft-i18n skips them unread, so they are blanked, each kept as an empty line so a problem's
/// "line N" still points into the catalog file. A line that isn't a row of three columns is
/// kept as it is, for craft-i18n to report.
fn catalogs() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../i18n");
    println!("cargo:rerun-if-changed={}", root.display());
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    // Every row's context and source text (joined by a tab), in the order first met, and the
    // line of each.
    let mut keys: Vec<String> = Vec::new();
    let mut key_line: std::collections::HashMap<String, usize> = Default::default();
    // Each language's code and its rows, encoded as above.
    let mut encoded: Vec<(String, String)> = Vec::new();
    if let Ok(dir) = std::fs::read_dir(&root) {
        let mut files: Vec<_> = dir.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            let (Some(stem), Some("tsv")) = (
                path.file_stem().and_then(|s| s.to_str()).map(str::to_owned),
                path.extension().and_then(|s| s.to_str()),
            ) else {
                continue;
            };
            // `en.tsv` lists the source texts (for translators and checks); English needs no
            // catalog at run time. `languages.tsv` is the list of languages, not a catalog.
            if stem == "en" || stem == "languages" {
                continue;
            }
            println!("cargo:rerun-if-changed={}", path.display());
            let text = std::fs::read_to_string(&path).expect("a translation catalog");
            let mut lines = Vec::new();
            let mut next = 0;
            for line in text.split('\n') {
                assert!(
                    !line.starts_with('\x1f'),
                    "{}: a line starts with U+001F",
                    path.display()
                );
                if line.starts_with('#') {
                    lines.push(String::new());
                    continue;
                }
                let mut columns = line.splitn(3, '\t');
                let (Some(context), Some(source), Some(translation)) =
                    (columns.next(), columns.next(), columns.next())
                else {
                    lines.push(line.to_owned());
                    continue;
                };
                if context == UPDATER && play() {
                    lines.push(String::new());
                    continue;
                }
                let key = format!("{context}\t{source}");
                let n = *key_line.entry(key.clone()).or_insert_with(|| {
                    keys.push(key);
                    keys.len() - 1
                });
                lines.push(if n == next {
                    format!("\x1f\t{translation}")
                } else {
                    format!("\x1f{n}\t{translation}")
                });
                next = n + 1;
            }
            encoded.push((stem, lines.join("\n")));
        }
    }
    // Quality 11 is slow (some 20 s for all of them on one core): the languages are packed side
    // by side, on as many threads as Cargo gives this build (`NUM_JOBS`). A catalog is under
    // 1 MB, its stream's window 1 MB.
    let pack = |text: &str| {
        let params = brotli::enc::BrotliEncoderParams {
            quality: 11,
            lgwin: 20,
            size_hint: text.len(),
            ..Default::default()
        };
        let mut packed = Vec::new();
        brotli::BrotliCompress(&mut text.as_bytes(), &mut packed, &params)
            .expect("packing the catalogs");
        packed
    };
    let threads = std::env::var("NUM_JOBS")
        .ok()
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 16);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut streams: Vec<(usize, Vec<u8>)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some((_, text)) = encoded.get(i) else {
                            break out;
                        };
                        out.push((i, pack(text)));
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("packing the catalogs"))
            .collect()
    });
    streams.sort_by_key(|(i, _)| *i);
    let mut all = pack(&keys.join("\n"));
    std::fs::write(
        out_dir.join("catalog_keys.rs"),
        format!("(0, {})\n", all.len()),
    )
    .unwrap();
    let mut rows = Vec::new();
    for ((code, _), (_, stream)) in encoded.iter().zip(&streams) {
        let start = all.len();
        all.extend_from_slice(stream);
        rows.push(format!("    ({code:?}, {start}, {}),", all.len()));
    }
    std::fs::write(out_dir.join("catalogs.br"), all).unwrap();
    std::fs::write(
        out_dir.join("catalogs.rs"),
        format!("&[\n{}\n]\n", rows.join("\n")),
    )
    .unwrap();
    languages(&root);
}

/// `i18n/languages.tsv` (D-019) as `(code, English name, own name, flag SVG)` rows, the flags
/// from `assets/flags/` embedded: `OUT_DIR/languages.rs`, for the language picker.
fn languages(root: &std::path::Path) {
    let table = root.join("languages.tsv");
    println!("cargo:rerun-if-changed={}", table.display());
    let flags = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/flags");
    println!("cargo:rerun-if-changed={}", flags.display());
    let text = std::fs::read_to_string(&table).expect("i18n/languages.tsv");
    let mut header: Vec<&str> = Vec::new();
    let mut rows = Vec::new();
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("# code\t") {
            header = std::iter::once("code").chain(h.split('\t')).collect();
            continue;
        }
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), header.len(), "i18n/languages.tsv: {line}");
        let col = |name: &str| cols[header.iter().position(|h| *h == name).expect(name)];
        let flag = flags.join(format!("{}.svg", col("flag")));
        assert!(flag.exists(), "missing flag {}", flag.display());
        let flag = flag.canonicalize().unwrap_or(flag);
        rows.push(format!(
            "    ({:?}, {:?}, {:?}, include_bytes!({:?})),",
            col("code"),
            col("english"),
            col("native"),
            flag.display().to_string()
        ));
    }
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("languages.rs");
    std::fs::write(out, format!("&[\n{}\n]\n", rows.join("\n"))).unwrap();
}

/// The commit this is built from (`MDM_COMMIT`, "unknown" outside a git checkout), for Help →
/// About and problem reports.
fn commit() {
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");
    let hash = std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=MDM_COMMIT={hash}");
}
