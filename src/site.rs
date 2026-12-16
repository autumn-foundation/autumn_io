use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use autumn_plugin_motion::{Motion, motion_script, motion_stylesheet};
use autumn_web::prelude::HTMX_JS_PATH;
use autumn_web::widgets::{ActiveSearchConfig, active_search, active_search_empty_state};
use autumn_web::{Markup, PreEscaped, html};

use crate::docs::{DocPage, DocRegistry, SearchHit, render_highlighted_code_block};
use crate::plugins::{self, PLUGINS_LEDE, PLUGINS_PATH, Plugin, PluginCategory};
use crate::{DOCS_SEARCH_PATH, DOCS_START_PATH, seo};

/// The Markdown representation of these same pages, served to agents that ask
/// for `text/markdown`. A child module so it can build on the page prose and
/// navigation tables below without making either public.
pub mod markdown;

const DOCS_SEARCH_RESULTS_TARGET: &str = "#docs-search-results";
const DOCS_SEARCH_INDICATOR_TARGET: &str = "#docs-search-indicator";

const VERSION_LABEL: &str = "Autumn 0.12.0";
const HARVEST_DOC_PATH: &str = "/docs/autumn-harvest";
const HARVEST_GUIDE_START_PATH: &str = "/docs/harvest-project-skeleton";
const ASSET_VERSION: &str = env!("AUTUMN_IO_ASSET_VERSION");
const BRAND_MARK_1X_PATH: &str = "/static/img/autumn-mark-68.png";
const BRAND_MARK_2X_PATH: &str = "/static/img/autumn-mark-136.png";
const DOCS_NAV_DISCLOSURE_JS_PATH: &str = "/static/js/docs-nav-disclosure.js";
const HOME_FEATURED_DOC_SLUGS: &[&str] = &["getting-started", "coming-from-other-frameworks"];
/// Gap between the home page's featured cards popping in, in milliseconds.
///
/// Each card carries its own `data-motion` (rather than one stagger container
/// over the grid) because the hover/press gestures are only wired on an
/// element the plugin scans, and a stagger container's children are not.
const HOME_FEATURE_CARD_STAGGER_MS: usize = 120;
const HOME_SECONDARY_DOC_SLUGS: &[&str] = &[
    "what-happens-when",
    "testing",
    "authorization",
    "jobs",
    "cloud-native",
    "deployment",
];

struct DocsNavGroup {
    label: &'static str,
    slugs: &'static [&'static str],
}

/// Sidebar heading for guides no [`DOCS_NAV_GROUPS`] entry claims.
const UNGROUPED_DOCS_LABEL: &str = "Reference";

