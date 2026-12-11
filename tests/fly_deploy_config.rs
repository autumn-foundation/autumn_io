//! Deployment-configuration guards.
//!
//! `tests/syntax_highlighting_backend.rs` holds the rest of them: the syntect
//! regex backend, the lockfile shape its C build depends on, and the builder
//! stage's C toolchain. If you are editing the `Dockerfile`, both files have
//! an opinion.

use autumn_web::config::{AutumnConfig, MockEnv};

const CARGO_TOML: &str = include_str!("../Cargo.toml");
const DOCKERFILE: &str = include_str!("../Dockerfile");
const FLY_TOML: &str = include_str!("../fly.toml");
const AUTUMN_TOML: &str = include_str!("../autumn.toml");
const EXPORT_RS: &str = include_str!("../src/export.rs");
const SEO_RS: &str = include_str!("../src/seo.rs");
const SITE_RS: &str = include_str!("../src/site.rs");

#[test]
fn prod_profile_binds_to_all_interfaces_for_fly() {
    let env = MockEnv::new()
        .with("AUTUMN_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .with("AUTUMN_PROFILE", "prod");

    let config = AutumnConfig::load_with_env(&env).expect("prod config should load");

    assert_eq!(config.server.host, "0.0.0.0");
    assert_eq!(config.server.port, 3000);
}

#[test]
fn fly_runtime_exports_cargo_metadata_for_actuator_info() {
    assert!(DOCKERFILE.contains("ENV CARGO_PKG_NAME=autumn_io"));
    assert!(DOCKERFILE.contains("ENV CARGO_PKG_VERSION=0.1.0"));
}

#[test]
fn docker_build_uses_the_committed_dependency_lockfile() {
    assert!(DOCKERFILE.contains("COPY Cargo.toml Cargo.lock"));
    assert!(DOCKERFILE.contains("cargo build --locked --release --bin autumn_io"));
}

#[test]
fn runtime_versions_reflect_current_published_autumn_dependency() {
    assert!(CARGO_TOML.contains("autumn-web"));
    assert!(CARGO_TOML.contains(r#"version = "0.11.0""#));
    assert!(EXPORT_RS.contains(r#"const AUTUMN_WEB_VERSION: &str = "0.11.0";"#));
}

#[test]
fn site_copy_targets_the_published_autumn_docs_line() {
    assert!(SEO_RS.contains(r#"pub const AUTUMN_VERSION: &str = "0.11.0";"#));
    assert!(SITE_RS.contains(r#"const VERSION_LABEL: &str = "Autumn 0.11.0";"#));
    assert!(SEO_RS.contains(r#"pub const HARVEST_VERSION: &str = "0.11.0";"#));
}

/// `fly.toml` once set both `memory = '1gb'` and `memory_mb = 256` in the same
/// `[[vm]]` block. flyctl resolves that in `computeToGuest`: it fills the
/// guest's memory from `memory`, then copies the inlined `MachineGuest` — where
/// `memory_mb` is parsed — over it with `IgnoreEmpty`, so a non-zero
/// `memory_mb` silently wins. The file claimed 1 GB while the machine ran on
/// 256 MB.
///
/// The Fly dashboard writes to this file (see the `flyio-scale-from-ui`
/// commit), so the pair can come back. Keep exactly one memory key, and keep it
/// the documented one — `memory_mb` is undocumented legacy.
#[test]
fn fly_vm_declares_exactly_one_memory_key() {
    let memory_keys = FLY_TOML
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .filter(|line| {
            line.starts_with("memory")
                && line
                    .split('=')
                    .next()
                    .is_some_and(|key| key.trim() == "memory" || key.trim() == "memory_mb")
        })
        .collect::<Vec<_>>();

    assert_eq!(
        memory_keys.len(),
        1,
        "fly.toml must declare exactly one memory key, found: {memory_keys:?}"
    );
    assert!(
        memory_keys[0].starts_with("memory ="),
        "use the documented `memory` key, not legacy `memory_mb`: {memory_keys:?}"
    );
}

/// The settings of the `[profile.release]` block, without its comments.
///
/// Scoped to the one block so that a `[profile.dev]` or a dependency line
/// containing the same words cannot satisfy — or break — a check below by
/// accident. Comments are dropped for the same reason they are in
/// `dockerfile_builder_keeps_the_c_toolchain_oniguruma_needs`: that block names
/// `panic = "abort"` and `strip` explicitly in order to warn against them, and
/// the assertions here are about what the profile *sets*.
fn release_profile() -> String {
    profile_section("[profile.release]")
}

/// The profile the `src/bin/profile_*` harnesses are built with.
fn profiling_profile() -> String {
    profile_section("[profile.profiling]")
}

/// The body of one `[profile.*]` section, comments stripped.
fn profile_section(header: &str) -> String {
    let (_, profile) = CARGO_TOML
        .split_once(header)
        .unwrap_or_else(|| panic!("Cargo.toml should declare {header}"));

    profile
        .split_once("\n[")
        .map_or(profile, |(section, _)| section)
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The binary is built once per deploy and then serves until the next one, so
/// the profile is tuned for what runs rather than for build time.
///
/// `opt-level` is the one worth stating a reason for: the size levels are a
/// standing temptation and both were measured and rejected. `"s"` costs 11% of
/// the cold-start render and `"z"` costs 27%, against a corpus this app renders
/// on the first request after every scale-to-zero.
#[test]
fn release_profile_optimises_the_deployed_binary() {
    let profile = release_profile();

    assert!(
        profile.contains("opt-level = 3"),
        "opt-level 3: \"s\" and \"z\" were measured at +11.0% and +26.7% on the \
         cold-start render (see docs/plans/2026-09-04-release-profile-and-ci.md)"
    );
    assert!(profile.contains(r#"lto = "fat""#));
    assert!(profile.contains("codegen-units = 1"));
}

/// `panic = "abort"` is the standard companion to a profile like this one and
/// is wrong for this app.
///
/// Autumn treats unwinding as a correctness mechanism: `autumn-web`'s `db.rs`
/// catches panics inside a transaction because one that unwound without a
/// rollback would let deadpool recycle a connection with an open write
/// transaction, and the job runner and event dispatcher isolate a panicking
/// handler from its siblings the same way. Aborting converts each of those
/// boundaries into a process kill.
#[test]
fn release_profile_keeps_unwinding_for_autumn_panic_isolation() {
    let profile = release_profile();

    assert!(
        !profile.contains(r#"panic = "abort""#),
        "autumn-web catches panics to roll transactions back and to isolate \
         jobs and event handlers; aborting kills the process instead"
    );
    assert!(
        profile.contains(r#"panic = "unwind""#),
        "state it explicitly, so the choice reads as deliberate"
    );
}

const AUTOSCALER_FLY_TOML: &str = include_str!("../fly-autoscaler/fly.toml");

/// Why `fly.toml` has no `[metrics]` scrape block, pinned against the real
/// prod middleware stack.
///
/// Fly's scraper addresses the machine by its private IP, so the Host it sends
/// is an IP literal. The prod trusted-host allow-list rejects that before the
/// actuator runs, and the autoscaler that queried the scraped series failed
/// every reconcile on an empty result. If this test starts failing because the
/// IP-addressed scrape now gets a 200, autumn-web has exempted the endpoint,
/// and a `[metrics]` block would work again.
#[tokio::test]
async fn prod_trusted_hosts_reject_a_scrape_addressed_by_private_ip() {
    let env = MockEnv::new()
        .with("AUTUMN_MANIFEST_DIR", env!("CARGO_MANIFEST_DIR"))
        .with("AUTUMN_PROFILE", "prod")
        .with("AUTUMN_SECURITY__SIGNING_SECRET", &"a".repeat(64));
    let config = AutumnConfig::load_with_env(&env).expect("prod config should load");
    let app = autumn_web::test::TestApp::new()
        .config(config)
        .routes(autumn_io::app_routes())
        .build();

    for fly_scraper_host in ["[fdaa:0:1::3]:3000", "172.19.0.10:3000"] {
        app.get("/actuator/prometheus")
            .header("host", fly_scraper_host)
            .send()
            .await
            .assert_status(400);
    }
    app.get("/actuator/prometheus")
        .header("host", "autumn-io.fly.dev")
        .send()
        .await
        .assert_status(200);
}

/// A `[metrics]` block would only log a rejected-host warning every 15s; see
/// `prod_trusted_hosts_reject_a_scrape_addressed_by_private_ip`.
#[test]
fn fly_toml_does_not_ask_fly_to_scrape_the_host_checked_actuator() {
    assert!(
        !FLY_TOML.lines().any(|line| line.trim() == "[metrics]"),
        "Fly's scrape of /actuator/prometheus gets 400 from the prod trusted-host check"
    );
}

/// The value of one `KEY = "..."` line in the autoscaler's `[env]`, unescaped.
fn autoscaler_env(key: &str) -> String {
    AUTOSCALER_FLY_TOML
        .lines()
        .find_map(|line| line.trim().strip_prefix(&format!("{key} = ")))
        .map(|value| value.trim_matches('"').replace("\\\"", "\""))
        .unwrap_or_else(|| panic!("fly-autoscaler/fly.toml sets {key}"))
}

/// The autoscaler must count requests with a series Fly publishes itself.
/// Anything that depends on scraping the app is blocked by trusted hosts.
#[test]
fn autoscaler_queries_fly_proxy_metrics_not_an_app_scrape() {
    let query = autoscaler_env("FAS_PROMETHEUS_QUERY");
    assert!(
        query.contains("fly_edge_http_responses_count"),
        "query fly-proxy's own counter, got {query:?}"
    );
    assert!(
        !query.contains("autumn_"),
        "autumn_* series reach Fly only through the blocked scrape, got {query:?}"
    );
}

/// fly-autoscaler fails the whole reconcile on an empty vector
/// ("empty prometheus result"). Idle and scaled to zero is this app's normal
/// state, and then the rate has no sample.
#[test]
fn autoscaler_query_falls_back_to_zero_when_idle() {
    let query = autoscaler_env("FAS_PROMETHEUS_QUERY");
    assert!(
        query.trim_end().ends_with("or vector(0)"),
        "an idle app must read as 0 req/s, not as an error, got {query:?}"
    );
}

/// The autoscaler sizes the pool only; the proxy keeps start/stop. A started
/// count driven by a different signal would fight `auto_stop_machines`.
#[test]
fn autoscaler_targets_the_deployed_app_and_only_sizes_the_pool() {
    let app = FLY_TOML
        .lines()
        .find_map(|line| line.trim().strip_prefix("app = "))
        .map(|value| value.trim_matches(['\'', '"']))
        .expect("fly.toml names its app");
    assert_eq!(autoscaler_env("FAS_APP_NAME"), app);
    let query = autoscaler_env("FAS_PROMETHEUS_QUERY");
    assert!(
        query.contains(r#"app="$APP_NAME""#),
        "filter on the scaled app, got {query:?}"
    );
    assert!(AUTOSCALER_FLY_TOML.contains("FAS_CREATED_MACHINE_COUNT"));
    assert!(!AUTOSCALER_FLY_TOML.contains("FAS_STARTED_MACHINE_COUNT ="));
    assert!(FLY_TOML.contains("min_machines_running = 0"));
}

/// Stripping the release binary is deliberate; the guarantee it used to carry
/// moved rather than disappeared.
///
/// `[profile.release]` sets `strip = true` for deploy size. That knowingly
/// costs symbolicated panic backtraces in production — a real trade, and the
/// reason this test no longer forbids stripping. It would also have cost
/// callgrind attribution, and that half had to be kept: every harness under
/// `src/bin/profile_*.rs` reports instruction counts, and callgrind attributes
/// by symbol.
///
/// `[profile.profiling]` is where it lives now, so this asserts the two things
/// that make it worth having. It must **inherit `release`**, or the figures
/// stop describing the deployed binary — and that failure is the dangerous one,
/// because a profile that quietly stopped inheriting still produces numbers,
/// just numbers about a binary nobody runs. And it must **keep its symbols**,
/// or there is nothing to attribute them to.
///
/// Deliberately not asserted: that `[profile.release]` still strips. Losing the
/// symbol table is the risky direction, not keeping it, so a future decision to
/// stop stripping should not have to argue with a test.
#[test]
fn the_profiling_profile_keeps_symbols_and_matches_release_codegen() {
    let profile = profiling_profile();

    assert!(
        profile.contains(r#"inherits = "release""#),
        "callgrind figures only describe production if the codegen matches it"
    );
    assert!(
        profile.contains(r#"strip = "none""#),
        "callgrind attributes by symbol; without the table it reports hex \
         addresses"
    );
    assert!(
        profile.contains("debug = true"),
        "line-level attribution needs debug info, not only the symbol table"
    );
}

/// Every file the crate embeds must be inside the Docker builder's context.
///
/// `include_str!`/`include_bytes!` resolve while compiling, so an embedded path
/// the Dockerfile does not `COPY` fails the production build — and nothing else
/// catches it. The `release-build` CI job compiles from a full checkout, where
/// every path exists; only the real image build sees the trimmed context.
///
/// A near-miss on this branch is why the test exists: a config file was added
/// for deployment, later embedded with `include_str!`, and nothing reconciled
/// the two facts — every production image build would have failed on a path CI
/// could not see was missing. Today only `content/` is embedded and it is
/// copied, so this passes trivially; it is here for the next embed.
#[test]
fn embedded_files_are_inside_the_docker_build_context() {
    let copied: Vec<String> = DOCKERFILE
        .lines()
        .map(str::trim)
        // Builder-stage copies only: a `COPY --from=builder` line assembles the
        // runtime image from build output, long after `cargo build` needed the
        // sources.
        .filter(|line| !line.contains("--from="))
        .filter_map(|line| line.strip_prefix("COPY "))
        // `COPY <sources...> <destination>` — every argument but the last.
        .flat_map(|line| {
            let mut parts: Vec<&str> = line.split_whitespace().collect();
            parts.pop();
            parts
        })
        .map(str::to_owned)
        .collect();

    let mut missing = Vec::new();
    for entry in std::fs::read_dir("src").expect("src is readable") {
        let path = entry.expect("directory entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("source is readable");

        for macro_name in ["include_str!(", "include_bytes!("] {
            for fragment in source.split(macro_name).skip(1) {
                // Both `include_str!("path")` and the `include_str!(concat!(
                // "prefix/", $var, ".md"))` form the guide macro uses: in the
                // latter the first literal carries the directory, which is the
                // part a `COPY` has to cover.
                let argument = fragment.trim_start();
                let argument = argument.strip_prefix("concat!(").unwrap_or(argument);
                let Some(literal) = argument.trim_start().strip_prefix('"') else {
                    continue;
                };
                let Some(relative) = literal.split('"').next() else {
                    continue;
                };
                // Embedded paths are written relative to `src/`.
                let from_root = relative.trim_start_matches("../");
                let top_level = from_root.split('/').next().unwrap_or(from_root);

                let is_copied = copied.iter().any(|copy| {
                    copy == top_level
                        || copy == from_root
                        || copy.starts_with(&format!("{top_level}/"))
                });
                if !is_copied {
                    missing.push(format!("{} embeds {relative}", path.display()));
                }
            }
        }
    }

    assert!(
        missing.is_empty(),
        "the Dockerfile builder does not COPY these embedded files, so the \
         production image build would fail on them:\n  {}",
        missing.join("\n  "),
    );
}

/// A `Set-Cookie` on the read path makes the whole site uncacheable.
///
/// Autumn's prod profile enables CSRF as a smart default, and the CSRF layer
/// issues `Set-Cookie: autumn-csrf=…` on any response whose request arrived
/// without that cookie. Every cache-fill request a CDN makes is such a request,
/// because it sends no browser cookies of its own — so every page came back
/// with a cookie, and Cloudflare never stores a response carrying one.
///
/// The result was `cf-cache-status: BYPASS` on every page while the site looked
/// entirely healthy. That is why this is a test rather than a comment: the
/// failure changes no rendered byte, breaks no page, and shows up only as a
/// response header on a request nobody makes by hand.
///
/// Disabling it is safe here and the reasoning is recorded in `autumn.toml`
/// beside the setting: no sessions, no authentication compiled in, every
/// declared route a GET, and the sole POST surface an unauthenticated
/// read-only `/mcp`.
#[test]
fn csrf_cookie_stays_disabled_so_the_read_path_can_be_cached() {
    let (_, csrf) = AUTUMN_TOML
        .split_once("[security.csrf]")
        .expect("autumn.toml should disable CSRF explicitly, overriding the prod default");

    let section = csrf
        .split_once("\n[")
        .map_or(csrf, |(section, _)| section)
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        section.contains("enabled = false"),
        "re-enabling CSRF puts a Set-Cookie on every page and silently stops \
         Cloudflare caching any of them; see the comment above the setting"
    );
}

/// Cloudflare's bot-management JavaScript Detections injects an inline
/// `<script>` into every response to run its browser fingerprinting. The
/// framework default CSP ships `script-src 'self'` with neither
/// `'unsafe-inline'` nor a nonce, so without a nonce that injected script is
/// silently blocked by our own policy and Cloudflare's detection stops
/// working — see
/// <https://developers.cloudflare.com/bots/additional-configurations/javascript-detections/>.
///
/// `content_security_policy = ""` and `csp_nonce.enabled = true` together are
/// what make the framework mint a per-request nonce (via the `CspNonce`
/// extractor) without also emitting its own CSP header — `src/security.rs`'s
/// `layer()` is what actually writes the header, splicing that nonce into
/// `script-src` only. See the comment above the settings in `autumn.toml`,
/// and `src/security.rs`'s module doc, for why this app can't take the
/// framework's own coupled `csp_nonce` template (it nonces `style-src` too,
/// which would break every syntax-highlighted code block on the site).
#[test]
fn csp_nonce_config_stays_wired_for_cloudflare_js_detections() {
    let (_, headers) = AUTUMN_TOML
        .split_once("[security.headers]")
        .expect("autumn.toml should declare [security.headers] explicitly");
    let headers_section = headers
        .split_once("\n[security.headers.csp_nonce]")
        .map_or(headers, |(section, _)| section)
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        headers_section.contains(r#"content_security_policy = """#),
        "the framework's own CSP emission must stay a no-op — \
         `src/security.rs`'s layer is what emits the real header now; see \
         the comment above the setting in autumn.toml"
    );

    let (_, csp_nonce) = AUTUMN_TOML
        .split_once("[security.headers.csp_nonce]")
        .expect("autumn.toml should declare [security.headers.csp_nonce] explicitly");
    let csp_nonce_section = csp_nonce
        .split_once("\n[")
        .map_or(csp_nonce, |(section, _)| section)
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        csp_nonce_section.contains("enabled = true"),
        "disabling csp_nonce removes the nonce `src/security.rs`'s layer needs \
         to put in script-src for Cloudflare's JS Detections; see the comment \
         above the setting in autumn.toml"
    );
}

/// The origin TLS check must ask the Fly app this repo actually deploys, for a
/// hostname the app actually serves.
///
/// `.github/workflows/origin-tls.yml` exists because Fly's certificate for
/// `autumn-web.app` expired on 2026-10-09 and the only symptom was Cloudflare's
/// `525` (docs/runbooks/cloudflare-525.md). A check pointed at a renamed app or
/// a dropped hostname would go on passing — a failed handshake is what it is
/// looking for, and a stale target fails differently or not at all — so the
/// target is pinned to `fly.toml` and `autumn.toml` here rather than trusted.
#[test]
fn origin_tls_check_targets_the_deployed_fly_app_and_a_trusted_host() {
    const WORKFLOW: &str = include_str!("../.github/workflows/origin-tls.yml");

    let app = FLY_TOML
        .lines()
        .find_map(|line| line.trim().strip_prefix("app = "))
        .map(|value| value.trim_matches(['\'', '"']))
        .expect("fly.toml names its app");
    assert!(
        WORKFLOW.contains(&format!("ORIGIN: {app}.fly.dev:443")),
        "origin-tls.yml must connect to {app}.fly.dev, the app fly.toml deploys"
    );

    let trust = WORKFLOW
        .lines()
        .find_map(|line| line.trim().strip_prefix("ORIGIN_TRUST: "))
        .expect("origin-tls.yml sets ORIGIN_TRUST");
    assert!(
        ["public", "cloudflare-origin-ca"].contains(&trust),
        "ORIGIN_TRUST must be a mode `cargo xtask origin-tls` accepts, got {trust:?}"
    );
    assert!(
        std::path::Path::new("xtask/cloudflare-origin-ca.pem").is_file(),
        "ORIGIN_TRUST=cloudflare-origin-ca reads xtask/cloudflare-origin-ca.pem"
    );
    assert!(
        WORKFLOW.contains("run: cargo xtask origin-tls"),
        "origin-tls.yml runs `cargo xtask origin-tls`"
    );

    let hosts: Vec<&str> = WORKFLOW
        .lines()
        .find_map(|line| line.trim().strip_prefix("HOSTS: "))
        .expect("origin-tls.yml names the hosts it checks in HOSTS")
        .split_whitespace()
        .collect();
    assert!(
        !hosts.is_empty(),
        "origin-tls.yml must name the hosts it checks"
    );

    let (_, trusted) = AUTUMN_TOML
        .split_once("[security.trusted_hosts]")
        .expect("autumn.toml lists trusted hosts");
    for host in hosts {
        assert!(
            trusted.contains(&format!("\"{host}\"")),
            "origin-tls.yml checks {host}, which autumn.toml does not trust"
        );
    }
}

/// Every workspace member must be inside the Docker build context.
///
/// Cargo reads the manifest of each workspace member, also for
/// `cargo build --bin autumn_io`. A member that the Dockerfile does not `COPY`
/// stops the image build before compilation starts. The `release-build` task
/// builds from a full checkout, so it does not see this failure.
#[test]
fn workspace_members_are_inside_the_docker_build_context() {
    let manifest = std::fs::read_to_string("Cargo.toml").expect("Cargo.toml is readable");
    let members_line = manifest
        .lines()
        .find(|line| line.trim_start().starts_with("members"))
        .expect("the root manifest declares workspace members");
    let members: Vec<&str> = members_line
        .split('"')
        .skip(1)
        .step_by(2)
        .filter(|member| *member != ".")
        .collect();
    assert!(!members.is_empty(), "the workspace has the xtask member");

    let builder_copies: Vec<&str> = DOCKERFILE
        .lines()
        .map(str::trim)
        .filter(|line| !line.contains("--from="))
        .filter_map(|line| line.strip_prefix("COPY "))
        .collect();
    let missing: Vec<&str> = members
        .into_iter()
        .filter(|member| {
            !builder_copies.iter().any(|copy| {
                let mut parts: Vec<&str> = copy.split_whitespace().collect();
                parts.pop();
                parts.contains(member)
            })
        })
        .collect();
    assert!(
        missing.is_empty(),
        "the Dockerfile builder does not COPY these workspace members, so \
         Cargo cannot load the workspace in the image build: {missing:?}"
    );
}
