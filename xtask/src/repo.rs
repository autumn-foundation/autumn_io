//! The tasks of this repository. Each CI step runs one of them.

use crate::{SELF_CHECK, Step, Task};

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use smop::prelude::*;

mod cli_surface;

/// The pinned crates whose sources the drift scan reads. The first group
/// takes its version from `Cargo.lock`. The Harvest crates are not
/// dependencies of the site, so they take `HARVEST_VERSION` of
/// `src/seo.rs`, the version that the guides pin (`tests/guide_pins.rs`).
const LOCKED_CRATES: &[&str] = &["autumn-web", "autumn-macros"];
const HARVEST_CRATES: &[&str] = &[
    "autumn-harvest",
    "autumn-harvest-agent",
    "autumn-harvest-plugin",
    "autumn-harvest-sqlite",
];

/// A crate path in `content/` that the drift scan checks.
const DRIFT_PATH: &str = r"\bautumn_(web|harvest|harvest_agent|harvest_plugin|harvest_sqlite)::[A-Za-z0-9_]+(::[A-Za-z0-9_]+)*";

/// The version of `name` in `Cargo.lock`.
fn locked_version(lock: &str, name: &str) -> Option<String> {
    let mut lines = lock.lines();
    let want = format!("name = \"{name}\"");
    lines.find(|line| line.trim() == want)?;
    lines
        .next()?
        .trim()
        .strip_prefix("version = \"")?
        .strip_suffix('"')
        .map(str::to_owned)
}

/// The value of `HARVEST_VERSION` in `src/seo.rs`.
fn harvest_version(seo: &str) -> Option<String> {
    seo.lines()
        .find_map(|l| l.strip_prefix("pub const HARVEST_VERSION: &str = \""))?
        .strip_suffix("\";")
        .map(str::to_owned)
}

/// Downloads `name` `version` from crates.io and unpacks it into `dir`.
fn fetch_crate(dir: &Path, name: &str, version: &str) -> Result<()> {
    let file = dir.join(format!("{name}-{version}.crate"));
    sh::cmd("curl")
        .args(["-sSfL", "--retry", "4", "-o"])
        .arg(&file)
        .arg(format!(
            "https://static.crates.io/crates/{name}/{name}-{version}.crate"
        ))
        .echo()
        .run()?;
    archive::extract_tar_gz(&file, dir)?;
    Ok(())
}

/// True when a crate path needs no definition in the crate sources.
fn drift_exempt(path: &str) -> bool {
    let last = path.rsplit("::").next().unwrap_or_default();
    // `autumn_web::reexports::<crate>::<item>` names an item of a third
    // party crate. Only `<crate>` is defined in autumn-web.
    let reexport = path
        .strip_prefix("autumn_web::reexports::")
        .is_some_and(|rest| rest.contains("::"));
    // `autumn_web::time` re-exports jiff types. `autumn_web::time::<Type>::<item>`
    // names a jiff method, not autumn-web code.
    let jiff = path.strip_prefix("autumn_web::time::").is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_uppercase()) && rest.contains("::")
    });
    // Harvest 0.11.0 removed `autumn_harvest::chrono`. The upgrade notes
    // name it on purpose to say that it is gone.
    last == "prelude" || reexport || jiff || path == "autumn_harvest::chrono"
}

/// The pattern of a definition or a re-export of `name` in Rust source.
fn definition_pattern(name: &str) -> String {
    format!(
        r"(fn|struct|enum|trait|mod|const|static|type|union|macro_rules!|use .*[ :{{,])[[:space:]]*{name}\b|as {name}\b|\b{name}[,;}}]"
    )
}