const DOCS_NAV_GROUPS: &[DocsNavGroup] = &[
    DocsNavGroup {
        label: "Start here",
        slugs: &[
            "getting-started",
            "what-happens-when",
            "coming-from-other-frameworks",
            "generators",
            "starters",
            "platform-support",
        ],
    },
    DocsNavGroup {
        label: "Harvest",
        slugs: &[
            "autumn-harvest",
            "harvest-project-skeleton",
            "harvest-first-workflow",
            "harvest-standalone-axum",
            "harvest-durable-timers",
            "harvest-signals",
            "harvest-child-workflows",
            "harvest-idempotency",
            "harvest-reliability-knobs",
            "harvest-dags-and-schedules",
            "harvest-worker-routing",
            "harvest-operations",
            "harvest-testing",
            "harvest-webhooks",
            "harvest-broker-connectors",
        ],
    },
    DocsNavGroup {
        label: "Harvest agents",
        slugs: &[
            "harvest-durable-agents",
            "harvest-agent-mesh",
            "harvest-agent-swarm",
            "harvest-agent-cost-ledger",
            "harvest-mcp-tools",
            "harvest-remote-tasks",
            "harvest-sandbox-activities",
        ],
    },
    DocsNavGroup {
        label: "Harvest workflow patterns",
        slugs: &[
            "harvest-durable-routes",
            "harvest-durable-promises",
            "harvest-saga",
            "harvest-transactional-start",
            "harvest-transactional-activities",
            "harvest-typed-workflow-failures",
            "harvest-completion-callbacks",
            "harvest-completion-triggers",
            "harvest-calendars",
            "harvest-search-attributes",
            "harvest-streaming-progress",
            "harvest-workflow-logs",
            "harvest-logical-handle",
            "harvest-decision-boundaries",
            "harvest-sticky-routing",
            "harvest-fairness-keys",
            "harvest-retry-jitter",
            "harvest-debounce",
            "harvest-embedding",
            "harvest-sqlite-backend",
            "harvest-sqlite-plugin",
        ],
    },
    DocsNavGroup {
        label: "Harvest determinism and replay",
        slugs: &[
            "harvest-why-deterministic-replay",
            "harvest-workflow-determinism",
            "harvest-workflow-schema-contract",
            "harvest-verify",
            "harvest-replay-verify",
            "harvest-replay-drift-gate",
            "harvest-replay-debugger",
            "harvest-upgrade-check",
            "harvest-workflow-reset",
        ],
    },
    DocsNavGroup {
        label: "Harvest operations",
        slugs: &[
            "harvest-management-api",
            "harvest-openapi",
            "harvest-api-contract",
            "harvest-vantage-ui",
            "harvest-operator-role",
            "harvest-security-posture",
            "harvest-telemetry",
            "harvest-sharding",
            "harvest-partitioned-events",
            "harvest-archival",
            "harvest-audit-export",
            "harvest-cross-region-dr",
            "harvest-cost-deferral",
            "harvest-process-roles",
            "harvest-run-default-overrides",
            "harvest-activity-default-overrides",
            "harvest-claim-slots",
            "harvest-claim-batch",
            "harvest-claim-lean",
            "harvest-dag-and-retry-analyses",
            "harvest-comparison",
            "harvest-migrating-from-temporal",
        ],
    },
    DocsNavGroup {
        label: "Request surface",
        slugs: &[
            "accessibility",
            "middleware",
            "path-helpers",
            "routes-cli",
            "macro-transparency",
            "content-negotiation",
            "compression",
            "conditional-get",
            "downloads",
            "pagination",
            "active-search-and-autocomplete",
            "wizards",
            "nested-forms",
            "flash",
            "tabs",
            "keyboard",
            "widget-packs",
            "display-widgets",
            "accordion",
            "drawer",
            "popover-and-menu",
            "tooltip",
            "seo",
            "schema-org",
            "pdf-downloads",
            "extractors",
            "forms",
            "cors",
        ],
    },
    DocsNavGroup {
        label: "Content and community",
        slugs: &[
            "rich-text",
            "commentable",
            "votable",
            "feeds",
            "notifications",
            "collaboration",
        ],
    },
    DocsNavGroup {
        label: "Data and auth",
        slugs: &[
            "testing",
            "transactions",
            "seeding",
            "storage",
            "mail",
            "mail-compliance",
            "authorization",
            "signed-webhooks",
            "signing-secrets",
            "hooks-and-transactions",
            "repositories",
            "migrations",
            "table-ownership",
            "table-width",
            "database-boundaries",
            "soft-delete",
            "state-machines",
            "version-history",
            "full-text-search",
            "search",
            "aggregates",
            "counter-cache",
            "storage-variants",
            "attribute-encryption",
            "oauth",
            "step-up-authentication",
            "credentials",
            "bot-protection",
            "idempotency",
            "submit-tokens",
            "logging-pii",
            "declarative-schema",
            "events",
            "lifecycle",
            "authentication",
            "route-auth-coverage",
            "audit-logging",
            "retention-sweeps",
            "ledgered-entities",
            "query-budgets",
            "derivations",
            "cache-coherence",
            "money",
            "connection-poolers",
        ],
    },
    DocsNavGroup {
        label: "Realtime and jobs",
        slugs: &[
            "realtime",
            "websockets",
            "jobs",
            "tasks",
            "operating-background-jobs",
            "scheduled-multi-replica",
            "admin",
            "presence",
            "web-push",
            "outbox",
        ],
    },
    DocsNavGroup {
        label: "APIs and integrations",
        slugs: &[
            "api-versioning",
            "outbound-http",
            "iroh",
            "outbound-webhooks",
            "mcp",
            "openapi",
            "billing",
            "wire-contracts",
            "aeo",
            "webmcp",
        ],
    },
    DocsNavGroup {
        label: "Security and compliance",
        slugs: &[
            "agent-authority",
            "posture-gate",
            "supply-chain",
            "confidential-fields",
            "data-classification",
            "data-retention",
            "data-scrubbing",
            "cookie-consent",
            "data-capsules",
        ],
    },
    DocsNavGroup {
        label: "Delivery and experiments",
        slugs: &["feature-flags", "experiments", "runtime-config"],
    },
    DocsNavGroup {
        label: "Operations and reliability",
        slugs: &[
            "resilience",
            "health-indicators",
            "metrics-sources",
            "error-reporting",
            "maintenance-mode",
            "staged-deploys",
            "rate-limiting",
            "distributed-locks",
            "cache-stampede",
            "fragment-caching",
            "operator-alerts",
            "security-posture-manifest",
            "tls",
            "daemon",
            "metrics",
            "server-timing",
            "failure-capsules",
            "capacity-contracts",
            "sla",
            "hot-upgrades",
            "timeouts-and-budgets",
            "connection-limits",
            "overload-signals",
            "slo",
            "fault-injection",
            "cost",
        ],
    },
    DocsNavGroup {
        label: "Developer experience",
        slugs: &[
            "dev-error-overlay",
            "dev-inspector",
            "devtools",
            "ui-preview",
            "dev-loop-latency",
            "system-tests",
            "format-helpers",
            "widget-styling",
            "transition-effects",
            "wasm-islands",
            "stories",
            "time-zones",
            "console",
            "simulation-testing",
            "architecture-graph",
            "constela",
        ],
    },
    DocsNavGroup {
        label: "Scale and tenancy",
        slugs: &[
            "sharding",
            "tenant-cells",
            "sqlite-in-production",
            "clustering",
            "cell-isolation",
            "sqlite-fleet",
        ],
    },
    DocsNavGroup {
        label: "Desktop and mobile",
        slugs: &[
            "tauri",
            "tauri-mobile-in-process",
            "tauri-mobile-offline-sync",
            "tauri-mobile-thin-client",
        ],
    },
    DocsNavGroup {
        label: "Extending and shipping",
        slugs: &[
            "custom-subsystems",
            "extensibility",
            "media",
            "cloud-native",
            "kubernetes",
            "route-groups",
            "i18n",
            "upgrading",
            "edge",
            "fleet-deploys",
            "plugin-assets",
            "sandboxed-plugins",
            "deployment",
        ],
    },
];

