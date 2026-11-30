#!/usr/bin/env python3
"""Folio link check for content/guide.

Always checked:
  * guide-to-guide `x.md` links that point at no page;
  * `file:` links, which name a file on the author's machine. The renderer
    (src/docs.rs `rewrite_link_destination`) sends any relative link that
    contains a `/` to the upstream autumn repo on GitHub, so a `file:///c:/...`
    link renders as a GitHub 404 and shows the author's local path.

With `--upstream DIR` (a checkout of autumn-foundation/autumn at trunk-dev),
links the renderer sends upstream (`../adr/x.md`, `tutorial/x.md`, ...) are
also checked against that checkout, resolved from `docs/guide/` as the
renderer resolves them.

Usage: scripts/docs-link-check.py [--upstream DIR]
"""
import glob, os, re, sys

upstream = None
if len(sys.argv) == 3 and sys.argv[1] == '--upstream':
    upstream = sys.argv[2]
elif len(sys.argv) != 1:
    sys.exit(__doc__)

pages = {os.path.basename(f)[:-3] for f in glob.glob('content/guide/*.md')}
bad, total, up_total = [], 0, 0
for f in sorted(glob.glob('content/guide/*.md')):
    text = open(f).read()
    for m in re.finditer(r'\]\((?:\./)?([A-Za-z0-9_-]+)\.md(#[^)]*)?\)', text):
        total += 1
        if m.group(1) not in pages:
            bad.append(f"{f}: {m.group(0)}")
    for m in re.finditer(r'\]\((file:[^)\s]*)\)', text, re.I):
        line = text.count('\n', 0, m.start()) + 1
        bad.append(f"{f}:{line}: local file link {m.group(1)}")
    if upstream:
        for m in re.finditer(r'\]\(([^)\s]+)\)', text):
            dest = m.group(1)
            if re.match(r'[a-z][a-z0-9+.-]*:', dest, re.I) or dest[0] in '#/':
                continue
            path = dest.split('#')[0]
            rel = path[2:] if path.startswith('./') else path
            if '/' not in rel:
                continue
            up_total += 1
            if not os.path.exists(os.path.normpath(os.path.join(upstream, 'docs/guide', path))):
                line = text.count('\n', 0, m.start()) + 1
                bad.append(f"{f}:{line}: not in upstream {dest}")
summary = f"pages={len(pages)} links={total} broken={len(bad)}"
if upstream:
    summary += f" upstream_links={up_total}"
print(summary)
print("\n".join(bad))
sys.exit(1 if bad else 0)