/// Lists each `autumn_web::...` or `autumn_harvest*::...` path in
/// `content/` whose last segment the sources in `sources` do not define.
fn drift(root: &Path, sources: &[String]) -> Result<Vec<String>> {
    let found = re::compile(DRIFT_PATH)?;
    let mut uses: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for file in fs::walk(root.join("content"))? {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let shown = file
            .strip_prefix(root)
            .unwrap_or(&file)
            .display()
            .to_string();
        for (n, line) in text.lines().enumerate() {
            for hit in found.find_iter(line) {
                let path = hit.as_str();
                if !drift_exempt(path) {
                    let last = path.rsplit("::").next().unwrap_or_default().to_owned();
                    uses.entry(last)
                        .or_default()
                        .insert(format!("{shown}:{}: {path}", n + 1));
                }
            }
        }
    }
    let mut out = BTreeSet::new();
    for (last, places) in uses {
        let defined = re::compile(&definition_pattern(&last))?;
        // A plain substring test first: the regex runs only on the lines
        // that hold the name.
        let found = sources.iter().any(|text| {
            text.contains(last.as_str())
                && text
                    .lines()
                    .any(|line| line.contains(last.as_str()) && defined.is_match(line))
        });
        if !found {
            out.extend(places);
        }
    }
    Ok(out.into_iter().collect())
}

/// The drift scan: each crate path in `content/` must name an item of the
/// pinned crate sources. A version bump that renames an item fails here.
fn docs_drift(root: &Path) -> Result<()> {
    let lock = fs::read_string(root.join("Cargo.lock"))?;
    let seo = fs::read_string(root.join("src/seo.rs"))?;
    let work = fs::temp_dir()?;
    for name in LOCKED_CRATES {
        let version =
            locked_version(&lock, name).with_context(|| format!("Cargo.lock has no {name}"))?;
        fetch_crate(work.path(), name, &version)?;
    }
    let harvest = harvest_version(&seo).context("src/seo.rs has no HARVEST_VERSION")?;
    for name in HARVEST_CRATES {
        fetch_crate(work.path(), name, &harvest)?;
    }
    let sources: Vec<String> = fs::walk(work.path())?
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .filter(|p| p.components().any(|c| c.as_os_str() == "src"))
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .collect();
    ensure!(
        !sources.is_empty(),
        "the crate downloads hold no Rust source"
    );
    let drifted = drift(root, &sources)?;
    for line in &drifted {
        println!("{line}");
    }
    ensure!(
        drifted.is_empty(),
        "{} crate paths in content/ name no item of the pinned crates",
        drifted.len()
    );
    Ok(())
}

/// The CLI scan, against the versions that the guides pin.
fn docs_cli(root: &Path) -> Result<()> {
    let lock = fs::read_string(root.join("Cargo.lock"))?;
    let seo = fs::read_string(root.join("src/seo.rs"))?;
    let autumn = locked_version(&lock, "autumn-web").context("Cargo.lock has no autumn-web")?;
    let harvest = harvest_version(&seo).context("src/seo.rs has no HARVEST_VERSION")?;
    cli_surface::docs_cli(root, &autumn, &harvest)
}

/// The broken links in `content/guide`, and the number of guide-to-guide
/// links. A link is broken when it is a guide-to-guide link (`](page.md)`)
/// to no page, or a `file:` link. A `file:` link names a file on the
/// author's machine: `rewrite_link_destination` in `src/docs.rs` sends it to
/// the upstream repo on GitHub, where it is a 404 that shows the local path.
fn broken_links(guide: &Path) -> Result<(Vec<String>, usize)> {
    let link = re::compile(r"\]\((?:\./)?([A-Za-z0-9_-]+)\.md(#[^)]*)?\)")?;
    let local = re::compile(r"(?i)\]\((file:[^)\s]*)\)")?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(guide)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    files.sort();
    let pages: BTreeSet<String> = files
        .iter()
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    let mut bad = Vec::new();
    let mut total = 0;
    for file in &files {
        let text = fs::read_string(file)?;
        for hit in link.captures_iter(&text) {
            total += 1;
            if !pages.contains(&hit[1]) {
                bad.push(format!("{}: {}", file.display(), &hit[0]));
            }
        }
        for hit in local.captures_iter(&text) {
            let start = hit.get(0).map_or(0, |m| m.start());
            let lineno = text[..start].matches('\n').count() + 1;
            bad.push(format!(
                "{}:{lineno}: local file link {}",
                file.display(),
                &hit[1]
            ));
        }
    }
    Ok((bad, total))
}