/// Home-page prose, kept as constants rather than string literals inside
/// `html!` so [`markdown`] can render the *same* sentences instead of a second
/// copy that drifts on the next edit.
const HOME_HEADLINE: &str = "Ship the app, not the plumbing.";
const HOME_LEDE: &str = "Autumn gives Rust teams the batteries they expect from mature app \
     frameworks: typed routes, Maud views, Postgres persistence, background work, health checks, \
     and production defaults in one server-rendered path.";
const HARVEST_LEDE: &str = "Harvest adds Postgres-backed durable workflows to Autumn: activities, \
     timers, signals, child workflows, DAG schedules, replay, dead letters, and a management API \
     without operating a separate workflow server.";

const HOME_ROUTE_EXAMPLE: &str = r#"use autumn_web::prelude::*;

#[get("/")]
async fn index() -> Markup {
    html! { h1 { "Hello, Autumn." } }
}

#[autumn_web::main]
async fn main() {
    autumn_web::app()
        .routes(routes![index])
        .run()
        .await;
}"#;

pub fn render_home_page(registry: &DocRegistry) -> Markup {
    html! {
        (doctype())
        html lang="en" {
            (document_head(&PageMeta::home()))
            body class="site-shell home-shell" {
                (skip_link())
                (site_header("home"))
                main id="main-content" class="home-main" tabindex="-1" aria-labelledby="page-title" {
                    section class="home-hero" {
                        // Eyebrow, headline, lede and actions rise in one
                        // after another; the CTAs then pop in on top of that
                        // and answer hover and press.
                        div class="hero-copy" data-motion="fade-up" data-motion-stagger="90" {
                            p class="eyebrow" { (VERSION_LABEL) }
                            h1 id="page-title" { (HOME_HEADLINE) }
                            p class="hero-lede" { (HOME_LEDE) }
                            div class="hero-actions" {
                                a
                                    class="button button-primary"
                                    href=(DOCS_START_PATH)
                                    data-motion="zoom-in"
                                    data-motion-delay="320"
                                    data-motion-ease="spring(320,22,1)"
                                    data-motion-hover="scale(1.04)"
                                    data-motion-press="scale(0.96)"
                                { "Get started" }
                                a
                                    class="button button-secondary"
                                    href="/docs/what-happens-when"
                                    data-motion="zoom-in"
                                    data-motion-delay="400"
                                    data-motion-ease="spring(320,22,1)"
                                    data-motion-hover="scale(1.04)"
                                    data-motion-press="scale(0.96)"
                                { "Read the docs" }
                            }
                        }
                        (Motion::blur_in().delay(220).duration(0.9).wrap(html! {
                            (PreEscaped(render_highlighted_code_block(Some("rust"), HOME_ROUTE_EXAMPLE)))
                        }))
                    }
                    (home_harvest_release())
                    (home_plugins_band())
                    section class="home-featured" aria-labelledby="featured-guides-title" {
                        div class="home-section-header" {
                            p class="eyebrow" { "Start with intent" }
                            h2 id="featured-guides-title" { "Pick your entry point" }
                        }
                        div class="home-featured-grid" {
                            @for (index, page) in HOME_FEATURED_DOC_SLUGS
                                .iter()
                                .filter_map(|slug| registry.page(slug))
                                .enumerate()
                            {
                                (home_feature_card(page, index))
                            }
                        }
                    }
                    section class="home-secondary" aria-labelledby="common-paths-title" {
                        div class="home-section-header" {
                            p class="eyebrow" { "Core workflows" }
                            h2 id="common-paths-title" { "Build, test, secure, and deploy" }
                        }
                        div class="home-secondary-grid" data-motion="fade-up" data-motion-stagger="60" {
                            @for page in home_secondary_pages(registry) {
                                a class="home-secondary-link" href=(seo::docs_path(&page.slug)) {
                                    span class="feature-title" { (&page.title) }
                                    span class="feature-description" { (&page.description) }
                                }
                            }
                        }
                    }
                    (home_mcp_endpoint())
                }
                (site_footer())
            }
        }
    }
}

fn home_harvest_release() -> Markup {
    html! {
        section class="home-harvest" aria-labelledby="harvest-release-title" data-motion="fade-up" {
            div class="home-harvest-copy" {
                p class="eyebrow" { "Companion release" }
                h2 id="harvest-release-title" { "Autumn Harvest " (seo::HARVEST_VERSION) }
                p { (HARVEST_LEDE) }
            }
            div class="home-harvest-actions" {
                a class="button button-primary" href=(HARVEST_DOC_PATH) { "Read Harvest overview" }
                a class="button button-secondary" href=(HARVEST_GUIDE_START_PATH) { "Guide" }
                a class="button button-secondary" href=(seo::HARVEST_RUSTDOC_URL) { "API docs" }
                a class="button button-secondary" href=(seo::HARVEST_CRATES_IO_URL) { "Crate" }
            }
        }
    }
}

/// Home-page band that points at the plugin catalog.
fn home_plugins_band() -> Markup {
    html! {
        section class="home-harvest home-plugins" aria-labelledby="home-plugins-title" data-motion="fade-up" {
            div class="home-harvest-copy" {
                p class="eyebrow" { "Ecosystem" }
                h2 id="home-plugins-title" { (plugins::PLUGINS.len()) " published plugins" }
                p { (PLUGINS_LEDE) }
            }
            div class="home-harvest-actions" {
                a class="button button-primary" href=(PLUGINS_PATH) { "Browse plugins" }
            }
        }
    }
}

