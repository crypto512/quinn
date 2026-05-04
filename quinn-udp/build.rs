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

    // Tell rustc `uso_kernel` is a known cfg name on every target, so
    // non-FreeBSD builds don't warn on the gates that reference it.
    println!("cargo:rustc-check-cfg=cfg(uso_kernel)");

    // FreeBSD: probe the system UDP header for the freebsd-USO patch
    // markers (UDP_SEGMENT / UDP_GRO).  Both present, and the user
    // hasn't opted out, → emit `cfg(uso_kernel)` so the GSO/GRO code
    // paths compile in.  No probe (or defines absent) → bit-identical
    // to upstream quinn-udp on FreeBSD.
    //
    // Headers are checked in order; first hit wins:
    //   1. `$FREEBSD_UDP_HEADER` if set (manual override)
    //   2. `/usr/include/netinet/udp.h` — installed userland header,
    //      reflects the kernel ABI after `make installworld`
    //   3. `/usr/src/sys/netinet/udp.h` — kernel source tree, lets a
    //      dev VM be detected without an installworld pass
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("freebsd") {
        // Note: both overrides treat *any* set value as "disabled" —
        // `TUNRS_DISABLE_FREEBSD_USO=0` does NOT re-enable, you have
        // to unset the variable.  Same semantics as cargo features.
        let feature_disabled =
            std::env::var("CARGO_FEATURE_DISABLE_FREEBSD_USO").is_ok();
        let env_disabled =
            std::env::var("TUNRS_DISABLE_FREEBSD_USO").is_ok();

        // Manual override (`FREEBSD_UDP_HEADER`) takes exclusive
        // precedence — useful in benchmarks to point at a header
        // missing the defines.  Otherwise probe the canonical
        // installed and source-tree paths.
        let candidates: Vec<String> = match std::env::var("FREEBSD_UDP_HEADER") {
            Ok(p) => vec![p],
            Err(_) => vec![
                "/usr/include/netinet/udp.h".into(),
                "/usr/src/sys/netinet/udp.h".into(),
            ],
        };

        for path in &candidates {
            println!("cargo:rerun-if-changed={path}");
        }
        println!("cargo:rerun-if-env-changed=TUNRS_DISABLE_FREEBSD_USO");
        println!("cargo:rerun-if-env-changed=FREEBSD_UDP_HEADER");

        if !feature_disabled && !env_disabled {
            for path in &candidates {
                let Ok(contents) = std::fs::read_to_string(path) else {
                    continue;
                };
                let has_segment = contents
                    .lines()
                    .any(|l| l.contains("UDP_SEGMENT"));
                let has_gro = contents
                    .lines()
                    .any(|l| l.contains("UDP_GRO"));
                if has_segment && has_gro {
                    println!("cargo:rustc-cfg=uso_kernel");
                    println!("cargo:warning=quinn-udp: \
                        FreeBSD UDP_SEGMENT/UDP_GRO detected in {path}");
                    break;
                }
            }
        }
    }
}