/// The link check: each guide-to-guide link in `content/guide` names a page,
/// and no link is a `file:` link.
fn docs_links(root: &Path) -> Result<()> {
    let (bad, total) = broken_links(&root.join("content/guide"))?;
    println!("links={total} broken={}", bad.len());
    for line in &bad {
        println!("{line}");
    }
    ensure!(bad.is_empty(), "{} broken guide links", bad.len());
    Ok(())
}

/// The Rust version of the first `FROM rust:<x.y>` line of the Dockerfile.
fn docker_rust(dockerfile: &str) -> Option<String> {
    dockerfile.lines().find_map(|line| {
        let rest = line.strip_prefix("FROM rust:")?;
        let version: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        (version.split('.').filter(|p| !p.is_empty()).count() >= 2).then_some(version)
    })
}

/// The release build with fat LTO, on the compiler that the Dockerfile
/// deploys with. Prints the binary size: the size is a tradeoff, not a gate.
fn release_build(root: &Path) -> Result<()> {
    let dockerfile = fs::read_string(root.join("Dockerfile"))?;
    let toolchain = docker_rust(&dockerfile).context("no pinned rust version in Dockerfile")?;
    // `CARGO_BUILD_JOBS` matches the Dockerfile. It keeps the rustc memory
    // peaks of the fat LTO link from stacking.
    sh::cmd("rustup")
        .args(["run", "--install", &toolchain, "cargo"])
        .args(["build", "--locked", "--release", "--bin", "autumn_io"])
        .env_remove("RUSTUP_TOOLCHAIN")
        .env("CARGO_BUILD_JOBS", "1")
        .env("RUSTONIG_STATIC_LIBONIG", "1")
        .dir(root)
        .echo()
        .run()?;
    let binary = root.join("target/release/autumn_io");
    let size = std::fs::metadata(&binary)?.len();
    println!("size: {} MiB ({size} bytes)", size / 1_048_576);
    Ok(())
}

/// The environment value `key`, or `default`.
fn env_or(key: &str, default: &str) -> String {
    std::env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

/// True when `pem` is valid for `seconds` more.
fn lasts(pem: &str, seconds: u64) -> Result<bool> {
    sh::cmd("openssl")
        .args(["x509", "-noout", "-checkend", &seconds.to_string()])
        .stdin(pem)
        .quiet()
        .capture()
        .map(|c| c.success())
}

/// One field of `openssl x509` for `pem`, for example `-enddate`.
fn x509_field(pem: &str, flag: &str) -> String {
    sh::cmd("openssl")
        .args(["x509", "-noout", flag])
        .stdin(pem)
        .quiet()
        .capture()
        .map_or_else(
            |_| String::new(),
            |c| {
                let out = c.stdout().trim();
                out.split_once('=').map_or(out, |(_, v)| v).to_owned()
            },
        )
}

/// The PEM blocks of `text`.
fn pem_blocks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut block: Option<String> = None;
    for line in text.lines() {
        if line.starts_with("-----BEGIN CERTIFICATE-----") {
            block = Some(String::new());
        }
        if let Some(b) = block.as_mut() {
            b.push_str(line);
            b.push('\n');
        }
        if line.starts_with("-----END CERTIFICATE-----") {
            out.extend(block.take());
        }
    }
    out
}

/// The trust store of the check, from `ORIGIN_TRUST` and `CAFILE`.
fn trust_store(root: &Path) -> Result<Option<PathBuf>> {
    let cafile = std::env::var("CAFILE").ok().filter(|v| !v.is_empty());
    match env_or("ORIGIN_TRUST", "public").as_str() {
        "public" => Ok(cafile.map(PathBuf::from)),
        "cloudflare-origin-ca" => Ok(Some(cafile.map_or_else(
            || root.join("xtask/cloudflare-origin-ca.pem"),
            PathBuf::from,
        ))),
        other => bail!("ORIGIN_TRUST must be 'public' or 'cloudflare-origin-ca', got '{other}'"),
    }
}

