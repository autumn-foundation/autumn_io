use autumn_plugin_motion::{MOTION_ASSETS, MotionPlugin};
use autumn_web::test::TestApp;

use autumn_io::docs::{DocRegistry, DocSource, DocsError, slugify_heading};
use autumn_io::export::{ExportConfig, ExportError, export_site};
use autumn_io::site::{render_docs_page, render_home_page};

const GUIDE_START_SLUG: &str = "getting-started";
const SITE_CSS: &str = include_str!("../static/css/site.css");
const COPY_CODE_JS: &str = include_str!("../static/js/copy-code.js");
const DOCS_NAV_DISCLOSURE_JS: &str = include_str!("../static/js/docs-nav-disclosure.js");

const QUICKSTART_SOURCE: &str = r#"+++
title = "Quickstart"
description = "Build and run your first Autumn app."
order = 10
+++

# Quickstart

## Create an app

```rust
use autumn_web::prelude::*;
```

```toml
autumn-web = "0.4"
```
"#;

const ROUTING_SOURCE: &str = r#"+++
title = "Routing"
description = "Define routes and path parameters."
order = 20
+++

# Routing

## Path parameters
"#;

const RAW_HTML_SOURCE: &str = r#"+++
title = "Raw HTML"
description = "Raw HTML should not pass through docs rendering."
order = 30
+++

# Raw HTML

<script>alert("xss")</script>

Inline <em>HTML</em> should render as text.
"#;

#[test]
fn parses_frontmatter_and_generates_article_metadata() {
    let registry = DocRegistry::from_sources([DocSource::new("quickstart", QUICKSTART_SOURCE)])
        .expect("valid docs source should parse");
    let page = registry
        .page("quickstart")
        .expect("quickstart should be registered");

    assert_eq!(page.title, "Quickstart");
    assert_eq!(page.description, "Build and run your first Autumn app.");
    assert_eq!(page.order, 10);
    assert_eq!(page.slug, "quickstart");
    assert!(
        page.html().contains("<h2 id=\"create-an-app\">"),
        "heading IDs should be generated from Markdown headings"
    );
    assert!(
        page.html()
            .contains("<pre tabindex=\"0\"><code class=\"language-rust\">"),
        "Rust code blocks should keep language metadata for copy controls, \
         and stay keyboard-focusable so their horizontal scroll is reachable"
    );
    assert!(
        page.html().contains("<span style=\"color:"),
        "code blocks should include server-rendered syntax highlight spans"
    );
    assert!(
        page.html().contains("autumn_web::prelude")
            && page.html().contains("autumn-web")
            && page.html().contains("language-toml"),
        "highlighting should preserve Rust and TOML code text and language classes"
    );
    assert!(
        !page.html().contains("<h1 id=\"quickstart\">"),
        "page title should be owned by the document template, not duplicated from Markdown"
    );
    assert_eq!(page.toc()[0].id, "create-an-app");
}

#[test]
fn registry_orders_pages_and_calculates_previous_next_links() {
    let registry = DocRegistry::from_sources([
        DocSource::new("routing", ROUTING_SOURCE),
        DocSource::new("quickstart", QUICKSTART_SOURCE),
    ])
    .expect("valid docs source should parse");

    let pages = registry.pages();
    assert_eq!(pages[0].slug, "quickstart");
    assert_eq!(pages[1].slug, "routing");

    let neighbors = registry.neighbors("routing");
    assert_eq!(
        neighbors.previous.expect("previous page").slug,
        "quickstart"
    );
    assert!(neighbors.next.is_none());
}

#[test]
fn registry_rejects_slugs_that_can_escape_routes_or_export_paths() {
    for slug in [
        "",
        ".",
        "..",
        "../escape",
        "nested/page",
        r"nested\page",
        "C:drive",
    ] {
        let error = DocRegistry::from_sources([DocSource::new(slug, QUICKSTART_SOURCE)])
            .expect_err("unsafe docs slugs should be rejected");

        assert!(
            matches!(error, DocsError::InvalidSlug(ref invalid) if invalid == slug),
            "expected InvalidSlug for {slug:?}, got {error:?}"
        );
    }
}

#[test]
fn slugifies_headings_for_stable_search_ready_anchors() {
    assert_eq!(
        slugify_heading("Autumn 0.4.0: Templates & Static Assets!"),
        "autumn-0-4-0-templates-static-assets"
    );
}