/// The plugin catalog: one section for each category, one card for each
/// crate.
#[must_use]
pub fn render_plugins_page() -> Markup {
    html! {
        (doctype())
        html lang="en" {
            (document_head(&PageMeta::plugins()))
            body class="site-shell home-shell" {
                (skip_link())
                (site_header("plugins"))
                main id="main-content" class="home-main plugins-main" tabindex="-1" aria-labelledby="page-title" {
                    header class="plugins-header" {
                        p class="eyebrow" { (VERSION_LABEL) " ecosystem" }
                        h1 id="page-title" { "Plugins" }
                        p class="hero-lede" { (PLUGINS_LEDE) }
                        nav class="plugins-jump" aria-label="Plugin categories" {
                            @for category in PluginCategory::ALL {
                                a href={ "#" (category.id()) } { (category.label()) }
                            }
                        }
                    }
                    @for category in PluginCategory::ALL {
                        section class="plugins-section" id=(category.id()) aria-labelledby={ (category.id()) "-title" } {
                            div class="home-section-header" {
                                h2 id={ (category.id()) "-title" } { (category.label()) }
                            }
                            ul class="plugins-grid" role="list" {
                                @for plugin in plugins::plugins_in(category) {
                                    (plugin_card(plugin))
                                }
                            }
                        }
                    }
                }
                (site_footer())
            }
        }
    }
}

fn plugin_card(plugin: &Plugin) -> Markup {
    html! {
        li class="plugin-card" {
            h3 class="plugin-name" { code { (plugin.crate_name) } }
            p class="feature-description" { (plugin.summary) }
            p class="plugin-links" {
                a href=(plugin.crates_io_url()) aria-label={ (plugin.crate_name) " on crates.io" } { "crates.io" }
                a href=(plugin.docs_rs_url()) aria-label={ (plugin.crate_name) " API docs" } { "API docs" }
                a href=(plugin.repository) aria-label={ (plugin.crate_name) " source" } { "Source" }
            }
        }
    }
}

/// Home-page band advertising the site's own MCP server.
///
/// The endpoint is useless if nobody knows it exists, and the people who would
/// point an agent at it are reading this page, not a changelog. The snippet is
/// the whole setup — one command, no key, no account.
fn home_mcp_endpoint() -> Markup {
    html! {
        section class="home-mcp" aria-labelledby="mcp-endpoint-title" data-motion="fade-up" {
            div class="home-mcp-copy" {
                p class="eyebrow" { "For coding agents" }
                h2 id="mcp-endpoint-title" { "Point your agent at these docs" }
                p {
                    "This site serves its own guides over the Model Context Protocol at "
                    code { (seo::absolute_url(crate::MCP_MOUNT_PATH)) }
                    ". Any MCP-capable coding agent can search the guides and read them as Markdown, "
                    "so it answers from the "
                    (VERSION_LABEL)
                    " docs that are deployed rather than from whatever it remembers. "
                    "No key, no account — it is a public read-only endpoint."
                }
                // An agent that cannot speak MCP — a crawler, a `curl` in a
                // shell tool — still has a way in, and this is the only place
                // on the site that says so.
                p {
                    "An agent that does not speak MCP can ask any page here for its Markdown "
                    "instead of scraping the HTML: send "
                    code { "Accept: text/markdown" }
                    " and the same URL answers with the guide's source."
                }
            }
            div class="home-mcp-example" {
                (PreEscaped(render_highlighted_code_block(Some("bash"), &home_mcp_example())))
                p class="home-mcp-actions" {
                    a class="button button-secondary" href=(seo::docs_path("mcp")) {
                        "How Autumn builds MCP servers"
                    }
                }
            }
        }
    }
}

/// Setup for the site's own MCP server, in the two forms an agent is wired up:
/// a Claude Code command, and the `mcpServers` entry every other client takes.
///
/// Built from [`crate::MCP_MOUNT_PATH`] rather than written out, so the snippet
/// a visitor copies cannot drift from the path the app actually mounts.
fn home_mcp_example() -> String {
    const TEMPLATE: &str = r#"claude mcp add --transport http autumn-docs \
  {endpoint}

# or, in an MCP client's config file:
{ "mcpServers": {
    "autumn-docs": {
      "type": "http",
      "url": "{endpoint}"
    } } }"#;

    TEMPLATE.replace("{endpoint}", &seo::absolute_url(crate::MCP_MOUNT_PATH))
}

fn home_feature_card(page: &DocPage, index: usize) -> Markup {
    let kicker = match page.slug.as_str() {
        "getting-started" => "Build first",
        "coming-from-other-frameworks" => "Map what you know",
        _ => "Guide",
    };

    html! {
        a
            class="home-feature-card"
            href=(seo::docs_path(&page.slug))
            data-motion="scale"
            data-motion-delay=(index * HOME_FEATURE_CARD_STAGGER_MS)
            data-motion-hover="scale(1.02)"
            data-motion-press="scale(0.98)"
        {
            span class="home-card-kicker" { (kicker) }
            h2 class="home-card-title" { (&page.title) }
            p { (&page.description) }
            span class="home-card-action" { "Read guide" }
        }
    }
}