/// The origin TLS check. Cloudflare sends the custom hostname as SNI to the
/// Fly edge. When the Fly certificate for that name lapses, each visitor
/// gets Cloudflare `525`, and `<app>.fly.dev` still answers 200. This check
/// asks the Fly edge directly and fails while the old certificate still
/// has weeks left. See `docs/runbooks/cloudflare-525.md`.
///
/// Environment: `HOSTS` (default `autumn-web.app`), `ORIGIN` (default
/// `autumn-io.fly.dev:443`), `MIN_DAYS` (default 14), `ORIGIN_TRUST`
/// (`public` or `cloudflare-origin-ca`), `CAFILE` and `TIMEOUT` (seconds
/// for each handshake, default 30).
fn origin_tls(root: &Path) -> Result<()> {
    let mut origin = env_or("ORIGIN", "autumn-io.fly.dev:443");
    if !origin.contains(':') {
        origin.push_str(":443");
    }
    let min_days: u64 = env_or("MIN_DAYS", "14").parse().context("MIN_DAYS")?;
    let window = min_days * 86_400;
    let timeout = env_or("TIMEOUT", "30");
    let hosts = env_or("HOSTS", "autumn-web.app");
    let cafile = trust_store(root)?;
    let mut failed = false;
    // A pinned trust store expires too. OpenSSL refuses a chain whose root
    // has lapsed, however long the leaf has left.
    if let Some(cafile) = &cafile {
        for pem in pem_blocks(&fs::read_string(cafile)?) {
            if !lasts(&pem, window)? {
                eprintln!(
                    "FAIL trust root [{}] in {} expires {}, within {min_days} days.",
                    x509_field(&pem, "-subject"),
                    cafile.display(),
                    x509_field(&pem, "-enddate")
                );
                failed = true;
            }
        }
    }
    for host in hosts.split_whitespace() {
        // No `-verify_return_error`: fetch the certificate, then judge it, so
        // "no certificate" and "a wrong certificate" read differently.
        // `timeout`, because `s_client` has no TLS handshake timeout.
        let mut cmd = sh::cmd("timeout")
            .args([timeout.as_str(), "openssl", "s_client", "-connect", &origin])
            .args(["-servername", host, "-verify_hostname", host]);
        if let Some(cafile) = &cafile {
            cmd = cmd.arg("-CAfile").arg(cafile);
        }
        let out = cmd
            .stdin("")
            .quiet()
            .capture()
            .map_or_else(|_| String::new(), |c| c.stdout().to_owned());
        let Some(cert) = pem_blocks(&out).into_iter().next() else {
            eprintln!(
                "FAIL {host}: {origin} presented no certificate for this name. Cloudflare will answer 525. Is the Fly certificate missing or expired?"
            );
            failed = true;
            continue;
        };
        let not_after = x509_field(&cert, "-enddate");
        let verify = out
            .lines()
            .rev()
            .find_map(|l| l.trim().strip_prefix("Verify return code: "))
            .unwrap_or("1 (no result)");
        if !verify.starts_with("0 ") && verify != "0" {
            eprintln!(
                "FAIL {host}: certificate does not verify (Verify return code: {verify}); expires {not_after}."
            );
            failed = true;
        } else if !lasts(&cert, window)? {
            eprintln!(
                "FAIL {host}: certificate expires {not_after}, within {min_days} days. Fly renews about 30 days out, so renewal is failing."
            );
            failed = true;
        } else {
            println!("ok   {host}: valid until {not_after}");
        }
    }
    ensure!(!failed, "the origin TLS check failed");
    Ok(())
}

