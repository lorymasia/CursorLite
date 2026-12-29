fn main() {
    for f in [
        "Cargo.toml",
        "resources/app.rc",
        "resources/app.manifest",
        "assets/cursor.ico",
    ] {
        println!("cargo:rerun-if-changed={f}")
    }
    let sdk = std::path::PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap())
        .join("Windows Kits/10/bin");
    let rc = sdk
        .read_dir()
        .unwrap()
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.exists())
        .max()
        .unwrap();
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let res = out.join("app.res");
    let version = env!("CARGO_PKG_VERSION");
    let [major, minor, patch] = [
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
    ]
    .map(|part| {
        part.parse::<u16>()
            .expect("Windows version components must fit in 16 bits")
    });
    std::fs::write(
        out.join("cursorlite_version.h"),
        format!(
            "#define VERSION_NUM {major},{minor},{patch},0\n#define VERSION_TEXT \"{version}\"\n"
        ),
    )
    .unwrap();
    assert!(
        std::process::Command::new(rc)
            .args(["/nologo", "/I"])
            .arg(&out)
            .arg("/fo")
            .arg(&res)
            .arg("resources/app.rc")
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-arg={}", res.display());
    println!("cargo:rustc-link-arg=/MANIFEST:NO");
}