fn home_secondary_pages(registry: &DocRegistry) -> Vec<&DocPage> {
    let pages = HOME_SECONDARY_DOC_SLUGS
        .iter()
        .filter_map(|slug| registry.page(slug))
        .collect::<Vec<_>>();

    if pages.is_empty() {
        registry
            .pages()
            .iter()
            .filter(|page| !HOME_FEATURED_DOC_SLUGS.contains(&page.slug.as_str()))
            .take(6)
            .collect()
    } else {
        pages
    }
}

pub fn render_docs_page(registry: &DocRegistry, page: &DocPage) -> Markup {
    let (previous_page, next_page) = docs_navigation_neighbors(registry, &page.slug);

    html! {
        (doctype())
        html lang="en" {
            (document_head(&PageMeta::docs(page)))
            body class="site-shell docs-shell" {
                (skip_link())
                // Reading-progress bar for long guides, driven by page scroll.
                (Motion::scroll_progress())
                (site_header("docs"))
                div class="docs-layout" {
                    (docs_sidebar(registry, Some(&page.slug)))
                    main id="main-content" class="docs-main" tabindex="-1" aria-labelledby="page-title" {
                        article class="docs-article" aria-labelledby="page-title" {
                            header class="article-header" {
                                p class="eyebrow" { (VERSION_LABEL) }
                                h1 id="page-title" { (&page.title) }
                                p { (&page.description) }
                                a class="docs-mobile-nav-link" href="#docs-navigation" {
                                    "Browse docs"
                                }
                            }
                            div class="article-body" {
                                (PreEscaped(page.html()))
                            }
                        }
                        nav class="docs-pagination" aria-label="Docs pagination" {
                            @if let Some(previous) = previous_page {
                                a class="pagination-link previous" href=(format!("/docs/{}", previous.slug)) {
                                    span { "Previous" }
                                    strong { (&previous.title) }
                                }
                            } @else {
                                span class="pagination-placeholder" {}
                            }
                            @if let Some(next) = next_page {
                                a class="pagination-link next" href=(format!("/docs/{}", next.slug)) {
                                    span { "Next" }
                                    strong { (&next.title) }
                                }
                            } @else {
                                span class="pagination-placeholder" {}
                            }
                        }
                    }
                    aside class="docs-toc" aria-label="On this page" {
                        p class="toc-label" { "On this page" }
                        nav aria-label="On this page" {
                            @for item in page.toc() {
                                a class=(format!("toc-link depth-{}", item.level)) href=(format!("#{}", item.id)) {
                                    (&item.title)
                                }
                            }
                        }
                    }
                }
                (site_footer())
            }
        }
    }
}

fn docs_navigation_neighbors<'a>(
    registry: &'a DocRegistry,
    slug: &str,
) -> (Option<&'a DocPage>, Option<&'a DocPage>) {
    let pages = docs_navigation_pages(registry);
    let Some(index) = pages.iter().position(|page| page.slug == slug) else {
        return (None, None);
    };

    let previous = index
        .checked_sub(1)
        .and_then(|previous| pages.get(previous).copied());
    let next = pages.get(index + 1).copied();

    (previous, next)
}

/// Ordered pagination list for [`docs_navigation_neighbors`]: every
/// [`DOCS_NAV_GROUPS`] slug in group order, then any remaining guide, each
/// slug kept once.
///
/// `seen_slugs` used to be a `Vec` deduped with `.contains`, an O(seen so
/// far) scan per slug — the same shape as the linear scans #47 replaced in
/// `doc_group_label`/`is_grouped_doc_slug`, just not caught by that pass
/// since it lives in a different function over the same table. Measured at
/// 18,960,830 instructions (mean of two callgrind runs), ~19% of
/// `profile_docs_page_render`'s isolated per-request loop; a `HashSet` gives
/// each slug an O(1) amortized membership check instead, which measured
/// -46.4% on the same harness. `#[inline(never)]` kept for the same
/// attribution reason #47 gives.
#[inline(never)]
fn docs_navigation_pages(registry: &DocRegistry) -> Vec<&DocPage> {
    let mut pages = Vec::new();
    let mut seen_slugs = HashSet::new();

    for group in DOCS_NAV_GROUPS {
        for slug in group.slugs {
            if !seen_slugs.insert(*slug) {
                continue;
            }

            if let Some(page) = registry.page(slug) {
                pages.push(page);
            }
        }
    }

    for page in registry.pages() {
        if seen_slugs.insert(page.slug.as_str()) {
            pages.push(page);
        }
    }

    pages
}

fn docs_sidebar(registry: &DocRegistry, active_slug: Option<&str>) -> Markup {
    let disclosure_script_path = versioned_asset_path(DOCS_NAV_DISCLOSURE_JS_PATH);

    html! {
        aside id="docs-navigation" class="docs-sidebar" aria-label="Docs navigation" {
            (docs_search_box())
            // Wrapped in a native disclosure, closed by default on narrow
            // viewports by docs-nav-disclosure.js, so keyboard/AT users
            // don't have to tab through every nav link before reaching the
            // article (issue #25). `open` here keeps the nav fully usable
            // with JavaScript disabled.
            details class="docs-nav-disclosure" open {
                summary class="docs-nav-summary" { "Docs" }
                nav aria-label="Docs sections" {
                    @for group in DOCS_NAV_GROUPS {
                        @if docs_nav_group_has_pages(registry, group) {
                            section class="docs-nav-section" {
                                p class="docs-nav-section-title" { (group.label) }
                                @for slug in group.slugs {
                                    @if let Some(page) = registry.page(slug) {
                                        (docs_nav_link(page, active_slug))
                                    }
                                }
                            }
                        }
                    }
                    @if registry.pages().iter().any(|page| !is_grouped_doc_slug(&page.slug)) {
                        section class="docs-nav-section" {
                            p class="docs-nav-section-title" { (UNGROUPED_DOCS_LABEL) }
                            @for page in registry.pages() {
                                @if !is_grouped_doc_slug(&page.slug) {
                                    (docs_nav_link(page, active_slug))
                                }
                            }
                        }
                    }
                }
            }
            script src=(disclosure_script_path) defer {}
        }
    }
}