/// The public site check: the site answers 200 through Cloudflare. The
/// origin check is the early warning. This check is the symptom.
fn public_site(_root: &Path) -> Result<()> {
    let url = "https://autumn-web.app/health";
    let code = sh::cmd("curl")
        .args([
            "-sS",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code}",
            "--retry",
            "3",
        ])
        .args(["--retry-all-errors", "--max-time", "30", url])
        .quiet()
        .capture()
        .map_or_else(|_| String::new(), |c| c.stdout().trim().to_owned());
    println!("{url} -> {code}");
    if code == "525" {
        println!(
            "::error::Cloudflare 525: the Fly edge refused the TLS handshake for autumn-web.app. See docs/runbooks/cloudflare-525.md."
        );
    }
    ensure!(code == "200", "{url} answered {code}, not 200");
    Ok(())
}

/// The tasks, in the order of `cargo xtask list`.
pub const TASKS: &[Task] = &[
    Task {
        name: "fmt",
        about: "Check the format.",
        steps: &[Step::Cargo(&["fmt", "--check"])],
    },
    Task {
        name: "clippy",
        about: "Lint each target with warnings denied.",
        steps: &[Step::Cargo(&[
            "clippy",
            "--locked",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ])],
    },
    Task {
        name: "self-check",
        about: "Lint and test the xtask crate: the task table and the CI guards.",
        steps: SELF_CHECK,
    },
    Task {
        name: "test",
        about: "Run the test suite.",
        steps: &[Step::Cargo(&["test", "--locked"])],
    },
    Task {
        name: "docs-drift",
        about: "Check that each crate path in content/ names an item of the pinned autumn-web, autumn-macros and Harvest crates. Downloads the crates from crates.io.",
        steps: &[Step::Run("docs-drift", docs_drift)],
    },
    Task {
        name: "docs-cli",
        about: "Check that each `autumn` and `harvest` command in content/guide names subcommands and flags of the pinned CLIs. Needs both CLIs on PATH.",
        steps: &[Step::Run("docs-cli", docs_cli)],
    },
    Task {
        name: "docs-links",
        about: "Check that each guide-to-guide link in content/guide names a page and no link is a file: link.",
        steps: &[Step::Run("docs-links", docs_links)],
    },
    Task {
        name: "release-build",
        about: "Build the release binary (fat LTO) with the Rust version of the Dockerfile, and print its size.",
        steps: &[Step::Run("release-build", release_build)],
    },
    Task {
        name: "origin-tls",
        about: "Check the Fly certificate for each custom domain (env HOSTS, ORIGIN, MIN_DAYS, ORIGIN_TRUST, CAFILE, TIMEOUT). Needs openssl.",
        steps: &[Step::Run("origin-tls", origin_tls)],
    },
    Task {
        name: "public-site",
        about: "Check that https://autumn-web.app/health answers 200 through Cloudflare.",
        steps: &[Step::Run("public-site", public_site)],
    },
    Task {
        name: "pre-commit",
        about: "Run fmt, clippy and test. The git hook runs this task.",
        steps: &[Step::Task("fmt"), Step::Task("clippy"), Step::Task("test")],
    },
];

/// The tasks of `cargo xtask ci`, in the order of the CI jobs.
pub const CI: &[&str] = &[
    "fmt",
    "clippy",
    "self-check",
    "test",
    "docs-drift",
    "docs-links",
    "release-build",
    "origin-tls",
    "public-site",
];

/// The tasks that only run locally. CI does not run them.
pub const LOCAL: &[&str] = &["pre-commit", "docs-cli"];

#[cfg(test)]
mod checks {
    use super::*;

    #[test]
    fn reads_the_pins() {
        let lock = "[[package]]\nname = \"autumn-web\"\nversion = \"0.11.2\"\n";
        assert_eq!(
            locked_version(lock, "autumn-web").as_deref(),
            Some("0.11.2")
        );
        assert_eq!(locked_version(lock, "autumn-macros"), None);
        let seo = "pub const HARVEST_VERSION: &str = \"0.11.0\";\n";
        assert_eq!(harvest_version(seo).as_deref(), Some("0.11.0"));
        assert_eq!(
            docker_rust("# x\nFROM rust:1.97-bookworm AS builder\n").as_deref(),
            Some("1.97")
        );
        assert_eq!(docker_rust("FROM debian:bookworm\n"), None);
    }

