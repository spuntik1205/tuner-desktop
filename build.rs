//! Gives the Windows executable its icon and the name, publisher and version shown in
//! file properties, Task Manager and security prompts.

fn main() {
    println!("cargo:rerun-if-env-changed=TUNER_PACKAGED");
    println!("cargo:rerun-if-env-changed=TUNER_BUILD_VERSION");
    println!("cargo:rerun-if-changed=packaging/windows/tuner.rc");
    println!("cargo:rerun-if-changed=packaging/windows/tuner.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let part = |name: &str| std::env::var(format!("CARGO_PKG_VERSION_{name}")).unwrap();
    let macros = [
        format!("VER_MAJOR={}", part("MAJOR")),
        format!("VER_MINOR={}", part("MINOR")),
        format!("VER_PATCH={}", part("PATCH")),
        format!("VER_TEXT=\"{}\"", std::env::var("CARGO_PKG_VERSION").unwrap()),
    ];
    embed_resource::compile("packaging/windows/tuner.rc", &macros)
        .manifest_optional()
        .expect("could not embed the Windows resources");
}