fn docs_search_box() -> Markup {
    let config = ActiveSearchConfig::new(DOCS_SEARCH_PATH, DOCS_SEARCH_RESULTS_TARGET)
        .placeholder("Search the guides…")
        .min_length(2)
        // htmx toggles the `htmx-request` class on this element while the search
        // request is in flight, revealing the loading spinner below.
        .indicator(DOCS_SEARCH_INDICATOR_TARGET);

    html! {
        div class="docs-search" {
            (active_search("docs-search", "Search docs", &config))
            // Loading indicator: hidden by default (opacity 0), shown by htmx
            // while the request runs. Purely visual — the results container is
            // the live region that announces updates — so it is aria-hidden.
            // Without JavaScript htmx never adds `htmx-request`, so it stays
            // hidden and never gets stuck for the `<noscript>` fallback.
            div
                id="docs-search-indicator"
                class="docs-search-indicator htmx-indicator"
                aria-hidden="true"
            {
                span class="docs-search-spinner" {}
                span { "Searching…" }
            }
        }
        // The active-search widget is driven by htmx; the framework serves this
        // script automatically at runtime.
        script src=(HTMX_JS_PATH) defer {}
    }
}

/// Render the htmx results partial returned by the docs search handler.
pub fn render_docs_search_results(query: &str, hits: &[SearchHit]) -> Markup {
    if hits.is_empty() {
        return active_search_empty_state(&format!("No guides match “{query}”."));
    }

    html! {
        p class="docs-search-summary" {
            (format!(
                "{} result{} for “{}”",
                hits.len(),
                if hits.len() == 1 { "" } else { "s" },
                query
            ))
        }
        // Animated by the motion plugin's `htmx:afterSwap` re-scan, so each
        // keystroke's results cascade in without any search-specific script.
        ul
            class="docs-search-results-list"
            data-motion="fade-up"
            data-motion-stagger="35"
            data-motion-duration="0.35"
        {
            @for hit in hits {
                li class="docs-search-result" {
                    a class="docs-search-result-link" href=(seo::docs_path(&hit.slug)) {
                        span class="docs-search-result-title" { (&hit.title) }
                        @if !hit.snippet.is_empty() {
                            span class="docs-search-result-snippet" { (&hit.snippet) }
                        }
                    }
                }
            }
        }
    }
}

/// Render a full docs page wrapping the search results, used for non-htmx
/// requests such as the widget's `<noscript>` GET-form fallback.
pub fn render_docs_search_page(registry: &DocRegistry, query: &str, results: Markup) -> Markup {
    html! {
        (doctype())
        html lang="en" {
            (document_head(&PageMeta::noindex(
                "Search the docs | Autumn",
                "Search the Autumn documentation guides.",
                DOCS_SEARCH_PATH,
            )))
            body class="site-shell docs-shell" {
                (skip_link())
                (site_header("docs"))
                div class="docs-layout" {
                    (docs_sidebar(registry, None))
                    main id="main-content" class="docs-main" tabindex="-1" aria-labelledby="page-title" {
                        article class="docs-article" aria-labelledby="page-title" {
                            header class="article-header" {
                                p class="eyebrow" { "Search" }
                                h1 id="page-title" { "Search the guides" }
                                @if query.is_empty() {
                                    p { "Enter a search term to find matching guides." }
                                } @else {
                                    p { "Results for “" (query) "”." }
                                }
                                a class="docs-mobile-nav-link" href="#docs-navigation" {
                                    "Browse docs"
                                }
                            }
                            div class="article-body" {
                                (results)
                            }
                        }
                    }
                }
                (site_footer())
            }
        }
    }
}

/// Renders `href` via `format_args!` directly into maud's output buffer
/// rather than `seo::docs_path(&page.slug)`: `docs_path` allocates and
/// returns an owned `String` that maud's attribute writer would immediately
/// escape into the buffer and then drop. `Arguments`'s `Render` impl writes
/// straight to the buffer, so this link — rendered once per registry page,
/// once per full sidebar render — skips that allocation entirely.
fn docs_nav_link(page: &DocPage, active_slug: Option<&str>) -> Markup {
    if active_slug == Some(page.slug.as_str()) {
        html! {
            a
                class="docs-nav-link active"
                aria-current="page"
                href=(format_args!("{}{}", seo::DOCS_PATH_PREFIX, page.slug))
            {
                span { (&page.title) }
            }
        }
    } else {
        html! {
            a
                class="docs-nav-link"
                href=(format_args!("{}{}", seo::DOCS_PATH_PREFIX, page.slug))
            {
                span { (&page.title) }
            }
        }
    }
}