    #[test]
    fn the_real_pins_parse() {
        let root = crate::repo_root();
        assert!(
            locked_version(
                &fs::read_string(root.join("Cargo.lock")).unwrap(),
                "autumn-web"
            )
            .is_some()
        );
        assert!(harvest_version(&fs::read_string(root.join("src/seo.rs")).unwrap()).is_some());
        assert!(docker_rust(&fs::read_string(root.join("Dockerfile")).unwrap()).is_some());
        assert!(root.join("xtask/cloudflare-origin-ca.pem").is_file());
        assert_eq!(
            pem_blocks(&fs::read_string(root.join("xtask/cloudflare-origin-ca.pem")).unwrap())
                .len(),
            2
        );
    }

    #[test]
    fn the_drift_scan_keeps_the_exemptions() {
        assert!(drift_exempt("autumn_web::prelude"));
        assert!(drift_exempt("autumn_web::reexports::redis::RedisResult"));
        assert!(!drift_exempt("autumn_web::reexports::redis"));
        assert!(drift_exempt("autumn_web::time::Timestamp::now"));
        assert!(!drift_exempt("autumn_web::time::now"));
        assert!(drift_exempt("autumn_harvest::chrono"));
        assert!(!drift_exempt("autumn_web::AppBuilder"));
    }

    #[test]
    fn the_definition_pattern_finds_each_form() {
        let found = |name: &str, text: &str| {
            re::compile(&definition_pattern(name))
                .unwrap()
                .is_match(text)
        };
        assert!(found("AppBuilder", "pub struct AppBuilder {"));
        assert!(found("get", "pub use autumn_macros::{get, post};"));
        assert!(found("Json", "pub use axum::Json;"));
        assert!(found("Thing", "use x::Other as Thing;"));
        assert!(found("route", "macro_rules! route {"));
        assert!(!found("App", "pub struct AppBuilder {"));
    }

    #[test]
    fn the_link_check_finds_a_broken_link() {
        let dir = fs::temp_dir().unwrap();
        std::fs::write(dir.path().join("a.md"), "[b](b.md) [c](./c.md#x) [a](a.md)").unwrap();
        std::fs::write(dir.path().join("b.md"), "no links").unwrap();
        let (bad, total) = broken_links(dir.path()).unwrap();
        assert_eq!(total, 3);
        assert_eq!(bad.len(), 1);
        assert!(bad[0].ends_with(": ](./c.md#x)"));
    }

    #[test]
    fn the_link_check_finds_a_local_file_link() {
        let dir = fs::temp_dir().unwrap();
        let text = "ok [x](https://docs.rs/x)\n\n[Client](file:///c:/Users/me/src/x.rs) [y](FILE:///tmp/y)";
        std::fs::write(dir.path().join("a.md"), text).unwrap();
        let (bad, total) = broken_links(dir.path()).unwrap();
        assert_eq!(total, 0);
        assert_eq!(bad.len(), 2);
        assert!(bad[0].ends_with("a.md:3: local file link file:///c:/Users/me/src/x.rs"));
        assert!(bad[1].ends_with("a.md:3: local file link FILE:///tmp/y"));
    }

    #[test]
    fn the_trust_store_reads_the_pem_blocks() {
        let two = "-----BEGIN CERTIFICATE-----\nA\n-----END CERTIFICATE-----\nx\n-----BEGIN CERTIFICATE-----\nB\n-----END CERTIFICATE-----\n";
        assert_eq!(pem_blocks(two).len(), 2);
        assert_eq!(pem_blocks("none"), Vec::<String>::new());
    }
}
