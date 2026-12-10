fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        // FIFA Online 3 (fifazf.exe) runs elevated as Administrator; Windows UIPI blocks
        // PrintWindow and PostMessageW from non-elevated processes (ERROR_ACCESS_DENIED).
        // Embed an Administrator UAC manifest in the GUI binary so background capture & clicks work.
        println!("cargo:rustc-link-arg-bin=fo3autoclick=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bin=fo3autoclick=/MANIFESTUAC:level='requireAdministrator'");
    }
}
