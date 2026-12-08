use std::{env, fs, path::Path, process::Command};

fn main() {
    check(Path::new("src"));
    check(Path::new("build.rs"));
    embed_locales();
    embed_icon();
}

fn check(path: &Path) {
    println!("cargo:rerun-if-changed={}", path.display());
    if path.is_dir() {
        for entry in fs::read_dir(path).expect("read Rust source directory") {
            check(&entry.expect("read Rust source entry").path());
        }
    } else if path.extension().is_some_and(|ext| ext == "rs") {
        let source = fs::read_to_string(path).expect("read Rust source");
        let lines = source.lines().count();
        assert!(
            lines <= 200,
            "{}: {lines} lines (maximum: 200)",
            path.display()
        );
    }
}

fn embed_locales() {
    println!("cargo:rerun-if-changed=locales");
    let mut files: Vec<_> = fs::read_dir("locales")
        .expect("read locale directory")
        .map(|entry| entry.expect("read locale entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    let sources: Vec<_> = files
        .into_iter()
        .map(|path| {
            let tag = path
                .file_stem()
                .unwrap()
                .to_str()
                .expect("locale tag")
                .to_owned();
            let json = fs::read_to_string(path).expect("read locale JSON");
            (tag, json)
        })
        .collect();
    let out =
        Path::new(&env::var_os("OUT_DIR").expect("Cargo output directory")).join("locales.rs");
    fs::write(out, format!("&{sources:?}")).expect("embed translations");
}

fn embed_icon() {
    println!("cargo:rerun-if-changed=Codex.ico");
    println!("cargo:rerun-if-changed=switcher.rc");
    let sdk = Path::new(&env::var_os("ProgramFiles(x86)").expect("Windows SDK directory"))
        .join("Windows Kits/10/bin");
    let compiler = fs::read_dir(sdk)
        .expect("Windows SDK bin directory")
        .flatten()
        .map(|entry| entry.path().join("x64/rc.exe"))
        .filter(|path| path.is_file())
        .max()
        .expect("Windows SDK rc.exe");
    let resource =
        Path::new(&env::var_os("OUT_DIR").expect("Cargo output directory")).join("switcher.res");
    let status = Command::new(compiler)
        .args(["/nologo", "/fo"])
        .arg(&resource)
        .arg("switcher.rc")
        .status()
        .expect("run Windows resource compiler");
    assert!(status.success(), "compile application icon");
    println!("cargo:rustc-link-arg={}", resource.display());
}
