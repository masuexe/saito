//! The software the app is made of, for its About screen (docs/app.md §18): every package built into the app
//! for the target being built, each with its name, version, license, repository and the license files it
//! ships, and the fonts the UI bundles with theirs. The packages are those `cargo tree -p saito` lists, with
//! the features a build of the app alone gives them (not the tools that build or test it), and the sources of
//! a library a build script compiles into it (a `*-src` package: SDL's, Luau's); `cargo metadata` says where
//! each is. Written to `licenses.rs`: the texts once each (many packages ship the same), the packages by
//! name, each with its files' names and texts. The workspace's own crates are saito's, and are none of it.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The fonts the UI and the battle's drawing bundle, each with its license and its license files (from the
/// workspace's root: its own, then the notices of the fonts it is made from, which come with it). The digit and
/// chip code fonts are saito's own (the game's digits and codes traced: their folders' READMEs), under the
/// repository's license.
const FONTS: [(&str, &str, &[&str]); 11] = [
    ("Bungee", "OFL-1.1", &["crates/saito-render/fonts/bungee/OFL.txt"]),
    ("Chakra Petch", "OFL-1.1", &["crates/saito-ui/fonts/chakra-petch/OFL.txt"]),
    ("Corporate Logo", "OFL-1.1", &["crates/saito-ui/fonts/corporate-logo/OFL.txt"]),
    ("Fusion Pixel", "OFL-1.1", &FUSION_PIXEL),
    ("M PLUS 1 Code", "OFL-1.1", &["crates/saito-render/fonts/mplus1code/OFL.txt"]),
    ("MuzaiPixel", "OFL-1.1", &["crates/saito-render/fonts/muzai-pixel/OFL.txt"]),
    ("Noto Sans CJK", "OFL-1.1", &["crates/saito-render/fonts/noto-sans-cjk/OFL.txt"]),
    ("Saito Banner Digits", "MPL-2.0", &["LICENSE"]),
    ("Saito Chip Codes", "MPL-2.0", &["LICENSE"]),
    ("Saito Digits", "MPL-2.0", &["LICENSE"]),
    ("Saito Slot Codes", "MPL-2.0", &["LICENSE"]),
];

/// Fusion Pixel's license, and the notices of the fonts it is stitched from (its release's LICENSES).
const FUSION_PIXEL: [&str; 4] = [
    "crates/saito-render/fonts/fusion-pixel/OFL.txt",
    "crates/saito-render/fonts/fusion-pixel/LICENSES/ark-pixel/OFL.txt",
    "crates/saito-render/fonts/fusion-pixel/LICENSES/cubic-11/OFL.txt",
    "crates/saito-render/fonts/fusion-pixel/LICENSES/galmuri/LICENSE.txt",
];

/// A package's license files: by name, in its folder, in a `LICENSES` folder, or in a folder of its own (a
/// library it builds from source keeps its license there: SDL's, Luau's).
fn is_license_file(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    ["LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"].iter().any(|start| name.starts_with(start))
}

fn license_files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return found };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_file() && is_license_file(&name) {
            found.push(path);
        } else if path.is_dir() {
            let inner = std::fs::read_dir(&path).into_iter().flatten().flatten();
            let mut inner: Vec<PathBuf> = inner.map(|e| e.path()).filter(|p| p.is_file()).collect();
            inner.sort();
            let all = name.eq_ignore_ascii_case("LICENSES");
            found.extend(inner.into_iter().filter(|p| all || p.file_name().is_some_and(|n| is_license_file(&n.to_string_lossy()))));
        }
    }
    found
}

