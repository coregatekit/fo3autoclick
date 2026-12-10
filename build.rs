fn main() {
    let is_windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let is_msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let is_release = std::env::var("PROFILE").as_deref() == Ok("release");

    if is_windows && is_msvc && is_release {
        // FIFA Online 3 (fifazf.exe) runs elevated as Administrator; Windows UIPI blocks
        // PrintWindow and PostMessageW from non-elevated processes (ERROR_ACCESS_DENIED).
        // Embed an Administrator UAC manifest in the release GUI binary so background capture &
        // clicks work while keeping `cargo test` runnable from a standard terminal.
        println!("cargo:rustc-link-arg-bin=fo3autoclick=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bin=fo3autoclick=/MANIFESTUAC:level='requireAdministrator'");
    }
}
