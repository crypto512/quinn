use cfg_aliases::cfg_aliases;

fn main() {
    // Setup cfg aliases
    cfg_aliases! {
        // Platforms
        apple: {
            any(
                target_os = "macos",
                target_os = "ios",
                target_os = "tvos",
                target_os = "visionos",
                target_os = "watchos"
            )
        },
        bsd: {
            any(
                target_os = "freebsd",
                target_os = "openbsd",
                target_os = "netbsd"
            )
        },
        solarish: {
            any(
                target_os = "solaris",
                target_os = "illumos"
            )
        },
        // Convenience aliases
        apple_fast: { all(apple, feature = "fast-apple-datapath") },
        apple_slow: { all(apple, not(feature = "fast-apple-datapath")) },
        wasm_browser: { all(target_family = "wasm", target_os = "unknown") },
    }

    // `freebsd_uso` is a FreeBSD-only marker: set when the freebsd-USO
    // kernel patches (https://github.com/crypto512/freebsd-uso) — which
    // port the Linux UDP_SEGMENT / UDP_GRO ABI to FreeBSD — are detected
    // in the system UDP header. Linux/Android keep their original
    // `cfg(target_os = "linux" / "android")` gates untouched.
    println!("cargo:rustc-check-cfg=cfg(freebsd_uso)");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("freebsd") {
        probe_freebsd_uso();
    }
}

/// Probe `<netinet/udp.h>` for the freebsd-USO patch markers and, if
/// present, emit `cfg(freebsd_uso)` plus an `OUT_DIR/freebsd_uso.rs`
/// file defining `UDP_SEGMENT` / `UDP_GRO` from the values parsed out
/// of the header (so the source never hardcodes them).
fn probe_freebsd_uso() {
    println!("cargo:rerun-if-env-changed=TUNRS_DISABLE_FREEBSD_USO");
    let disabled = std::env::var("CARGO_FEATURE_DISABLE_FREEBSD_USO").is_ok()
        || std::env::var("TUNRS_DISABLE_FREEBSD_USO").is_ok();

    for path in ["/usr/include/netinet/udp.h", "/usr/src/sys/netinet/udp.h"] {
        println!("cargo:rerun-if-changed={path}");
        if disabled {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(path) else {
            continue;
        };
        let (Some(seg), Some(gro)) = (
            parse_define(&src, "UDP_SEGMENT"),
            parse_define(&src, "UDP_GRO"),
        ) else {
            continue;
        };
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        std::fs::write(
            out.join("freebsd_uso.rs"),
            format!(
                "pub(super) const UDP_SEGMENT: libc::c_int = {seg};\n\
                 pub(super) const UDP_GRO: libc::c_int = {gro};\n"
            ),
        )
        .expect("write freebsd_uso.rs");
        println!("cargo:rustc-cfg=freebsd_uso");
        return;
    }
}

/// Extract the integer value of `#define <name> <int>` from a C header.
/// Returns `None` if the macro is missing or its value isn't a plain
/// decimal/hex integer literal (which is all the freebsd-USO patches use).
/// Tolerates surrounding parens and trailing C integer suffixes like
/// `u`, `U`, `L`, `UL` (e.g. `(103)`, `0x67UL`).
fn parse_define(src: &str, name: &str) -> Option<i32> {
    for line in src.lines() {
        let Some(rest) = line.trim_start().strip_prefix('#') else {
            continue;
        };
        let mut tokens = rest.split_whitespace();
        if tokens.next() != Some("define") || tokens.next() != Some(name) {
            continue;
        }
        let raw = tokens
            .next()?
            .trim_matches(|c: char| !c.is_ascii_alphanumeric());
        return if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
            i32::from_str_radix(hex.trim_end_matches(|c: char| !c.is_ascii_hexdigit()), 16).ok()
        } else {
            raw.trim_end_matches(|c: char| !c.is_ascii_digit())
                .parse()
                .ok()
        };
    }
    None
}