fn docs_nav_group_has_pages(registry: &DocRegistry, group: &DocsNavGroup) -> bool {
    group.slugs.iter().any(|slug| registry.page(slug).is_some())
}

/// Maps each grouped guide's slug straight to its sidebar group label, built
/// once from [`DOCS_NAV_GROUPS`] instead of walked on every lookup.
///
/// `doc_group_label` and `is_grouped_doc_slug` used to each re-scan every
/// group's slice on every call — 140 slugs across 13 groups, compared
/// linearly until one matched: O(slug count) per call, so O(page count *
/// slug count) across a full page render or docs-API request. Profiled at
/// 1,049,133 instructions (`doc_group_label`, ~7.7% of `profile_docs_api`'s
/// isolated per-request loop) and 3,241,420 instructions
/// (`is_grouped_doc_slug`, called from the sidebar's ungrouped-section check
/// on every docs page render). A `HashMap` lookup replaces both linear scans
/// with a single hash and probe, O(1) per call: on this corpus (140 slugs)
/// that measured -57.0% and -60.6% respectively on the same harnesses, and a
/// synthetic sweep at 140/560/2240 slugs (not committed — see the fix
/// commit) confirms the shape rather than just the constant: the old scan's
/// cost per lookup scaled with slug count (≈5,745 instructions/slug at every
/// size tested) while the new lookup's only size-dependent cost is building
/// the map once, not looking things up in it.
///
/// Built by iterating [`DOCS_NAV_GROUPS`] in order and keeping the first
/// label seen for a slug (`entry` / `or_insert`), so a slug listed in more
/// than one group would still resolve to the first group that claims it —
/// the same rule the old linear scan applied — though no slug in the corpus
/// today is actually listed twice.
static DOC_GROUP_INDEX: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let mut index = HashMap::new();
    for group in DOCS_NAV_GROUPS {
        for slug in group.slugs {
            index.entry(*slug).or_insert(group.label);
        }
    }
    index
});

/// Whether `slug` belongs to any [`DOCS_NAV_GROUPS`] entry, i.e. whether the
/// sidebar's `"Reference"` fallback section should list it.
#[inline(never)]
fn is_grouped_doc_slug(slug: &str) -> bool {
    DOC_GROUP_INDEX.contains_key(slug)
}

/// Label of the sidebar section a guide belongs to, or `"Reference"` for a
/// guide no group claims — the same fallback heading the sidebar renders.
///
/// Exposed so the JSON docs API can ship the site's own grouping to agents,
/// which is otherwise the only navigational structure the guides have.
#[must_use]
#[inline(never)]
pub fn doc_group_label(slug: &str) -> &'static str {
    DOC_GROUP_INDEX
        .get(slug)
        .copied()
        .unwrap_or(UNGROUPED_DOCS_LABEL)
}

pub fn render_missing_docs_page(registry: &DocRegistry, slug: &str) -> Markup {
    html! {
        (doctype())
        html lang="en" {
            (document_head(&PageMeta::noindex(
                "Docs page not found | Autumn",
                "The requested Autumn documentation page was not found.",
                &seo::docs_path(slug),
            )))
            body class="site-shell docs-shell" {
                (skip_link())
                (site_header("docs"))
                div class="docs-layout missing-layout" {
                    (docs_sidebar(registry, None))
                    main id="main-content" class="docs-main" tabindex="-1" aria-labelledby="page-title" {
                        article class="docs-article missing-page" aria-labelledby="page-title" {
                            p class="eyebrow" { "404" }
                            h1 id="page-title" { "That docs page is not in the stack" }
                            p {
                                "No Autumn docs page exists for "
                                code { (slug) }
                                ". The route is valid; the page is not."
                            }
                            a class="button button-primary" href=(DOCS_START_PATH) { "Back to Getting Started" }
                        }
                    }
                }
                (site_footer())
            }
        }
    }
}

pub fn render_docs_load_error(error: &dyn std::error::Error) -> Markup {
    html! {
        (doctype())
        html lang="en" {
            (document_head(&PageMeta::noindex(
                "Docs failed to load | Autumn",
                "The Autumn documentation content failed to load.",
                "/",
            )))
            body class="site-shell docs-shell" {
                (skip_link())
                (site_header("docs"))
                main id="main-content" class="centered-error" tabindex="-1" aria-labelledby="page-title" {
                    p class="eyebrow" { "500" }
                    h1 id="page-title" { "Docs failed to load" }
                    p { "The bundled Markdown content could not be parsed." }
                    pre class="error-detail" { code { (error.to_string()) } }
                }
            }
        }
    }
}

struct PageMeta {
    title: String,
    description: String,
    canonical_path: String,
    robots: &'static str,
    og_type: &'static str,
    structured_data: Option<String>,
}

impl PageMeta {
    fn home() -> Self {
        Self {
            title: "Autumn: Rust Web Framework for Server-Rendered Apps".to_owned(),
            description: seo::SITE_DESCRIPTION.to_owned(),
            canonical_path: "/".to_owned(),
            robots: "index,follow,max-snippet:-1,max-image-preview:large,max-video-preview:-1",
            og_type: "website",
            structured_data: Some(seo::home_structured_data()),
        }
    }

    fn docs(page: &DocPage) -> Self {
        Self {
            title: format!("{} | Autumn Rust Web Framework Docs", page.title),
            description: page.description.clone(),
            canonical_path: seo::docs_path(&page.slug),
            robots: "index,follow,max-snippet:-1,max-image-preview:large,max-video-preview:-1",
            og_type: "article",
            structured_data: Some(seo::docs_structured_data(page)),
        }
    }