#[test]
fn rendered_docs_page_contains_nav_toc_and_copyable_code_block() {
    let registry = DocRegistry::from_sources([
        DocSource::new("quickstart", QUICKSTART_SOURCE),
        DocSource::new("routing", ROUTING_SOURCE),
    ])
    .expect("valid docs source should parse");
    let page = registry.page("quickstart").expect("quickstart exists");
    let html = render_docs_page(&registry, page).into_string();

    assert!(html.contains("docs-sidebar"));
    assert!(html.contains(r#"<aside id="docs-navigation" class="docs-sidebar""#));
    // The search box wires an htmx loading indicator: the input targets the
    // indicator via hx-indicator and the indicator element renders in-place.
    assert!(html.contains(r##"hx-indicator="#docs-search-indicator""##));
    assert!(html.contains(r#"id="docs-search-indicator""#));
    assert!(html.contains("docs-search-spinner"));
    assert!(html.contains(r##"href="#docs-navigation""##));
    assert!(html.contains("href=\"/docs/routing\""));
    assert!(html.contains("docs-toc"));
    assert!(html.contains("href=\"#create-an-app\""));
    assert!(html.contains("data-copy-code"));
    assert!(html.contains(r#"<div class="code-block-header">"#));
    assert!(html.contains(r#"<span class="code-language">Rust</span>"#));
    assert!(html.contains(r#"<span class="code-window-dots" aria-hidden="true">"#));
    assert!(html.contains("Next"));
}

#[test]
fn docs_sidebar_nav_links_render_inside_a_native_disclosure() {
    // On narrow viewports the 140-link sidebar nav sat first in DOM order,
    // forcing keyboard/AT users to tab through every link before reaching
    // the article (issue #25). Wrapping the link list in <details>/<summary>
    // lets a small script collapse it by default on mobile, without
    // reordering the DOM (which would break screen-reader source order).
    let registry = DocRegistry::from_sources([
        DocSource::new("quickstart", QUICKSTART_SOURCE),
        DocSource::new("routing", ROUTING_SOURCE),
    ])
    .expect("valid docs source should parse");
    let page = registry.page("quickstart").expect("quickstart exists");
    let html = render_docs_page(&registry, page).into_string();

    // Server-rendered markup defaults to `open` so the nav stays fully
    // usable with JavaScript disabled or before the script runs.
    assert!(html.contains(r#"<details class="docs-nav-disclosure" open>"#));
    assert!(html.contains(r#"<summary class="docs-nav-summary">Docs</summary>"#));

    let sidebar = html
        .split_once(r#"<aside id="docs-navigation" class="docs-sidebar""#)
        .and_then(|(_, rest)| rest.split_once("</aside>"))
        .map(|(sidebar, _)| sidebar)
        .expect("docs sidebar should render");

    let details_open = sidebar
        .find("<details")
        .expect("disclosure should wrap the nav links");
    let first_link = sidebar
        .find(r#"href="/docs/routing""#)
        .expect("nav link should render");
    let details_close = sidebar.find("</details>").expect("disclosure should close");
    assert!(
        details_open < first_link && first_link < details_close,
        "nav links must render inside the <details> disclosure"
    );

    // The disclosure script only makes sense on pages that render the
    // sidebar, so it ships alongside it rather than in the shared <head>.
    assert!(html.contains("/static/js/docs-nav-disclosure.js?v="));
}

#[test]
fn docs_sidebar_and_toc_navs_have_distinct_accessible_names() {
    // axe-core flagged `landmark-unique`: both inner <nav> elements were
    // unnamed and collided once both were visible (desktop widths).
    let registry = DocRegistry::from_sources([DocSource::new("quickstart", QUICKSTART_SOURCE)])
        .expect("valid docs source should parse");
    let page = registry.page("quickstart").expect("quickstart exists");
    let html = render_docs_page(&registry, page).into_string();

    assert!(html.contains(r#"<nav aria-label="Docs sections">"#));
    assert!(html.contains(r#"<nav aria-label="On this page">"#));
}

#[test]
fn markdown_raw_html_is_escaped_before_preescaped_page_rendering() {
    let registry = DocRegistry::from_sources([DocSource::new("raw-html", RAW_HTML_SOURCE)])
        .expect("valid docs source should parse");
    let page = registry.page("raw-html").expect("raw html page exists");

    assert!(!page.html().contains("<script>"));
    assert!(!page.html().contains("<em>HTML</em>"));
    assert!(
        page.html()
            .contains("&lt;script&gt;alert(&quot;xss&quot;)&lt;/script&gt;")
    );
    assert!(
        page.html()
            .contains("Inline &lt;em&gt;HTML&lt;/em&gt; should render as text.")
    );
}

#[test]
fn rendered_home_page_has_keyboard_bypass_and_named_main_region() {
    let registry = DocRegistry::from_sources([
        DocSource::new("quickstart", QUICKSTART_SOURCE),
        DocSource::new("routing", ROUTING_SOURCE),
    ])
    .expect("valid docs source should parse");
    let html = render_home_page(&registry).into_string();

    assert!(
        html.contains(r##"<a class="skip-link" href="#main-content">Skip to main content</a>"##)
    );
    assert!(html.contains(r#"<main id="main-content""#));
    assert!(html.contains(r#"tabindex="-1""#));
    assert!(html.contains(r#"aria-labelledby="page-title""#));
    assert!(html.contains(r#"<h1 id="page-title">Ship the app, not the plumbing.</h1>"#));
}

#[test]
fn rendered_docs_page_marks_current_location_and_labels_article() {
    let registry = DocRegistry::from_sources([
        DocSource::new("quickstart", QUICKSTART_SOURCE),
        DocSource::new("routing", ROUTING_SOURCE),
    ])
    .expect("valid docs source should parse");
    let page = registry.page("quickstart").expect("quickstart exists");
    let html = render_docs_page(&registry, page).into_string();

    assert!(
        html.contains(r##"<a class="skip-link" href="#main-content">Skip to main content</a>"##)
    );
    assert!(html.contains(r#"<main id="main-content""#));
    assert!(html.contains(r#"<article class="docs-article" aria-labelledby="page-title">"#));
    assert!(html.contains(r#"<h1 id="page-title">Quickstart</h1>"#));
    assert!(html.contains(r#"aria-current="page" href="/docs/quickstart""#));
    assert!(html.contains(r#"aria-label="Copy code to clipboard""#));
    assert!(html.contains(r#"aria-live="polite""#));
}

#[test]
fn rendered_docs_page_has_one_page_level_heading() {
    let registry = DocRegistry::from_sources([DocSource::new("quickstart", QUICKSTART_SOURCE)])
        .expect("valid docs source should parse");
    let page = registry.page("quickstart").expect("quickstart exists");
    let html = render_docs_page(&registry, page).into_string();

    assert_eq!(html.matches("<h1").count(), 1);
    assert!(html.contains(r#"<h1 id="page-title">Quickstart</h1>"#));
}

#[test]
fn rendered_docs_page_contains_search_specific_metadata() {
    let registry = DocRegistry::from_sources([
        DocSource::new("quickstart", QUICKSTART_SOURCE),
        DocSource::new("routing", ROUTING_SOURCE),
    ])
    .expect("valid docs source should parse");
    let page = registry.page("quickstart").expect("quickstart exists");
    let html = render_docs_page(&registry, page).into_string();

    assert!(html.contains("Quickstart | Autumn Rust Web Framework Docs"));
    assert!(
        html.contains(r#"<link rel="canonical" href="https://autumn-web.app/docs/quickstart">"#)
    );
    assert!(html.contains(r#"<meta property="og:type" content="article">"#));
    assert!(
        html.contains(
            r#"<meta property="og:url" content="https://autumn-web.app/docs/quickstart">"#
        )
    );
    assert!(html.contains(r#""@type":"TechArticle""#));
    assert!(html.contains(r#""headline":"Quickstart""#));
}

#[test]
fn rendered_home_page_links_into_core_docs_path() {
    let registry = DocRegistry::from_sources([
        DocSource::new("quickstart", QUICKSTART_SOURCE),
        DocSource::new("routing", ROUTING_SOURCE),
    ])
    .expect("valid docs source should parse");
    let html = render_home_page(&registry).into_string();

    assert!(html.contains("Ship the app, not the plumbing."));
    assert!(html.contains("href=\"/docs/quickstart\""));
    assert!(html.contains("href=\"/docs/routing\""));
    assert!(html.contains("use"));
    assert!(html.contains("autumn_web"));
    assert!(html.contains("prelude"));
}

#[test]
fn bundled_home_page_prioritizes_two_entry_paths_without_rendering_every_doc_card() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");
    let html = render_home_page(registry).into_string();

    assert!(html.contains(r#"<h1 id="page-title">Ship the app, not the plumbing.</h1>"#));
    assert!(
        html.contains(
            "Autumn gives Rust teams the batteries they expect from mature app frameworks"
        )
    );
    assert!(html.contains("Core workflows"));
    assert!(html.contains("Build, test, secure, and deploy"));
    assert!(!html.contains("The docs people actually reach for"));
    assert_eq!(html.matches("home-feature-card").count(), 2);
    assert!(html.contains(r#"href="/docs/getting-started""#));
    assert!(html.contains("Getting Started with Autumn"));
    assert!(html.contains(r#"href="/docs/coming-from-other-frameworks""#));
    assert!(html.contains("Coming From Other Frameworks"));
    assert_eq!(html.matches("home-secondary-link").count(), 6);
    assert!(
        !html.contains(r#"href="/docs/docs-smoke""#),
        "front page should not render every vendored guide as a card"
    );
}

#[test]
fn bundled_home_page_represents_harvest_release_and_docs() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");
    let html = render_home_page(registry).into_string();

    assert!(html.contains("Autumn Harvest 0.12.0"));
    assert!(html.contains("durable workflows"));
    assert!(html.contains(r#"href="/docs/autumn-harvest""#));
    assert!(html.contains(r#"href="https://github.com/autumn-foundation/autumn-harvest""#));
    assert!(html.contains(r#"href="https://crates.io/crates/autumn-harvest""#));
    assert!(html.contains(r#"href="https://docs.rs/autumn-harvest""#));
    // The home "Guide" button now leads into the on-site Harvest guide.
    assert!(html.contains(r#"href="/docs/harvest-project-skeleton""#));
}

#[test]
fn bundled_docs_sidebar_groups_guides_by_workflow() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");
    let page = registry
        .page("transactions")
        .expect("transactions guide should be bundled");
    let html = render_docs_page(registry, page).into_string();

    for label in [
        "Start here",
        "Harvest",
        "Request surface",
        "Content and community",
        "Data and auth",
        "Realtime and jobs",
        "Extending and shipping",
    ] {
        assert!(html.contains(&format!(r#"<p class="docs-nav-section-title">{label}</p>"#)));
    }

    assert!(html.contains(r#"aria-current="page" href="/docs/transactions""#));

    let sidebar = html
        .split_once(r#"<aside id="docs-navigation" class="docs-sidebar""#)
        .and_then(|(_, rest)| rest.split_once("</aside>"))
        .map(|(sidebar, _)| sidebar)
        .expect("docs sidebar should render");
    let start_position = sidebar.find("Start here").expect("start group label");
    let generators_position = sidebar
        .find(r#"href="/docs/generators""#)
        .expect("generators link");
    let harvest_label_position = sidebar
        .find(r#"<p class="docs-nav-section-title">Harvest</p>"#)
        .expect("Harvest group label");
    let harvest_intro_position = sidebar
        .find(r#"href="/docs/autumn-harvest""#)
        .expect("Harvest intro docs link");
    let harvest_chapter_position = sidebar
        .find(r#"href="/docs/harvest-project-skeleton""#)
        .expect("Harvest chapter link");
    let request_surface_position = sidebar
        .find("Request surface")
        .expect("request surface group label");
    // generators stays in "Start here"; the dedicated "Harvest" group follows,
    // anchored by the intro and then its chapters, ahead of "Request surface".
    assert!(
        start_position < generators_position
            && generators_position < harvest_label_position
            && harvest_label_position < harvest_intro_position
            && harvest_intro_position < harvest_chapter_position
            && harvest_chapter_position < request_surface_position,
        "the Harvest group should sit after Start here and before Request surface"
    );

    let deployment_position = sidebar
        .find(r#"href="/docs/deployment""#)
        .expect("deployment link");
    assert!(
        !sidebar[deployment_position + r#"href="/docs/deployment""#.len()..]
            .contains(r#"href="/docs/"#),
        "deployment should be the final docs navigation link"
    );
    assert!(!sidebar.contains(r#"href="/docs/docs-smoke""#));
}

#[test]
fn bundled_docs_pagination_follows_grouped_sidebar_order() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    let framework_page = registry
        .page("coming-from-other-frameworks")
        .expect("framework migration guide should be bundled");
    let framework_html = render_docs_page(registry, framework_page).into_string();
    assert!(framework_html.contains(
        r#"<a class="pagination-link next" href="/docs/generators"><span>Next</span><strong>Code Generators</strong></a>"#
    ));

    let generators_page = registry
        .page("generators")
        .expect("generators guide should be bundled");
    let generators_html = render_docs_page(registry, generators_page).into_string();
    assert!(generators_html.contains(
        r#"<a class="pagination-link previous" href="/docs/coming-from-other-frameworks"><span>Previous</span><strong>Coming From Other Frameworks</strong></a>"#
    ));

    let deployment_page = registry
        .page("deployment")
        .expect("deployment guide should be bundled");
    let deployment_html = render_docs_page(registry, deployment_page).into_string();
    assert!(deployment_html.contains(
        r#"<a class="pagination-link previous" href="/docs/sandboxed-plugins"><span>Previous</span><strong>Sandboxed Plugins</strong></a>"#
    ));
    assert!(
        !deployment_html.contains(r#"<a class="pagination-link next""#),
        "deployment should be the terminal docs page"
    );
}

#[test]
fn bundled_site_docs_use_vendored_autumn_guide_snapshot() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");
    let page = registry
        .page(GUIDE_START_SLUG)
        .expect("getting-started guide should be bundled");

    assert!(registry.pages().len() >= 20);
    assert_eq!(registry.pages()[0].slug, GUIDE_START_SLUG);
    assert_eq!(page.title, "Getting Started with Autumn");
    assert!(page.html().contains("autumn doctor"));
    assert!(page.html().contains("autumn_web::prelude"));
    let harvest = registry
        .page("autumn-harvest")
        .expect("Harvest release page should be bundled");
    assert_eq!(harvest.title, "Autumn Harvest");
    assert!(harvest.html().contains("autumn_harvest::prelude"));
    assert!(harvest.html().contains("HarvestPlugin"));
    // The intro now points into the on-site Harvest guide rather than upstream.
    assert!(
        harvest
            .html()
            .contains(r#"href="/docs/harvest-project-skeleton""#)
    );
    assert!(
        registry.page("docs-smoke").is_none(),
        "internal release smoke procedure should not ship as public docs"
    );
    assert!(
        registry.page("quickstart").is_none(),
        "old hand-written quickstart should not shadow the upstream guide snapshot"
    );
}

/// Upstream guides are authored for GitHub, so their in-page and cross-page
/// link fragments use GitHub's anchor convention (`#securedrole`, `#api_doc`) —
/// which is not what this site's renderer emits (`secured-role`, `api-doc`).
/// The sync tool rewrites those onto real heading IDs; this asserts none is
/// left dangling, so a reader who follows one actually lands on the heading.
///
/// The two fragments once allowlisted here as "broken upstream too"
/// (`mail-compliance` -> `mail.md#deferred-delivery`,
/// `authorization` -> `macro-transparency.md#authorize`) are fixed directly
/// in the vendored snapshot rather than tracked as known debt — see
/// `content/guide/mail-compliance.md` and `content/guide/authorization.md`.
/// If a future re-sync from upstream reintroduces either, this test (and the
/// corpus-wide `exported_site_has_no_dead_internal_links`) will catch it.
#[test]
fn vendored_link_fragments_resolve_to_real_heading_ids() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    let mut unresolved = Vec::new();
    for page in registry.pages() {
        // Code spans can contain literal markup (`<a href="#panel-id">` is prose
        // in the tabs guide, not a link), so scan only real anchors.
        let prose = strip_code_spans(page.html());
        for href in html_hrefs(&prose) {
            let Some((path, fragment)) = href.split_once('#') else {
                continue;
            };
            if fragment.is_empty() {
                continue;
            }
            let target_slug = if path.is_empty() {
                page.slug.as_str()
            } else {
                match path.strip_prefix("/docs/") {
                    Some(slug) if !slug.contains('/') => slug,
                    _ => continue,
                }
            };
            let Some(target) = registry.page(target_slug) else {
                continue;
            };
            if target.toc().iter().any(|item| item.id == fragment) {
                continue;
            }
            unresolved.push(format!("{} -> {href}", page.slug));
        }
    }

    assert!(
        unresolved.is_empty(),
        "vendored links point at heading IDs that do not exist: {unresolved:#?}"
    );
}

/// Guide slugs come from upstream file names, so an exact route under
/// `/docs/…` silently shadows any guide that later takes that slug — Axum
/// matches the literal path first and the guide becomes unreachable. Upstream
/// 0.7.0 added `search.md`, which is why the docs-search UI lives at `/search`.
#[test]
fn no_exact_route_shadows_a_bundled_guide_slug() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    for route in autumn_io::app_routes() {
        let Some(rest) = route.path.strip_prefix("/docs/") else {
            continue;
        };
        assert!(
            rest.starts_with('{'),
            "route `{}` is an exact path under /docs/ and would shadow a guide slug; \
             serve it outside the /docs/{{slug}} namespace",
            route.path
        );
    }

    // The specific collision that motivated this guard: the search guide is
    // reachable, and the search UI has moved off the guide namespace.
    assert!(registry.page("search").is_some());
    assert_eq!(autumn_io::DOCS_SEARCH_PATH, "/search");
}

#[test]
fn bundled_site_docs_include_the_autumn_070_and_harvest_060_guides() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    // Every guide vendored in the 0.7.0 sync, plus Harvest's new chapter 13.
    for slug in [
        "seo",
        "pdf-downloads",
        "rich-text",
        "commentable",
        "votable",
        "feeds",
        "notifications",
        "search",
        "openapi",
        "authentication",
        "route-auth-coverage",
        "aggregates",
        "counter-cache",
        "audit-logging",
        "retention-sweeps",
        "metrics",
        "server-timing",
        "failure-capsules",
        "console",
        "simulation-testing",
        "clustering",
        "upgrading",
        "edge",
        "fleet-deploys",
        "harvest-broker-connectors",
    ] {
        let page = registry
            .page(slug)
            .unwrap_or_else(|| panic!("{slug} guide should be bundled"));
        assert!(!page.title.is_empty(), "{slug} should carry a title");
        assert!(!page.html().is_empty(), "{slug} should render a body");
        assert!(
            is_grouped_docs_nav_slug(slug),
            "{slug} should be slotted into a docs sidebar group"
        );
    }

    // `observability/server-timing.md` is nested upstream; the site's guide
    // namespace is flat, so it is served at its file stem.
    assert_eq!(
        registry
            .page("server-timing")
            .expect("server-timing guide should be bundled")
            .title,
        "Server-Timing response header"
    );

    // The Harvest chapter keeps its cleaned nav title and resolves its sibling
    // cross-links to on-site routes.
    let broker_connectors = registry
        .page("harvest-broker-connectors")
        .expect("harvest broker-connectors chapter should be bundled");
    assert_eq!(broker_connectors.title, "Broker connectors (Kafka, SQS)");
    assert!(
        broker_connectors
            .html()
            .contains(r#"href="/docs/harvest-webhooks""#)
    );
}

#[test]
fn bundled_site_docs_include_the_autumn_090_guides() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    // Every guide new in the 0.9.0 sync. `overload-signals` is nested under
    // `observability/` upstream and is served at its file stem.
    for slug in [
        "aeo",
        "webmcp",
        "connection-poolers",
        "outbox",
        "data-capsules",
        "timeouts-and-budgets",
        "connection-limits",
        "overload-signals",
        "slo",
        "fault-injection",
        "cost",
        "cell-isolation",
        "sqlite-fleet",
        "kubernetes",
    ] {
        let page = registry
            .page(slug)
            .unwrap_or_else(|| panic!("{slug} guide should be bundled"));
        assert!(!page.title.is_empty(), "{slug} should carry a title");
        assert!(!page.html().is_empty(), "{slug} should render a body");
        assert!(
            is_grouped_docs_nav_slug(slug),
            "{slug} should be slotted into a docs sidebar group"
        );
    }

    // `observability/overload-signals.md` is flattened to its file stem, so
    // the sync rebases its relative links onto `docs/guide/`.
    let overload = registry
        .page("overload-signals")
        .expect("overload-signals guide should be bundled")
        .html();
    assert!(overload.contains(r#"href="/docs/metrics""#));
    assert!(overload.contains(
        r#"href="https://github.com/autumn-foundation/autumn/blob/trunk-dev/docs/migrations/0.9.0.md""#
    ));
}

#[test]
fn bundled_site_docs_include_the_autumn_0100_guides() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    // Every guide new in the 0.10.0 sync.
    for slug in [
        "route-groups",
        "table-ownership",
        "table-width",
        "keyboard",
        "widget-packs",
        "display-widgets",
        "accordion",
        "drawer",
        "popover-and-menu",
        "tooltip",
    ] {
        let page = registry
            .page(slug)
            .unwrap_or_else(|| panic!("{slug} guide should be bundled"));
        assert!(!page.title.is_empty(), "{slug} should carry a title");
        assert!(!page.html().is_empty(), "{slug} should render a body");
        assert!(
            !page.title.contains('#'),
            "{slug} should drop upstream issue numbers from its title"
        );
        assert!(
            is_grouped_docs_nav_slug(slug),
            "{slug} should be slotted into a docs sidebar group"
        );
    }
}

#[test]
fn bundled_site_docs_include_the_autumn_0110_and_0120_guides() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    // The guide new in the 0.11.0 sync, and the guides new in the 0.12.0 sync.
    for slug in [
        "database-boundaries",
        "devtools",
        "iroh",
        "schema-org",
        "ui-preview",
    ] {
        let page = registry
            .page(slug)
            .unwrap_or_else(|| panic!("{slug} guide should be bundled"));
        assert!(!page.title.is_empty(), "{slug} should carry a title");
        assert!(!page.html().is_empty(), "{slug} should render a body");
        assert!(
            !page.title.contains('#'),
            "{slug} should drop upstream issue numbers from its title"
        );
        assert!(
            is_grouped_docs_nav_slug(slug),
            "{slug} should be slotted into a docs sidebar group"
        );
    }
}

#[test]
fn bundled_site_docs_include_the_harvest_reference_docs() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    // Harvest's topic docs (`docs/*.md` upstream), vendored beside the
    // chapter sequence. Durable agents and durable routes were the first
    // ones readers looked for.
    for slug in [
        "harvest-durable-agents",
        "harvest-agent-mesh",
        "harvest-agent-cost-ledger",
        "harvest-mcp-tools",
        "harvest-remote-tasks",
        "harvest-sandbox-activities",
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
        "harvest-embedding",
        "harvest-sqlite-backend",
        "harvest-why-deterministic-replay",
        "harvest-workflow-determinism",
        "harvest-workflow-schema-contract",
        "harvest-verify",
        "harvest-replay-verify",
        "harvest-replay-drift-gate",
        "harvest-replay-debugger",
        "harvest-upgrade-check",
        "harvest-workflow-reset",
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
        "harvest-comparison",
        "harvest-migrating-from-temporal",
    ] {
        let page = registry
            .page(slug)
            .unwrap_or_else(|| panic!("{slug} reference doc should be bundled"));
        assert!(!page.title.is_empty(), "{slug} should carry a title");
        assert!(
            !page.title.contains("(issue"),
            "{slug} should drop the upstream issue number from its title"
        );
        assert!(!page.html().is_empty(), "{slug} should render a body");
        assert!(
            is_grouped_docs_nav_slug(slug),
            "{slug} should be slotted into a docs sidebar group"
        );
    }

    // A link between two reference docs, written as a reference-style
    // definition upstream, resolves to a site route.
    let drift_gate = registry
        .page("harvest-replay-drift-gate")
        .expect("replay drift gate should be bundled")
        .html();
    assert!(drift_gate.contains(r#"href="/docs/harvest-replay-verify""#));
    assert!(!drift_gate.contains(r#"href="./replay-verify.md""#));

    let agents = registry
        .page("harvest-durable-agents")
        .expect("durable agents should be bundled");
    assert_eq!(agents.title, "Durable agents: the agent adapter");
}

#[test]
fn bundled_site_docs_include_the_harvest_0110_and_0120_guides() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    // Reference docs new in Harvest 0.9.0, the operations pages that
    // Harvest 0.10.0 brought to the site, and the pages that Harvest 0.11.0
    // and 0.12.0 bring.
    for slug in [
        "harvest-sqlite-plugin",
        "harvest-cost-deferral",
        "harvest-process-roles",
        "harvest-run-default-overrides",
        "harvest-activity-default-overrides",
        "harvest-claim-slots",
        "harvest-claim-batch",
        "harvest-dag-and-retry-analyses",
        "harvest-agent-swarm",
        "harvest-debounce",
        "harvest-claim-lean",
    ] {
        let page = registry
            .page(slug)
            .unwrap_or_else(|| panic!("{slug} reference doc should be bundled"));
        assert!(!page.title.is_empty(), "{slug} should carry a title");
        assert!(
            is_grouped_docs_nav_slug(slug),
            "{slug} should be slotted into a docs sidebar group"
        );
        assert!(
            !page.title.contains('#'),
            "{slug} should drop upstream issue numbers from its title"
        );
        assert!(
            !page.description.contains("epic #") && !page.description.contains("issue #"),
            "{slug} should drop upstream issue numbers from its description"
        );
        assert!(!page.html().is_empty(), "{slug} should render a body");
    }

    // The Harvest overview describes the 0.12.0 release and links its
    // upgrade guides.
    let overview = registry
        .page("autumn-harvest")
        .expect("Harvest overview should be bundled");
    assert!(overview.description.contains("0.12.0"));
    let html = overview.html();
    assert!(html.contains("What&#x27;s New in 0.12.0") || html.contains("What's New in 0.12.0"));
    assert!(html.contains("docs/upgrading/0.12.0.md"));
    assert!(html.contains("docs/upgrading/autumn-web-0.12.md"));
    assert!(html.contains(r#"href="/docs/harvest-agent-swarm""#));
    assert!(html.contains(r#"href="/docs/harvest-debounce""#));
    assert!(html.contains(r#"href="/docs/harvest-claim-lean""#));
    assert!(html.contains(r#"href="/docs/harvest-claim-batch""#));
    assert!(html.contains(r#"href="/docs/harvest-dag-and-retry-analyses""#));
    assert!(html.contains(r#"href="/docs/harvest-sqlite-plugin""#));
    assert!(!html.contains("issue #"));
}

#[test]
fn bundled_site_docs_include_the_autumn_080_and_harvest_070_guides() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    // Every guide new in the 0.8.0 sync, the two held back from 0.7.0 until
    // the crates shipped their APIs, and Harvest 0.7.0's plain-Axum fork.
    for slug in [
        "ledgered-entities",
        "query-budgets",
        "platform-support",
        "extractors",
        "forms",
        "cors",
        "collaboration",
        "derivations",
        "cache-coherence",
        "money",
        "web-push",
        "billing",
        "wire-contracts",
        "agent-authority",
        "posture-gate",
        "supply-chain",
        "confidential-fields",
        "data-classification",
        "data-retention",
        "data-scrubbing",
        "cookie-consent",
        "capacity-contracts",
        "sla",
        "hot-upgrades",
        "architecture-graph",
        "constela",
        "plugin-assets",
        "sandboxed-plugins",
        "harvest-standalone-axum",
    ] {
        let page = registry
            .page(slug)
            .unwrap_or_else(|| panic!("{slug} guide should be bundled"));
        assert!(!page.title.is_empty(), "{slug} should carry a title");
        assert!(!page.html().is_empty(), "{slug} should render a body");
        assert!(
            is_grouped_docs_nav_slug(slug),
            "{slug} should be slotted into a docs sidebar group"
        );
    }

    // The Harvest fork drops its `Fork — ` label like the numbered chapters
    // drop theirs, and links back into the chapter sequence on-site.
    let standalone = registry
        .page("harvest-standalone-axum")
        .expect("harvest standalone-axum fork should be bundled");
    assert_eq!(standalone.title, "The first workflow on plain Axum");
    assert!(
        standalone
            .html()
            .contains(r#"href="/docs/harvest-first-workflow""#)
    );

    // Chapters 1 and 2 point readers at the fork, and those links stay on-site.
    for slug in ["harvest-project-skeleton", "harvest-first-workflow"] {
        assert!(
            registry
                .page(slug)
                .expect("harvest chapter should be bundled")
                .html()
                .contains(r#"href="/docs/harvest-standalone-axum""#),
            "{slug} should link the plain-Axum fork on-site"
        );
    }
}

/// Every bundled guide is claimed by a named sidebar group. A guide no group
/// claims still renders, but under the "Reference" catch-all at the bottom of
/// the sidebar — easy to miss when a sync adds a page to the registry and not
/// to `DOCS_NAV_GROUPS`.
#[test]
fn every_bundled_guide_is_slotted_into_a_named_sidebar_group() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");
    let ungrouped: Vec<&str> = registry
        .pages()
        .iter()
        .map(|page| page.slug.as_str())
        .filter(|slug| !is_grouped_docs_nav_slug(slug))
        .collect();

    assert!(
        ungrouped.is_empty(),
        "guides missing from DOCS_NAV_GROUPS: {ungrouped:?}"
    );
}

/// Whether a slug is reachable from the rendered docs sidebar, which only
/// renders pages that a `DOCS_NAV_GROUPS` entry claims (anything else falls
/// into the ungrouped "Reference" catch-all).
fn is_grouped_docs_nav_slug(slug: &str) -> bool {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");
    let page = registry
        .page("transactions")
        .expect("transactions guide should be bundled");
    let html = render_docs_page(registry, page).into_string();
    let sidebar = html
        .split_once(r#"<aside id="docs-navigation" class="docs-sidebar""#)
        .and_then(|(_, rest)| rest.split_once("</aside>"))
        .map(|(sidebar, _)| sidebar)
        .expect("docs sidebar should render");
    let reference = sidebar
        .find(r#"<p class="docs-nav-section-title">Reference</p>"#)
        .unwrap_or(sidebar.len());

    sidebar[..reference].contains(&format!(r#"href="/docs/{slug}""#))
}

#[test]
fn bundled_guide_rustdoc_fence_modifiers_render_as_rust() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");
    let all_docs_html = registry
        .pages()
        .iter()
        .map(|page| page.html())
        .collect::<Vec<_>>()
        .join("\n");

    assert!(all_docs_html.contains(r#"class="language-rust""#));
    assert!(all_docs_html.contains(r#"<span class="code-language">Rust</span>"#));
    assert!(!all_docs_html.contains("language-rust,ignore"));
    assert!(!all_docs_html.contains("language-rust,no_run"));
    assert!(!all_docs_html.contains("Rust,ignore"));
    assert!(!all_docs_html.contains("Rust,no Run"));
}

#[test]
fn vendored_guide_snapshot_and_sync_tool_do_not_commit_local_source_paths() {
    let guide_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("content/guide");
    let sync_tool =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin/sync_guide_docs.rs");
    let mut scanned = 0;

    for entry in std::fs::read_dir(&guide_dir).expect("vendored guide directory should exist") {
        let entry = entry.expect("guide entry should be readable");
        if entry.path().extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }

        let content =
            std::fs::read_to_string(entry.path()).expect("vendored guide file should be readable");
        assert!(
            !content.contains(r"C:\Users\markm"),
            "vendored guide content must not leak the local Autumn checkout path"
        );
        scanned += 1;
    }

    assert!(
        scanned >= 20,
        "expected the Autumn guide snapshot, not a token placeholder"
    );

    let sync_tool = std::fs::read_to_string(sync_tool).expect("sync tool should be committed");
    assert!(sync_tool.contains("AUTUMN_REPO_DIR"));
    assert!(
        !sync_tool.contains(r"C:\Users\markm"),
        "sync tooling should use env/CLI paths, not a machine-specific source path"
    );
}

#[test]
fn rendered_home_page_contains_search_social_and_site_schema_metadata() {
    let registry = DocRegistry::from_sources([
        DocSource::new("quickstart", QUICKSTART_SOURCE),
        DocSource::new("routing", ROUTING_SOURCE),
    ])
    .expect("valid docs source should parse");
    let html = render_home_page(&registry).into_string();

    assert!(html.contains("Autumn: Rust Web Framework for Server-Rendered Apps"));
    assert!(html.contains(r#"<link rel="canonical" href="https://autumn-web.app/">"#));
    assert!(html.contains(r#"<link rel="icon" href="/static/img/autumn-mark-68.png?v="#));
    assert!(html.contains(r#"<link rel="stylesheet" href="/static/css/site.css?v="#));
    assert!(html.contains(r#"<script src="/static/js/copy-code.js?v="#));
    assert!(html.contains(r#"<script src="/static/js/webmcp.js?v="#));
    assert!(html.contains(r#"src="/static/img/autumn-mark-68.png?v="#));
    assert!(html.contains("<span style=\"color:"));
    assert!(html.contains(r#"<span class="code-language">Rust</span>"#));
    assert!(html.contains(r#"srcset="/static/img/autumn-mark-68.png?v="#));
    assert!(html.contains(r#"/static/img/autumn-mark-136.png?v="#));
    assert!(html.contains(r#"<meta property="og:site_name" content="Autumn">"#));
    assert!(html.contains(
        r#"<meta property="og:image" content="https://autumn-web.app/static/img/autumn-social.png?v="#
    ));
    assert!(html.contains(
        r#"<meta name="twitter:image" content="https://autumn-web.app/static/img/autumn-social.png?v="#
    ));
    assert!(html.contains(r#"<meta name="twitter:card" content="summary">"#));
    assert!(html.contains(r#""@type":"WebSite""#));
    assert!(html.contains(r#""@type":"SoftwareSourceCode""#));
}

#[test]
fn rendered_site_chrome_cache_busts_mutable_static_assets() {
    let registry = DocRegistry::from_sources([DocSource::new("quickstart", QUICKSTART_SOURCE)])
        .expect("valid docs source should parse");
    let html = render_home_page(&registry).into_string();

    assert!(html.contains(r#"<link rel="stylesheet" href="/static/css/site.css?v="#));
    assert!(html.contains(r#"<script src="/static/js/copy-code.js?v="#));
    assert!(html.contains(r#"<link rel="icon" href="/static/img/autumn-mark-68.png?v="#));
    assert!(html.contains(r#"src="/static/img/autumn-mark-68.png?v="#));
    assert!(html.contains(r#"/static/img/autumn-mark-136.png?v="#));
    assert!(html.contains(
        r#"<meta property="og:image" content="https://autumn-web.app/static/img/autumn-social.png?v="#
    ));
    assert!(
        !html.contains(r#"<link rel="stylesheet" href="/static/css/site.css">"#),
        "CSS uses immutable cache headers, so HTML must version the asset URL"
    );
    assert!(
        !html.contains(r#"<script src="/static/js/copy-code.js" defer>"#),
        "JS uses immutable cache headers, so HTML must version the asset URL"
    );
    assert!(
        !html.contains(
            r#"<link rel="icon" href="/static/img/autumn-mark-68.png" type="image/png">"#
        ),
        "image URLs use immutable cache headers, so HTML must version them too"
    );
    assert!(
        !html.contains(r#"<meta property="og:image" content="https://autumn-web.app/static/img/autumn-social.png">"#),
        "social image URLs use immutable cache headers, so metadata must version them too"
    );
}

#[test]
fn rendered_site_chrome_links_to_autumn_sources_and_crate() {
    let registry = DocRegistry::from_sources([DocSource::new("quickstart", QUICKSTART_SOURCE)])
        .expect("valid docs source should parse");
    let html = render_home_page(&registry).into_string();

    assert!(html.contains(r#"href="https://github.com/autumn-foundation/autumn""#));
    assert!(html.contains(r#"href="https://crates.io/crates/autumn-web""#));
    assert!(html.contains(r#"href="https://github.com/autumn-foundation/autumn_io""#));
    assert!(html.contains(r#"href="/docs/autumn-harvest""#));
    assert!(html.contains(r#"href="https://github.com/autumn-foundation/autumn-harvest""#));
    assert!(html.contains(r#"href="https://crates.io/crates/autumn-harvest""#));
}

#[test]
fn bundled_guide_links_are_rewritten_for_site_routes_and_upstream_source() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    let deployment = registry
        .page("deployment")
        .expect("deployment guide should be bundled");
    assert!(
        deployment
            .html()
            .contains(r#"href="/docs/getting-started#configuration""#)
    );
    assert!(
        deployment
            .html()
            .contains(r#"href="/docs/signing-secrets""#)
    );
    assert!(!deployment.html().contains(r#"href="getting-started.md"#));
    assert!(!deployment.html().contains(r#"href="signing-secrets.md"#));

    let getting_started = registry
        .page("getting-started")
        .expect("getting started guide should be bundled");
    assert!(getting_started.html().contains(
        r#"href="https://github.com/autumn-foundation/autumn/tree/trunk-dev/examples/todo-app""#
    ));
    assert!(
        !getting_started
            .html()
            .contains(r#"href="../../examples/todo-app""#)
    );

    let custom_subsystems = registry
        .page("custom-subsystems")
        .expect("custom subsystems guide should be bundled");
    assert!(
        custom_subsystems
            .html()
            .contains(r#"href="/docs/extensibility""#)
    );
    assert!(custom_subsystems.html().contains(
        r#"href="https://github.com/autumn-foundation/autumn/blob/trunk-dev/crates/autumn-web/src/plugin.rs""#
    ));

    // A relative link to an upstream example directory resolves to a `tree/`
    // URL on the framework repo. (0.8.0 dropped the `custom_config_loader`
    // example this used to check, so the edge guide's example stands in.)
    let edge = registry.page("edge").expect("edge guide should be bundled");
    assert!(edge.html().contains(
        r#"href="https://github.com/autumn-foundation/autumn/tree/trunk-dev/examples/edge-greeting""#
    ));
    assert!(
        !edge
            .html()
            .contains(r#"href="../../examples/edge-greeting""#)
    );

    // The vendored Harvest chapters cross-link back into the autumn-harvest
    // repo. A link to a vendored reference doc becomes a site route; a link to
    // any other file resolves to an absolute upstream URL at sync time.
    let harvest_signals = registry
        .page("harvest-signals")
        .expect("harvest signals chapter should be bundled");
    assert!(
        harvest_signals
            .html()
            .contains(r#"href="/docs/harvest-idempotency#idempotent-signal-delivery""#)
    );
    assert!(harvest_signals.html().contains(
        r#"href="/docs/harvest-management-api#signal-delivery-post-workflows-id-signal-signal-name""#
    ));
    let harvest_telemetry = registry
        .page("harvest-telemetry")
        .expect("harvest telemetry reference should be bundled");
    assert!(harvest_telemetry.html().contains(
        r#"href="https://github.com/autumn-foundation/autumn-harvest/blob/trunk-dev/docs/adr/0009-decision-owner.md""#
    ));
    // A sibling-chapter link rendered as a bare site route.
    let harvest_first_workflow = registry
        .page("harvest-first-workflow")
        .expect("harvest first-workflow chapter should be bundled");
    assert!(
        harvest_first_workflow
            .html()
            .contains(r#"href="/docs/harvest-idempotency""#)
    );
    // The upstream guide index (`README.md`) resolves to the Harvest intro.
    let harvest_testing = registry
        .page("harvest-testing")
        .expect("harvest testing chapter should be bundled");
    assert!(
        harvest_testing
            .html()
            .contains(r#"href="/docs/autumn-harvest""#)
    );

    // Upstream `.md`/`.md#` links are only ever rendered as absolute upstream
    // source URLs — into the framework repo for framework guides, or the
    // autumn-harvest repo for the Harvest guide — never as repo-relative or
    // site-local Markdown paths.
    let upstream_markdown_prefixes = [
        "https://github.com/autumn-foundation/autumn/blob/trunk-dev/",
        "https://github.com/autumn-foundation/autumn-harvest/blob/trunk-dev/",
    ];
    for page in registry.pages() {
        for href in html_hrefs(page.html()) {
            assert!(
                !href.starts_with("../") && !href.starts_with("./"),
                "{} should not render repo-relative href {href}",
                page.slug
            );
            // A third-party page (`https://github.com/firecracker-microvm/…/jailer.md`)
            // is an external link, not a site-local Markdown path.
            let is_upstream_markdown = upstream_markdown_prefixes
                .iter()
                .any(|prefix| href.starts_with(prefix))
                || (href.contains("://")
                    && !href.starts_with("https://github.com/autumn-foundation/"));
            assert!(
                !href.ends_with(".md") || is_upstream_markdown,
                "{} should not render site-local Markdown href {href}",
                page.slug
            );
            assert!(
                !href.contains(".md#") || is_upstream_markdown,
                "{} should not render site-local Markdown anchor href {href}",
                page.slug
            );
        }
    }
}

#[test]
fn css_exposes_visible_focus_skip_link_and_reduced_motion_rules() {
    assert!(SITE_CSS.contains(".skip-link"));
    assert!(SITE_CSS.contains(":focus-visible"));
    assert!(SITE_CSS.contains("outline: 3px solid"));
    assert!(SITE_CSS.contains("@media (prefers-reduced-motion: reduce)"));
    assert!(SITE_CSS.contains("scroll-behavior: auto"));
}

#[test]
fn css_makes_code_samples_visually_distinct() {
    assert!(SITE_CSS.contains(".code-block::before"));
    assert!(SITE_CSS.contains(".code-block-header"));
    assert!(SITE_CSS.contains(".code-window-dot"));
    assert!(SITE_CSS.contains(".code-language"));
    assert!(SITE_CSS.contains("box-shadow: 0 18px 42px"));
    assert!(SITE_CSS.contains("background: linear-gradient"));
}

#[test]
fn css_supports_featured_home_cards_and_grouped_docs_nav() {
    assert!(SITE_CSS.contains(".home-harvest"));
    assert!(SITE_CSS.contains(".home-harvest-actions"));
    assert!(SITE_CSS.contains(".home-mcp"));
    assert!(SITE_CSS.contains(".home-mcp-example"));
    assert!(SITE_CSS.contains(".home-featured-grid"));
    assert!(SITE_CSS.contains(".home-feature-card"));
    assert!(SITE_CSS.contains(".home-secondary-grid"));
    assert!(SITE_CSS.contains(".docs-nav-section-title"));
}

#[test]
fn css_places_docs_article_before_large_navigation_on_mobile() {
    assert!(SITE_CSS.contains(".docs-mobile-nav-link"));
    assert!(SITE_CSS.contains(".docs-main {\n    order: 1;"));
    assert!(SITE_CSS.contains(".docs-sidebar {\n    order: 2;"));
    assert!(SITE_CSS.contains("border-top: 1px solid var(--line);"));
}

#[test]
fn css_collapses_docs_nav_disclosure_on_mobile_and_stays_open_on_desktop() {
    // Desktop keeps the current always-open, unmarked label look…
    assert!(SITE_CSS.contains(".docs-nav-summary {"));
    assert!(SITE_CSS.contains("list-style: none;"));
    assert!(SITE_CSS.contains("::-webkit-details-marker"));
    // …the focus outline rule already used for links/buttons also covers
    // the summary, since <summary> isn't matched by either selector.
    assert!(SITE_CSS.contains(".docs-nav-summary:focus-visible,"));
    // …while narrow viewports turn it into a visible, tappable toggle.
    assert!(SITE_CSS.contains(".docs-nav-disclosure[open] .docs-nav-summary::after"));
}

#[test]
fn docs_nav_disclosure_script_defaults_open_state_from_the_1080px_breakpoint() {
    assert!(DOCS_NAV_DISCLOSURE_JS.contains(".docs-nav-disclosure"));
    assert!(DOCS_NAV_DISCLOSURE_JS.contains("(max-width: 1080px)"));
    assert!(DOCS_NAV_DISCLOSURE_JS.contains("matchMedia"));
    // Pin the actual boolean direction (open when NOT narrow) rather than
    // just checking the words exist: a sign-flip regression here would
    // silently invert every default-open/closed state this issue is about.
    assert!(DOCS_NAV_DISCLOSURE_JS.contains("disclosure.open = !narrow;"));
    // Desktop must stay pixel-identical to today: the summary is taken out
    // of the tab order there (so keyboard users can't reach a toggle that
    // did nothing before), and a stray mouse click that closes it anyway is
    // reverted immediately.
    assert!(DOCS_NAV_DISCLOSURE_JS.contains("summary.tabIndex = narrow ? 0 : -1;"));
    assert!(DOCS_NAV_DISCLOSURE_JS.contains(
        "disclosure.addEventListener(\"toggle\", () => {\n    if (!narrowViewport.matches) {\n      disclosure.open = true;"
    ));
    // The in-article "Browse docs" jump link must still reveal the nav, on
    // first load and on repeat same-page clicks.
    assert!(DOCS_NAV_DISCLOSURE_JS.contains("docs-mobile-nav-link"));
    assert!(DOCS_NAV_DISCLOSURE_JS.contains("hashchange"));
}

#[test]
fn docs_nav_disclosure_breakpoint_matches_the_css_layout_switch() {
    // The JS default-open breakpoint and the CSS layout-reflow breakpoint
    // are two independently hardcoded 1080px literals; nothing else ties
    // them together, so pin both here rather than let them drift apart.
    assert!(SITE_CSS.contains("@media (max-width: 1080px) {"));
    assert!(DOCS_NAV_DISCLOSURE_JS.contains("\"(max-width: 1080px)\""));
}

#[test]
fn css_keeps_markdown_tables_inside_the_article_column() {
    assert!(SITE_CSS.contains(".article-body table"));
    assert!(SITE_CSS.contains("overflow-x: auto;"));
    assert!(SITE_CSS.contains("max-width: 100%;"));
    assert!(SITE_CSS.contains("white-space: nowrap;"));
}

#[test]
fn css_hides_sr_only_labels_visually_but_not_from_assistive_tech() {
    // `display: none` and `visibility: hidden` would also hide the label
    // from screen readers, so the rule must use the clip-based technique.
    assert!(SITE_CSS.contains(".sr-only {"));
    assert!(SITE_CSS.contains("clip: rect(0, 0, 0, 0);"));
}

#[test]
fn no_bundled_page_has_an_unlabeled_empty_table_header() {
    // axe: empty-table-header (issue #44). Guards the whole bundled corpus,
    // not just the pages it was originally seen on.
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");

    for page in registry.pages() {
        assert!(
            !page.html().contains("<th></th>"),
            "{} has an empty table header with no accessible name",
            page.slug
        );
    }
}

#[test]
fn copy_code_script_updates_accessible_status_text() {
    assert!(COPY_CODE_JS.contains("aria-label"));
    assert!(COPY_CODE_JS.contains("Copied code to clipboard"));
    assert!(COPY_CODE_JS.contains("Select code manually"));
}

#[test]
fn copy_code_script_resets_rapid_clicks_to_the_fixed_ready_label() {
    assert!(COPY_CODE_JS.contains(r#"READY_LABEL = "Copy""#));
    assert!(COPY_CODE_JS.contains("window.clearTimeout"));
    assert!(COPY_CODE_JS.contains("copyResetTimer"));
    assert!(
        !COPY_CODE_JS.contains("const previous = button.textContent"),
        "rapid clicks must not capture the transient Copied label as the restore target"
    );
}

#[tokio::test]
async fn autumn_routes_render_home_docs_redirect_and_missing_docs_page() {
    let app = TestApp::new().routes(autumn_io::app_routes()).build();

    app.get("/")
        .send()
        .await
        .assert_status(200)
        .assert_body_contains("Ship the app, not the plumbing.")
        .assert_body_contains("/static/css/site.css?v=");

    app.get("/docs")
        .send()
        .await
        .assert_status(307)
        .assert_header("location", "/docs/getting-started");

    app.get("/docs/getting-started")
        .send()
        .await
        .assert_status(200)
        .assert_body_contains("Getting Started with Autumn")
        .assert_body_contains("docs-sidebar")
        .assert_body_contains("data-copy-code");

    // The vendored Autumn Harvest 0.5 guide renders, is grouped under the
    // "Harvest" sidebar heading, and its cleaned chapter title (not the raw
    // "Chapter 1 — …" upstream heading) is what the page shows.
    app.get("/docs/harvest-project-skeleton")
        .send()
        .await
        .assert_status(200)
        .assert_body_contains("<h1 id=\"page-title\">Project skeleton</h1>")
        .assert_body_contains("Harvest")
        .assert_body_contains(r#"href="/docs/harvest-first-workflow""#);

    // A guide vendored from a nested upstream path (`observability/…`) is
    // served at its flat site slug, and Harvest's new chapter 13 closes the
    // chapter sequence.
    app.get("/docs/server-timing")
        .send()
        .await
        .assert_status(200)
        .assert_body_contains("Server-Timing response header");

    app.get("/docs/harvest-broker-connectors")
        .send()
        .await
        .assert_status(200)
        .assert_body_contains("<h1 id=\"page-title\">Broker connectors (Kafka, SQS)</h1>");

    // Harvest 0.7.0's plain-Axum fork and a guide new in Autumn 0.8.0 are
    // routed at their site slugs.
    app.get("/docs/harvest-standalone-axum")
        .send()
        .await
        .assert_status(200)
        .assert_body_contains("<h1 id=\"page-title\">The first workflow on plain Axum</h1>");

    app.get("/docs/ledgered-entities")
        .send()
        .await
        .assert_status(200)
        .assert_body_contains("Ledgered Entities");

    // The search guide is served at its own slug; the docs-search UI lives
    // outside the guide namespace and no longer shadows it.
    app.get("/docs/search")
        .send()
        .await
        .assert_status(200)
        .assert_body_contains("Search: keyword and vector")
        .assert_body_contains("autumn-search");

    app.get("/search")
        .send()
        .await
        .assert_status(200)
        .assert_body_contains("Search the guides")
        // render_docs_search_page shares docs_sidebar() with render_docs_page;
        // confirm the mobile nav disclosure renders there too.
        .assert_body_contains(r#"<details class="docs-nav-disclosure" open>"#);

    app.get("/docs/no-such-page")
        .send()
        .await
        .assert_status(404)
        .assert_body_contains("That docs page is not in the stack");
}

#[tokio::test]
async fn autumn_routes_compress_html_when_client_accepts_gzip() {
    let app = TestApp::new()
        .routes(autumn_io::app_routes())
        .layer(autumn_io::response_compression_layer())
        .build();

    app.get("/")
        .header("accept-encoding", "gzip")
        .send()
        .await
        .assert_status(200)
        .assert_header("content-encoding", "gzip");
}

#[tokio::test]
async fn autumn_routes_cache_static_assets_for_repeat_visits() {
    let app = TestApp::new()
        .routes(autumn_io::app_routes())
        .layer(autumn_io::response_compression_layer())
        .build();

    // The home page is a page, not an asset: it lives at a stable URL that
    // cannot carry a version query, so it is cached by the shared cache only
    // and browsers revalidate. It used to carry no policy at all, which meant
    // no CDN in front of the origin would hold it.
    let home = app.get("/").send().await;
    home.assert_status(200);
    assert_eq!(
        home.header("cache-control"),
        Some("public, max-age=0, s-maxage=3600, must-revalidate"),
    );

    // Versioned URLs change whenever the bytes do, so they cache permanently.
    for path in [
        "/static/css/site.css?v=test",
        "/static/js/copy-code.js?v=test",
        "/static/js/webmcp.js?v=test",
        "/static/img/autumn-social.png?v=test",
        "/static/img/autumn-mark-68.png?v=test",
    ] {
        app.get(path)
            .send()
            .await
            .assert_status(200)
            .assert_header("cache-control", "public, max-age=31536000, immutable");
    }

    // The framework serves its own assets under /static/ at stable, unversioned
    // URLs, and the pages linking them — the framework-rendered /_stories
    // gallery — cannot add a version query. Caching those immutably pinned a
    // returning visitor to the previous release's copy for a year across an
    // autumn-web upgrade, with no way to bust it.
    for path in [
        "/static/css/autumn-widgets.css",
        "/static/js/autumn-widgets.js",
        "/static/css/site.css",
    ] {
        app.get(path)
            .send()
            .await
            .assert_status(200)
            .assert_header("cache-control", "public, max-age=3600, must-revalidate");
    }
}

#[tokio::test]
async fn mcp_server_card_is_served_for_agent_discovery() {
    let app = TestApp::new().routes(autumn_io::app_routes()).build();

    let response = app.get("/.well-known/mcp/server-card.json").send().await;
    response
        .assert_status(200)
        .assert_header_contains("content-type", "application/json")
        .assert_header("access-control-allow-origin", "*")
        .assert_header("access-control-allow-methods", "GET")
        .assert_header("access-control-allow-headers", "Content-Type");
    let card: serde_json::Value = serde_json::from_str(&response.text()).expect("valid JSON");

    assert_eq!(card["transport"]["endpoint"], autumn_io::MCP_MOUNT_PATH);
    assert_eq!(card["endpoint"], "https://autumn-web.app/mcp");
    assert_eq!(card["authentication"]["required"], false);
    assert_eq!(card["authentication"]["schemes"], serde_json::json!([]));
    assert_eq!(card["version"], "1.0");
    assert_eq!(card["protocolVersion"], "2025-06-18");
    assert!(card["capabilities"]["tools"].is_object());
    // Tools-only server: no resources/prompts, and a dynamic tool catalog.
    assert!(card["capabilities"].get("resources").is_none());
    assert!(card["capabilities"].get("prompts").is_none());
    assert_eq!(card["tools"], serde_json::json!(["dynamic"]));
}

#[tokio::test]
async fn mcp_server_card_answers_cors_preflight() {
    let app = TestApp::new().routes(autumn_io::app_routes()).build();

    app.options("/.well-known/mcp/server-card.json")
        .send()
        .await
        .assert_status(204)
        .assert_header("access-control-allow-origin", "*")
        .assert_header("access-control-allow-methods", "GET")
        .assert_header("access-control-allow-headers", "Content-Type");
}

#[tokio::test]
async fn api_catalog_is_a_rfc_9727_linkset() {
    let app = TestApp::new().routes(autumn_io::app_routes()).build();

    let response = app.get("/.well-known/api-catalog").send().await;
    response.assert_status(200).assert_header(
        "content-type",
        "application/linkset+json; profile=\"https://www.rfc-editor.org/info/rfc9727\"",
    );
    response.assert_header("link", "</.well-known/api-catalog>; rel=\"api-catalog\"");
    let catalog: serde_json::Value = serde_json::from_str(&response.text()).expect("valid JSON");
    let entry = &catalog["linkset"][0];
    assert_eq!(entry["anchor"], "https://autumn-web.app/api/");
    assert_eq!(
        entry["service-desc"][0]["href"],
        "https://autumn-web.app/openapi.json"
    );
    assert_eq!(
        entry["service-doc"][0]["href"],
        "https://autumn-web.app/docs"
    );
    assert_eq!(entry["status"][0]["href"], "https://autumn-web.app/health");
}

#[tokio::test]
async fn openapi_spec_documents_only_the_cataloged_api() {
    // `service-desc` in the API catalog points here; the HTML pages and
    // discovery files are not part of that API and must stay out of it.
    let app = TestApp::new()
        .routes(autumn_io::app_routes())
        .openapi(autumn_web::openapi::OpenApiConfig::new(
            "Autumn docs API",
            "0.0.0",
        ))
        .build();

    let response = app.get("/openapi.json").send().await;
    response.assert_status(200);
    let spec: serde_json::Value = serde_json::from_str(&response.text()).expect("valid JSON");
    let paths: Vec<&String> = spec["paths"].as_object().expect("paths").keys().collect();
    assert!(!paths.is_empty(), "the docs API should be documented");
    for path in paths {
        assert!(path.starts_with("/api/"), "{path} is not part of the API");
    }
}

#[tokio::test]
async fn ard_manifest_is_served_with_cors_and_valid_entries() {
    let app = TestApp::new().routes(autumn_io::app_routes()).build();

    let alias = app.get("/.well-known/ai-catalog.json").send().await;
    alias.assert_status(200);
    let alias_body: serde_json::Value = alias.json();

    let response = app.get("/.well-known/ard.json").send().await;
    response.assert_status(200);
    assert_eq!(response.header("content-type"), Some("application/json"));
    assert_eq!(response.header("access-control-allow-origin"), Some("*"));

    let catalog: serde_json::Value = response.json();
    assert_eq!(catalog, alias_body);
    assert_eq!(
        catalog["entries"][0]["type"],
        "application/mcp-server-card+json"
    );
    let card = &catalog["entries"][0]["data"];
    for field in ["$schema", "name", "version", "description"] {
        assert!(card[field].is_string(), "server card missing {field}");
    }
    assert!(
        !catalog["specVersion"]
            .as_str()
            .unwrap_or_default()
            .is_empty()
    );
    assert!(catalog["host"]["displayName"].is_string());
    assert!(catalog["host"]["identifier"].is_string());

    let entries = catalog["entries"].as_array().expect("entries array");
    assert!(!entries.is_empty());
    for entry in entries {
        let id = entry["identifier"].as_str().expect("identifier");
        assert!(id.starts_with("urn:air:autumn-web.app:"), "{id}");
        assert_eq!(id.split(':').count(), 5, "{id}");
        assert!(entry["displayName"].is_string());
        assert!(entry["type"].is_string());
        assert_ne!(
            entry.get("url").is_some(),
            entry.get("data").is_some(),
            "{id} needs exactly one of url or data"
        );
        let queries = entry["representativeQueries"].as_array().expect("queries");
        assert!((2..=5).contains(&queries.len()), "{id}");
    }
}

#[tokio::test]
async fn web_bot_auth_directory_is_a_valid_ed25519_jwks() {
    let app = TestApp::new().routes(autumn_io::app_routes()).build();

    let response = app
        .get("/.well-known/http-message-signatures-directory")
        .send()
        .await;
    response.assert_status(200).assert_header(
        "content-type",
        "application/http-message-signatures-directory+json",
    );
    let jwks: serde_json::Value = serde_json::from_str(&response.text()).expect("JSON body");
    let keys = jwks["keys"].as_array().expect("keys array");
    assert!(!keys.is_empty());
    for key in keys {
        assert_eq!(key["kty"], "OKP");
        assert_eq!(key["crv"], "Ed25519");
        assert!(key["x"].as_str().is_some_and(|x| x.len() == 43));
        assert!(
            key.get("d").is_none(),
            "private key material must never be published"
        );
    }
}

#[tokio::test]
async fn autumn_routes_expose_crawl_discovery_files() {
    let app = TestApp::new().routes(autumn_io::app_routes()).build();

    let response = app.get("/robots.txt").send().await;
    let robots = response
        .assert_status(200)
        .assert_header_contains("content-type", "text/plain")
        .assert_body_contains("User-agent: *")
        .assert_body_contains("Content-Signal: ai-train=yes, search=yes, ai-input=yes")
        .assert_body_contains("Allow: /")
        // The JSON docs API serves the same guides as the HTML pages; indexing
        // it would compete with the pages that rank. `/mcp` stays crawlable so
        // robots-respecting agents can reach it.
        .assert_body_contains("Disallow: /api/")
        .assert_body_contains("Sitemap: https://autumn-web.app/sitemap.xml");
    assert!(
        !robots.text().contains("/mcp"),
        "/mcp must stay crawlable so robots-respecting agents can reach it"
    );

    let sitemap = app
        .get("/sitemap.xml")
        .send()
        .await
        .assert_status(200)
        .assert_header_contains("content-type", "application/xml")
        .assert_body_contains("<loc>https://autumn-web.app/</loc>")
        .assert_body_contains("<loc>https://autumn-web.app/docs/getting-started</loc>")
        .assert_body_contains("<loc>https://autumn-web.app/docs/autumn-harvest</loc>")
        .assert_body_contains("<loc>https://autumn-web.app/docs/harvest-project-skeleton</loc>")
        .assert_body_contains("<loc>https://autumn-web.app/docs/deployment</loc>")
        .assert_body_contains("<loc>https://autumn-web.app/docs/server-timing</loc>")
        .assert_body_contains("<loc>https://autumn-web.app/docs/fleet-deploys</loc>")
        .assert_body_contains("<loc>https://autumn-web.app/docs/harvest-broker-connectors</loc>")
        .assert_body_contains("<loc>https://autumn-web.app/docs/harvest-standalone-axum</loc>")
        .assert_body_contains("<loc>https://autumn-web.app/docs/query-budgets</loc>")
        .assert_body_contains("<loc>https://autumn-web.app/docs/sandboxed-plugins</loc>")
        .text();

    assert!(
        !sitemap.contains("<loc>https://autumn-web.app/docs</loc>"),
        "sitemap should not advertise the redirect-only docs index"
    );
}

#[tokio::test]
async fn agent_skills_index_lists_a_skill_whose_digest_matches_the_served_file() {
    let app = TestApp::new().routes(autumn_io::app_routes()).build();

    let index = app
        .get("/.well-known/agent-skills/index.json")
        .send()
        .await
        .assert_status(200)
        .assert_header_contains("content-type", "application/json")
        .assert_header("access-control-allow-origin", "*")
        .text();
    let index: serde_json::Value = serde_json::from_str(&index).expect("index is JSON");
    assert_eq!(
        index["$schema"],
        "https://schemas.agentskills.io/discovery/0.2.0/schema.json"
    );
    let skill = &index["skills"][0];
    assert_eq!(skill["name"], "autumn-docs");
    assert_eq!(skill["type"], "skill-md");
    assert!(!skill["description"].as_str().unwrap_or_default().is_empty());
    let url = skill["url"].as_str().expect("url");
    let path = url
        .strip_prefix("https://autumn-web.app")
        .expect("site url");

    let body = app
        .get(path)
        .send()
        .await
        .assert_status(200)
        .assert_header_contains("content-type", "text/markdown")
        .assert_header("access-control-allow-origin", "*")
        .text();
    let digest = autumn_io::seo::sha256_digest(&body);
    assert_eq!(skill["digest"], digest.as_str());
}

#[test]
fn export_site_writes_static_dist_tree_from_shared_renderers() {
    let workspace = unique_temp_dir("autumn-io-export");
    let dist = workspace.join("dist");
    let registry = autumn_io::site_docs().expect("bundled docs should load");

    let summary = export_site(registry, &ExportConfig::new(&dist)).expect("site should export");

    // Every guide, plus the home page and the plugin catalog.
    assert_eq!(summary.html_pages, registry.pages().len() + 2);
    assert!(summary.static_assets >= 4);
    // `/`, `/plugins`, `/robots.txt`, `/sitemap.xml`, the ARD manifest (two
    // paths), the Web Bot Auth directory, the agent-skills index and skill
    // file, and one per guide.
    assert_eq!(summary.routes, registry.pages().len() + 12);
    let plugins = std::fs::read_to_string(dist.join("plugins/index.html")).expect("plugins html");
    assert!(plugins.contains(r#"<link rel="canonical" href="https://autumn-web.app/plugins">"#));
    assert!(plugins.contains("autumn-plugin-motion"));
    assert!(
        dist.join(".well-known/http-message-signatures-directory")
            .is_file()
    );
    // The file has no extension, so the manifest must carry the required media
    // type for a static host to serve it correctly.
    let manifest = std::fs::read_to_string(dist.join("manifest.json")).expect("manifest");
    let manifest: serde_json::Value = serde_json::from_str(&manifest).expect("manifest JSON");
    assert_eq!(
        manifest["routes"]["/.well-known/http-message-signatures-directory"]["content_type"],
        "application/http-message-signatures-directory+json"
    );

    let home = std::fs::read_to_string(dist.join("index.html")).expect("home html");
    assert!(home.contains("Ship the app, not the plumbing."));
    assert!(home.contains(r#"<link rel="canonical" href="https://autumn-web.app/">"#));

    let getting_started =
        std::fs::read_to_string(dist.join("docs/getting-started/index.html")).expect("docs html");
    assert!(getting_started.contains(r#"<h1 id="page-title">Getting Started with Autumn</h1>"#));
    assert!(getting_started.contains(r#"aria-current="page" href="/docs/getting-started""#));
    assert!(
        getting_started.contains(
            r#"<link rel="canonical" href="https://autumn-web.app/docs/getting-started">"#
        )
    );

    let robots = std::fs::read_to_string(dist.join("robots.txt")).expect("robots file");
    assert!(robots.contains("Sitemap: https://autumn-web.app/sitemap.xml"));

    let sitemap = std::fs::read_to_string(dist.join("sitemap.xml")).expect("sitemap file");
    assert!(sitemap.contains("<loc>https://autumn-web.app/docs/getting-started</loc>"));

    let auth_md = std::fs::read_to_string(dist.join("auth.md")).expect("auth.md file");
    assert!(auth_md.starts_with("# auth.md"));
    assert!(
        dist.join(".well-known/oauth-protected-resource.json")
            .exists()
    );
    assert!(
        dist.join(".well-known/oauth-authorization-server.json")
            .exists()
    );

    assert!(dist.join("static/css/site.css").exists());
    assert!(dist.join("static/js/copy-code.js").exists());
    assert!(dist.join("static/js/webmcp.js").exists());
    assert!(dist.join("static/img/autumn-social.png").exists());
    assert!(dist.join("static/img/autumn-mark-68.png").exists());
    assert!(dist.join("static/img/autumn-mark-136.png").exists());

    // The motion plugin's bundle is served from memory, not from `static/`, so
    // the export has to write it out itself — at the content-hashed URL the
    // exported pages link, byte-for-byte what their SRI hash was computed over.
    for asset in MOTION_ASSETS.iter() {
        let exported = dist.join(asset.url().trim_start_matches('/'));
        let bytes = std::fs::read(&exported)
            .unwrap_or_else(|error| panic!("{} should be exported: {error}", asset.url()));
        assert_eq!(bytes, asset.bytes(), "{} bytes differ", asset.url());
        assert!(
            home.contains(asset.url()) || getting_started.contains(asset.url()),
            "{} is exported but no exported page links it",
            asset.url()
        );
    }

    let manifest = std::fs::read_to_string(dist.join("manifest.json")).expect("manifest");
    assert!(manifest.contains(r#""/docs/getting-started""#));
    assert!(manifest.contains(r#""docs/getting-started/index.html""#));

    std::fs::remove_dir_all(workspace).expect("cleanup export test");
}

#[test]
fn export_site_refuses_to_remove_source_like_output_dirs() {
    let workspace = unique_temp_dir("autumn-io-unsafe-export");
    let content_dir = workspace.join("content");
    let static_dir = workspace.join("static");
    std::fs::create_dir_all(&content_dir).expect("content dir");
    std::fs::create_dir_all(&static_dir).expect("static dir");
    std::fs::write(content_dir.join("keep.txt"), "do not delete").expect("content marker");
    std::fs::write(static_dir.join("site.css"), "body {}").expect("static asset");

    let registry = DocRegistry::from_sources([DocSource::new("quickstart", QUICKSTART_SOURCE)])
        .expect("valid docs source should parse");
    let result = export_site(
        &registry,
        &ExportConfig::new(&content_dir).with_static_dir(&static_dir),
    );
    let marker_preserved = content_dir.join("keep.txt").exists();

    std::fs::remove_dir_all(workspace).expect("cleanup unsafe export test");

    assert!(
        matches!(result, Err(ExportError::UnsafeOutputDir(ref path)) if path == &content_dir),
        "export should reject source-like output dirs before deleting them; got {result:?}"
    );
    assert!(
        marker_preserved,
        "unsafe export must not delete existing content"
    );
}

#[test]
fn export_site_refuses_output_dirs_inside_the_static_source_tree() {
    let workspace = unique_temp_dir("autumn-io-static-trap-export");
    let static_dir = workspace.join("static");
    let dist = static_dir.join("dist");
    std::fs::create_dir_all(&static_dir).expect("static dir");
    std::fs::write(static_dir.join("site.css"), "body {}").expect("static asset");

    let registry = DocRegistry::from_sources([DocSource::new("quickstart", QUICKSTART_SOURCE)])
        .expect("valid docs source should parse");
    let result = export_site(
        &registry,
        &ExportConfig::new(&dist).with_static_dir(&static_dir),
    );
    let source_asset_preserved = static_dir.join("site.css").exists();

    std::fs::remove_dir_all(workspace).expect("cleanup static trap export test");

    assert!(
        matches!(result, Err(ExportError::UnsafeOutputDir(ref path)) if path == &dist),
        "export should reject output dirs nested inside static source; got {result:?}"
    );
    assert!(
        source_asset_preserved,
        "unsafe export must not recurse through or delete static assets"
    );
}

#[test]
fn export_site_refuses_output_dirs_that_contain_the_static_source_tree() {
    let workspace = unique_temp_dir("autumn-io-static-contained-export");
    let dist = workspace.join("dist");
    let static_dir = dist.join("static");
    std::fs::create_dir_all(&static_dir).expect("static dir");
    std::fs::write(static_dir.join("site.css"), "body {}").expect("static asset");

    let registry = DocRegistry::from_sources([DocSource::new("quickstart", QUICKSTART_SOURCE)])
        .expect("valid docs source should parse");
    let result = export_site(
        &registry,
        &ExportConfig::new(&dist).with_static_dir(&static_dir),
    );
    let source_asset_preserved = static_dir.join("site.css").exists();

    std::fs::remove_dir_all(workspace).expect("cleanup contained static export test");

    assert!(
        matches!(result, Err(ExportError::UnsafeOutputDir(ref path)) if path == &dist),
        "export should reject output dirs that contain the static source; got {result:?}"
    );
    assert!(
        source_asset_preserved,
        "unsafe export must not delete static assets contained by the output dir"
    );
}

/// Corpus-wide link check: every `href` in the exported site must be an
/// external URL, a same-page fragment with a matching `id`, or an absolute
/// site path that actually exists in the export — otherwise it is a dead
/// link a reader can click into mid-task. Runs against the real bundled
/// guide corpus (not fixtures) so it catches drift in `content/guide` itself,
/// not just the rendering pipeline.
#[test]
fn exported_site_has_no_dead_internal_links() {
    let workspace = unique_temp_dir("autumn-io-link-check");
    let dist = workspace.join("dist");
    let registry = autumn_io::site_docs().expect("bundled docs should load");
    export_site(registry, &ExportConfig::new(&dist)).expect("site should export");

    let mut broken = Vec::new();
    for html_path in html_files_under(&dist) {
        let html = std::fs::read_to_string(&html_path).expect("exported html should be readable");
        // Inline code keeps HTML syntax shown as prose (e.g. `<a href="#panel-id">`
        // demonstrating generated markup) unescaped apart from `<`/`>`, so a raw
        // `href="` can appear in text that was never a real link.
        let content_only = strip_code_spans(&html);
        for href in html_hrefs(&content_only) {
            if let Some(problem) = dead_link_reason(&dist, &html, href) {
                broken.push(format!(
                    "{}: href=\"{href}\" ({problem})",
                    html_path
                        .strip_prefix(&dist)
                        .unwrap_or(&html_path)
                        .display()
                ));
            }
        }
    }

    std::fs::remove_dir_all(workspace).expect("cleanup link-check export");

    assert!(
        broken.is_empty(),
        "found dead links in the exported site:\n{}",
        broken.join("\n")
    );
}

fn html_files_under(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];

    while let Some(current) = stack.pop() {
        for entry in std::fs::read_dir(&current).expect("export dir should be readable") {
            let entry = entry.expect("export entry should be readable");
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("html") {
                files.push(path);
            }
        }
    }

    files
}

/// `None` when `href` resolves to something real; `Some(reason)` otherwise.
/// `own_html` is the page the link was found on, used to check same-page
/// fragments.
fn dead_link_reason(dist: &std::path::Path, own_html: &str, href: &str) -> Option<&'static str> {
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
    {
        return None;
    }

    if let Some(fragment) = href.strip_prefix('#') {
        return (!has_id(own_html, fragment)).then_some("same-page fragment has no matching id");
    }

    let Some(path) = href.strip_prefix('/') else {
        return Some(
            "href is neither an absolute site path, a same-page fragment, nor an external URL",
        );
    };

    let (path, fragment) = path
        .split_once('#')
        .map_or((path, None), |(p, f)| (p, Some(f)));
    // Cache-busting query strings (`?v=<hash>`) are not part of the file path.
    let path = path.split('?').next().unwrap_or(path);
    let target = if path.is_empty() {
        dist.join("index.html")
    } else if dist.join(path).is_dir() {
        dist.join(path).join("index.html")
    } else {
        dist.join(path)
    };

    match std::fs::read_to_string(&target) {
        Ok(target_html) => match fragment {
            Some(fragment) if !fragment.is_empty() && !has_id(&target_html, fragment) => {
                Some("target page has no matching id for the linked fragment")
            }
            _ => None,
        },
        Err(_) if target.exists() => None,
        Err(_) => Some("target path does not exist in the exported site"),
    }
}

fn has_id(html: &str, id: &str) -> bool {
    html.contains(&format!("id=\"{id}\""))
}

fn unique_temp_dir(prefix: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "{prefix}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock should be after unix epoch")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir should be created");
    dir
}

/// Drop the contents of `<code>` elements. Inline code keeps its quotes
/// unescaped, so markup quoted as prose would otherwise read as real markup.
fn strip_code_spans(html: &str) -> String {
    let mut output = String::with_capacity(html.len());
    let mut rest = html;

    while let Some(open) = rest.find("<code") {
        output.push_str(&rest[..open]);
        let after = &rest[open..];
        match after.find("</code>") {
            Some(close) => rest = &after[close + "</code>".len()..],
            None => return output,
        }
    }

    output.push_str(rest);
    output
}

fn html_hrefs(html: &str) -> impl Iterator<Item = &str> {
    html.split("href=\"")
        .skip(1)
        .filter_map(|segment| segment.split('"').next())
}

/// The MCP endpoint is only useful to someone who knows it exists, and the
/// people who would point an agent at it are reading the home page. The snippet
/// is generated from the mount path, so this also catches the two drifting.
#[test]
fn home_page_advertises_the_docs_mcp_endpoint() {
    let registry = autumn_io::site_docs().expect("bundled guide docs should load");
    let html = render_home_page(registry).into_string();
    let endpoint = format!("https://autumn-web.app{}", autumn_io::MCP_MOUNT_PATH);

    assert!(html.contains("Point your agent at these docs"));
    assert!(
        html.matches(&endpoint).count() >= 2,
        "the prose and the copyable snippet should both name {endpoint}"
    );
    // Code blocks are syntax-highlighted, so the command is split across
    // `<span>`s; compare against the text a visitor would actually copy.
    let code_text = html.replace("</span>", "");
    let code_text = code_text
        .split("<span")
        .map(|chunk| chunk.split_once('>').map_or(chunk, |(_, rest)| rest))
        .collect::<String>();
    assert!(code_text.contains("claude mcp add --transport http autumn-docs"));
    // Quotes survive as `&quot;` entities, so match the bare key name.
    assert!(code_text.contains("mcpServers"));
    assert!(
        html.contains(r#"href="/docs/mcp""#),
        "the band should link to the guide explaining the mechanism"
    );
}

/// Every `data-motion` value the site renders. The plugin's init script falls
/// back to `fade-up` for a name it does not know, so a typo here would ship as
/// a silently different animation rather than a failure.
const MOTION_KINDS: &[&str] = &[
    "fade-up",
    "fade-down",
    "fade-left",
    "fade-right",
    "fade",
    "scale",
    "zoom-in",
    "zoom-out",
    "slide-left",
    "slide-right",
    "slide-up",
    "slide-down",
    "rotate-in",
    "blur-in",
    "parallax",
    "scroll-progress",
];

fn motion_kinds_in(html: &str) -> Vec<&str> {
    html.split(r#"data-motion=""#)
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

#[test]
fn every_page_loads_the_motion_plugin_scripts_with_sri() {
    let registry = autumn_io::site_docs().expect("bundled docs should load");
    let page = registry
        .page(GUIDE_START_SLUG)
        .expect("getting started guide");

    for html in [
        render_home_page(registry).into_string(),
        render_docs_page(registry, page).into_string(),
    ] {
        for file in ["motion.min.js", "init.js"] {
            let url = MOTION_ASSETS.url(file);
            let integrity = MOTION_ASSETS.integrity(file).expect("bundled file");
            assert!(
                html.contains(&format!(r#"src="{url}""#)),
                "{file} script tag"
            );
            assert!(html.contains(integrity), "{file} carries its SRI hash");
        }

        // The site restyles `.motion-progress`, which only works while
        // site.css comes after the plugin stylesheet.
        let plugin_css = html
            .find(&MOTION_ASSETS.url("motion.css"))
            .expect("plugin stylesheet linked");
        let site_css = html.find("/static/css/site.css?v=").expect("site css");
        assert!(plugin_css < site_css, "plugin stylesheet must load first");
    }
}

#[test]
fn home_page_animates_its_hero_and_cards() {
    let registry = autumn_io::site_docs().expect("bundled docs should load");
    let html = render_home_page(registry).into_string();

    assert!(
        html.contains(r#"<div class="hero-copy" data-motion="fade-up" data-motion-stagger="90">"#)
    );
    assert!(html.contains(r#"data-motion="blur-in""#), "hero code block");
    assert!(
        html.contains(r#"data-motion-press="scale(0.96)""#),
        "hero CTAs"
    );
    assert!(
        html.contains(
            r#"class="home-secondary-grid" data-motion="fade-up" data-motion-stagger="60""#
        )
    );

    // Featured cards each carry their own entrance (so their hover and press
    // gestures are wired), offset so they still arrive one after another.
    assert_eq!(html.matches(r#"class="home-feature-card""#).count(), 2);
    assert!(
        html.contains(
            r#"data-motion="scale" data-motion-delay="0" data-motion-hover="scale(1.02)""#
        )
    );
    assert!(html.contains(
        r#"data-motion="scale" data-motion-delay="120" data-motion-hover="scale(1.02)""#
    ));

    // The reading-progress bar is for long guides, not the landing page.
    assert!(!html.contains("motion-progress"));

    for kind in motion_kinds_in(&html) {
        assert!(
            MOTION_KINDS.contains(&kind),
            "unknown motion preset {kind:?}"
        );
    }
}

#[test]
fn docs_pages_show_a_reading_progress_bar() {
    let registry = autumn_io::site_docs().expect("bundled docs should load");
    let page = registry
        .page(GUIDE_START_SLUG)
        .expect("getting started guide");
    let html = render_docs_page(registry, page).into_string();

    assert_eq!(html.matches(r#"data-motion="scroll-progress""#).count(), 1);
    assert!(html.contains(r#"class="motion-progress""#));
    assert!(
        SITE_CSS.contains(".motion-progress {"),
        "site.css repaints the progress bar in the site palette"
    );

    for kind in motion_kinds_in(&html) {
        assert!(
            MOTION_KINDS.contains(&kind),
            "unknown motion preset {kind:?}"
        );
    }
}

#[tokio::test]
async fn htmx_search_results_cascade_in() {
    let app = TestApp::new().routes(autumn_io::app_routes()).build();

    app.get("/search?q=testing")
        .header("hx-request", "true")
        .send()
        .await
        .assert_status(200)
        .assert_body_contains(
            r#"<ul class="docs-search-results-list" data-motion="fade-up" data-motion-stagger="35" data-motion-duration="0.35">"#,
        );
}

#[tokio::test]
async fn motion_plugin_assets_keep_the_frameworks_cache_policy() {
    let app = TestApp::new()
        .plugin(MotionPlugin::new())
        .routes(autumn_io::app_routes())
        .layer(autumn_io::response_compression_layer())
        .build();

    for asset in MOTION_ASSETS.iter() {
        // The content-hashed URL every page links changes whenever the bytes
        // do, so it must stay immutable — even though it carries no `?v=`,
        // which is what the site's own policy keys on.
        app.get(asset.url())
            .send()
            .await
            .assert_status(200)
            .assert_header("cache-control", "public, max-age=31536000, immutable");

        // The plain URL is stable across releases, so it always revalidates.
        app.get(asset.plain_url())
            .send()
            .await
            .assert_status(200)
            .assert_header("cache-control", "public, max-age=0, must-revalidate");
    }
}