struct Package {
    name: String,
    version: String,
    license: String,
    repository: String,
    /// Each license file: its name in the package, and its text's place in the texts.
    texts: Vec<(String, usize)>,
}

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let root = manifest.join("../..");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets it"));
    let target = std::env::var("TARGET").expect("cargo sets it");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=SAITO_CANARY");
    println!("cargo:rerun-if-env-changed=SAITO_ENABLE_GP_EDITOR");
    println!("cargo:rustc-check-cfg=cfg(gp_editor)");
    let native = std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32");
    let canary = matches!(std::env::var("SAITO_CANARY").as_deref(), Ok("1" | "true" | "TRUE" | "True"));
    println!("cargo:rerun-if-env-changed=SAITO_ENABLE_PON");
    println!("cargo:rustc-check-cfg=cfg(pon)");
    if native && (canary || std::env::var("SAITO_ENABLE_PON").as_deref() == Ok("1")) {
        println!("cargo:rustc-cfg=pon");
    }
    let preview = std::env::var("SAITO_ENABLE_GP_EDITOR").as_deref() == Ok("1");
    if native && (canary || preview) {
        println!("cargo:rustc-cfg=gp_editor");
    }
    println!("cargo:rerun-if-env-changed=SAITO_VERSION");
    println!("cargo:rerun-if-env-changed=SAITO_GIT_SHA");
    println!("cargo:rerun-if-changed={}", root.join("Cargo.lock").display());
    println!("cargo:rerun-if-changed={}", manifest.join("Cargo.toml").display());
    for file in FONTS.iter().flat_map(|(_, _, files)| files.iter()) {
        println!("cargo:rerun-if-changed={}", root.join(file).display());
    }

    let run = |args: &[&str]| -> Vec<u8> {
        let output = std::process::Command::new(&cargo).args(args).arg("--manifest-path").arg(root.join("Cargo.toml")).output().expect("cargo runs");
        assert!(output.status.success(), "cargo {} failed: {}", args[0], String::from_utf8_lossy(&output.stderr));
        output.stdout
    };
    // (Each package as `cargo tree` prints it: "name vVersion", then where it is from unless the registry.)
    let tree = |edges: &str| -> BTreeSet<(String, String)> {
        let out = run(&["tree", "-p", "saito", "-e", edges, "--target", &target, "--prefix", "none", "-f", "{p}", "--offline"]);
        String::from_utf8_lossy(&out)
            .lines()
            .filter_map(|line| {
                let mut words = line.split(' ');
                Some((words.next()?.to_string(), words.next()?.strip_prefix('v')?.to_string()))
            })
            .collect()
    };
    let mut built = tree("normal");
    built.extend(tree("normal,build").into_iter().filter(|(name, _)| name.ends_with("-src")));

    let metadata: serde_json::Value = serde_json::from_slice(&run(&["metadata", "--format-version", "1", "--offline", "--filter-platform", &target])).expect("cargo metadata's JSON");
    let members: BTreeSet<&str> = metadata["workspace_members"].as_array().expect("members").iter().filter_map(|m| m.as_str()).collect();

    let mut texts: Vec<String> = Vec::new();
    let mut text_of = |text: String| -> usize {
        let text = text.replace("\r\n", "\n").trim().to_string();
        match texts.iter().position(|t| *t == text) {
            Some(at) => at,
            None => {
                texts.push(text);
                texts.len() - 1
            }
        }
    };
    let mut list: Vec<Package> = Vec::new();
    for p in metadata["packages"].as_array().expect("packages") {
        let (name, version) = (p["name"].as_str().unwrap_or(""), p["version"].as_str().unwrap_or(""));
        if members.contains(p["id"].as_str().unwrap_or("")) || !built.contains(&(name.to_string(), version.to_string())) {
            continue;
        }
        let dir = Path::new(p["manifest_path"].as_str().expect("a manifest")).parent().expect("its folder").to_path_buf();
        let mut files = license_files(&dir);
        if let Some(file) = p["license_file"].as_str() {
            let file = dir.join(file);
            if !files.contains(&file) {
                files.push(file);
            }
        }
        let texts = files
            .iter()
            .filter_map(|f| {
                let name = f.strip_prefix(&dir).unwrap_or(f).to_string_lossy().replace('\\', "/");
                std::fs::read(f).ok().map(|b| (name, text_of(String::from_utf8_lossy(&b).into_owned())))
            })
            .collect();
        list.push(Package {
            name: name.to_string(),
            version: version.to_string(),
            license: p["license"].as_str().unwrap_or("").to_string(),
            repository: p["repository"].as_str().unwrap_or("").to_string(),
            texts,
        });
    }
    list.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()).then_with(|| a.version.cmp(&b.version)));
    let fonts: Vec<Package> = FONTS
        .iter()
        .map(|(name, license, files)| {
            // (Each file by its path in the font's folder: OFL.txt, LICENSES/galmuri/LICENSE.txt.)
            let folder = Path::new(files[0]).parent().unwrap_or(Path::new(""));
            let texts = files
                .iter()
                .map(|file| {
                    let text = std::fs::read_to_string(root.join(file)).unwrap_or_else(|e| panic!("can't read {file}: {e}"));
                    let shown = Path::new(file).strip_prefix(folder).map_or_else(|_| file.to_string(), |p| p.to_string_lossy().into_owned());
                    (shown, text_of(text))
                })
                .collect();
            Package { name: name.to_string(), version: String::new(), license: license.to_string(), repository: String::new(), texts }
        })
        .collect();

    let mut rs = String::from("// Written by build.rs: the software the app is made of.\n\n");
    let write_list = |rs: &mut String, name: &str, list: &[Package]| {
        writeln!(rs, "pub static {name}: &[Software] = &[").unwrap();
        for p in list {
            writeln!(rs, "    Software {{ name: {:?}, version: {:?}, license: {:?}, repository: {:?}, texts: &{:?} }},", p.name, p.version, p.license, p.repository, p.texts).unwrap();
        }
        writeln!(rs, "];\n").unwrap();
    };
    write_list(&mut rs, "PACKAGES", &list);
    write_list(&mut rs, "FONTS", &fonts);
    writeln!(rs, "pub static TEXTS: &[&str] = &[").unwrap();
    for text in &texts {
        writeln!(rs, "    {text:?},").unwrap();
    }
    writeln!(rs, "];").unwrap();
    std::fs::write(out.join("licenses.rs"), rs).expect("licenses.rs written");

    // The same as a text file, which a packaged app ships beside the program (packaging/: it finds the file
    // through cargo's `build-script-executed` message, which names this script's OUT_DIR).
    let mut txt = String::from("The software saito is made of, each with its license (also on its About screen).\n\n");
    for p in fonts.iter().chain(&list) {
        let version = if p.version.is_empty() { String::new() } else { format!(" {}", p.version) };
        writeln!(txt, "{}{version}: {}{}", p.name, p.license, if p.repository.is_empty() { String::new() } else { format!(", {}", p.repository) }).unwrap();
        for (file, at) in &p.texts {
            writeln!(txt, "    {file}: text {}", at + 1).unwrap();
        }
    }
    for (at, text) in texts.iter().enumerate() {
        writeln!(txt, "\n\n==== Text {} ====\n\n{text}", at + 1).unwrap();
    }
    std::fs::write(out.join("licenses.txt"), txt).expect("licenses.txt written");

    windows_icon();
    windows_stack_size();
    android_builtins();
}