    fn plugins() -> Self {
        Self {
            title: "Plugins | Autumn Rust Web Framework".to_owned(),
            description: PLUGINS_LEDE.to_owned(),
            canonical_path: PLUGINS_PATH.to_owned(),
            robots: "index,follow,max-snippet:-1,max-image-preview:large,max-video-preview:-1",
            og_type: "website",
            structured_data: None,
        }
    }

    fn noindex(title: &str, description: &str, canonical_path: &str) -> Self {
        Self {
            title: title.to_owned(),
            description: description.to_owned(),
            canonical_path: canonical_path.to_owned(),
            robots: "noindex,follow",
            og_type: "website",
            structured_data: None,
        }
    }

    fn canonical_url(&self) -> String {
        seo::absolute_url(&self.canonical_path)
    }
}

fn document_head(meta: &PageMeta) -> Markup {
    let canonical_url = meta.canonical_url();
    let image_url = seo::site_image_url(ASSET_VERSION);
    let icon_path = versioned_asset_path(BRAND_MARK_1X_PATH);
    let stylesheet_path = versioned_asset_path("/static/css/site.css");
    let copy_code_script_path = versioned_asset_path("/static/js/copy-code.js");
    let webmcp_script_path = versioned_asset_path("/static/js/webmcp.js");

    html! {
        head {
            meta charset="utf-8";
            meta name="viewport" content="width=device-width, initial-scale=1";
            meta name="description" content=(&meta.description);
            meta name="robots" content=(meta.robots);
            meta name="theme-color" content="#b94722";
            meta name="application-name" content=(seo::SITE_NAME);
            title { (&meta.title) }
            link rel="canonical" href=(&canonical_url);
            link rel="icon" href=(icon_path) type="image/png";
            link rel="sitemap" type="application/xml" href="/sitemap.xml";
            link rel="ard" type="application/json" href=(seo::ARD_PATH);
            // Before site.css, so the site can restyle `.motion-progress`.
            (motion_stylesheet())
            link rel="stylesheet" href=(stylesheet_path);
            meta property="og:site_name" content=(seo::SITE_NAME);
            meta property="og:type" content=(meta.og_type);
            meta property="og:title" content=(&meta.title);
            meta property="og:description" content=(&meta.description);
            meta property="og:url" content=(&canonical_url);
            meta property="og:image" content=(&image_url);
            meta name="twitter:card" content="summary";
            meta name="twitter:title" content=(&meta.title);
            meta name="twitter:description" content=(&meta.description);
            meta name="twitter:image" content=(&image_url);
            @if let Some(structured_data) = &meta.structured_data {
                script type="application/ld+json" { (PreEscaped(structured_data)) }
            }
            script src=(copy_code_script_path) defer {}
            script src=(webmcp_script_path) defer {}
            (motion_script())
        }
    }
}

fn versioned_asset_path(path: &str) -> String {
    format!("{path}?v={ASSET_VERSION}")
}

fn doctype() -> Markup {
    PreEscaped("<!doctype html>".to_owned())
}

fn skip_link() -> Markup {
    html! {
        a class="skip-link" href="#main-content" { "Skip to main content" }
    }
}

fn site_header(active: &str) -> Markup {
    let brand_mark_1x = versioned_asset_path(BRAND_MARK_1X_PATH);
    let brand_mark_2x = versioned_asset_path(BRAND_MARK_2X_PATH);
    let brand_srcset = format!("{brand_mark_1x} 1x, {brand_mark_2x} 2x");

    html! {
        header class="site-header" {
            a class="brand" href="/" aria-label="Autumn home" {
                img
                    src=(brand_mark_1x)
                    srcset=(brand_srcset)
                    alt=""
                    width="34"
                    height="34";
                span { "Autumn" }
            }
            nav class="site-nav" aria-label="Primary navigation" {
                @if active == "docs" {
                    a class="active" aria-current="location" href=(DOCS_START_PATH) { "Docs" }
                } @else {
                    a href=(DOCS_START_PATH) { "Docs" }
                }
                a href=(HARVEST_DOC_PATH) { "Harvest" }
                @if active == "plugins" {
                    a class="active" aria-current="page" href=(PLUGINS_PATH) { "Plugins" }
                } @else {
                    a href=(PLUGINS_PATH) { "Plugins" }
                }
                a href=(DOCS_START_PATH) { (seo::AUTUMN_VERSION) }
                a href=(seo::GITHUB_REPOSITORY_URL) { "GitHub" }
                a href=(seo::CRATES_IO_URL) { "crates.io" }
                a href="/docs/deployment" { "Deploy" }
            }
        }
    }
}

fn site_footer() -> Markup {
    html! {
        footer class="site-footer" {
            span {
                "Built with "
                a href=(seo::GITHUB_REPOSITORY_URL) { "Autumn" }
                "."
            }
            a href=(seo::WEBSITE_REPOSITORY_URL) { "Site source" }
            a href=(DOCS_START_PATH) { "Getting Started" }
            a href=(HARVEST_DOC_PATH) { "Harvest" }
            a href=(seo::HARVEST_REPOSITORY_URL) { "Harvest source" }
            a href=(PLUGINS_PATH) { "Plugins" }
            a href="/docs/deployment" { "Deployment" }
        }
    }
}