/// Reserve a 4 MB main-thread stack on Windows (default is 1 MB), giving Slint's generated UI
/// item trees and tokio/winit/femtovg call chains ample headroom alongside the UI split (S-182).
fn windows_stack_size() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => println!("cargo:rustc-link-arg-bin=saito=/STACK:4194304"),
        Ok("gnu") => println!("cargo:rustc-link-arg-bin=saito=-Wl,--stack,4194304"),
        _ => {}
    }
}

/// The Windows program's icon, from the .ico `$SAITO_WINDOWS_ICON` names (packaging/icons.sh makes it from
/// docs/logo/saito-icon.svg). Without it the program has no icon of its own: a build for development.
fn windows_icon() {
    println!("cargo:rerun-if-env-changed=SAITO_WINDOWS_ICON");
    let Some(icon) = std::env::var_os("SAITO_WINDOWS_ICON") else { return };
    println!("cargo:rerun-if-changed={}", Path::new(&icon).display());
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon(&icon.to_string_lossy()).compile().expect("the icon's resource compiles");
    #[cfg(not(windows))]
    println!("cargo:warning=SAITO_WINDOWS_ICON is set, but a Windows program's icon is compiled on Windows only");
}

/// Android's library: the NDK's compiler-rt builtins linked in. rustc links with `-nodefaultlibs`, and C the library
/// compiles calls their outline atomics (aws-lc's, under str0m's DTLS: `__aarch64_cas4_acq_rel`), which nothing else
/// then defines. Where the archive is, the NDK's clang says (the one cc compiles the target's C with).
fn android_builtins() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("android") {
        return;
    }
    let clang = cc::Build::new().cargo_metadata(false).get_compiler();
    let said = std::process::Command::new(clang.path())
        .args(clang.args())
        .args(["-rtlib=compiler-rt", "-print-libgcc-file-name"])
        .output()
        .expect("the NDK's clang runs");
    let builtins = String::from_utf8(said.stdout).expect("a path");
    let builtins = builtins.trim();
    assert!(Path::new(builtins).is_file(), "no compiler-rt builtins at {builtins}");
    println!("cargo:rustc-link-arg={builtins}");
    println!("cargo:rerun-if-env-changed=CC_aarch64_linux_android");
    println!("cargo:rerun-if-env-changed=ANDROID_NDK_HOME");
}
