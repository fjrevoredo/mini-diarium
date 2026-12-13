# Exploration: SEO/GEO checkup after the Fenmark rebrand

- Status: v2, reviewed (2026-12-11; cross-model review by GPT-6.2 Sol, findings folded in)
- Question: Six weeks after the move from mini-diarium.com to fenmark.app, does search traffic flow
  to the new domain, which panel and site settings are still wrong, and does the earlier SEO/GEO
  path still apply?
- Started from: "do a full SEO/GEO checkup since we did the fenmark rebranding ... wrong
  configurations in the panel ... traffic is not fully flowing to the correct place ... integral
  status quo analysis ... compare both the old and new setup"

## Resume here

- Where we stopped: evidence collected from Google Search Console (both properties), Bing
  Webmaster Tools (both sites), live HTTP checks, the repo on `origin/master` (`3ca2e0f`) and the
  local rebrand plan. One cross-model review round is done (verdict "revise"; see "Review
  disposition"). Nothing was changed in any panel, in Cloudflare/Coolify or in the repo.
- Open decisions: D1 (old homepage: transition page or 301), D2 (keep a permanent "formerly Mini
  Diarium" mention), D3 (when to restart the monthly review cycle).
- Next step: the user answers D1. In parallel, do the P0 panel actions that need no decision
  (sitemaps, profile URLs, HTTP 301).

## Scope and assumptions

- Intent: find every action that makes search traffic and ranking signals move from
  mini-diarium.com to fenmark.app, and decide if `docs/seo/` (strategy, action plan, review cycle)
  still fits.
- In scope: Google Search Console and Bing Webmaster Tools for both domains, redirects and HTTP
  behavior, sitemaps, canonical and structured data, external profiles that link to the site,
  the open items in `docs/seo/action-plan.md`, the rebrand plan's SEO decisions.
  Out of scope: new content, keyword research for new posts, the Microsoft Store listing art,
  the Stage 2 identifier rename (TODO-0157).
- Criteria and limits: one maintainer, no budget; privacy-first site (no analytics). All checks
  were read-only.
- Assumptions:
  - Search Console shows fenmark.app performance data only from 2026-12-06. Google says data
    collection starts when *anyone* first adds the property (also before verification), so the
    maintainer's add date (2026-12-07) does not fully explain the 2026-12-06 boundary. Adding a
    property has no effect on Search visibility. — Treated as a **measurement limit**, not as a
    cause of the traffic drop. Google fenmark.app traffic from 2026-11-02 to 2026-12-05 is
    **unobserved**. — Check: open the report again in January; if November data appears,
    recompute the totals below.
  - The `http → https` 302 on fenmark.app comes from Coolify/Traefik, not from Cloudflare. — Not
    verified: needs access to the Cloudflare and Coolify settings (only the user has it). — Check:
    Cloudflare → SSL/TLS → Edge Certificates → "Always Use HTTPS" on the fenmark.app zone (that
    setting sends a 301).
  - Bing no longer offers the Site Move tool. — Partly verified: the tool is not in the current
    Bing menu (checked 2026-12-11), and a Microsoft forum reply says it was removed. No official
    Bing help page confirms it.

## Summary

The available data says traffic does **not** flow fully to fenmark.app yet. In a four-day
December snapshot the two domains together got about **3.5 Google clicks per day**, against about
**8.6 per day** in October, before the move. This is a provisional estimate (30 October days
against 4 December days; fenmark.app data before 2026-12-06 is unobserved). Deep links redirect
correctly. The checkup found these setup gaps; the data cannot say how much of the drop each one
causes: (1) the old homepage serves a 200 transition page instead of a 301, Google chose that page
as its own canonical, and the Change of Address tool cannot run; (2) **no sitemap is submitted**
for fenmark.app in Google or Bing; (3) the GitHub repo homepage, the Microsoft Store listing and
SourceForge still link to mini-diarium.com; (4) `http://fenmark.app` redirects with a 302, not a
301. In the old-domain data, about half of the October impressions came from the "diarium" name
collision with almost no clicks; no such queries appear in the four days of fenmark.app data. The
strategy in `docs/seo/STRATEGY.md` still holds. Until the priority old URLs are recrawled and
their new URLs are indexed, the priority is migration hygiene and entity consistency, not
discretionary rewrites of ranking pages.

## Findings

### 1. Traffic before and after the move (Google)

Old property `sc-domain:mini-diarium.com`, daily data read 2026-12-11:

| Window | Clicks | Impressions | Clicks/day | Impr/day | Note |
|---|---|---|---|---|---|
| 2026-10-03 – 11-01 (before) | 258 | 10.1K | 8.6 | 337 | "diarium" family ≈ 5K impr, ≈ 25 clicks (collision) |
| 2026-11-10 – 12-09 (after) | 104 | 1.6K | 3.5 | 53 | 58 of the 104 clicks are the query "mini diarium" |
| 2026-12-06 – 12-09 (after) | 8 | 162 | 2.0 | 41 | old domain still decays |

New property `sc-domain:fenmark.app` (data from 2026-12-06 only, see assumptions):

| Window | Clicks | Impressions | Avg. position |
|---|---|---|---|
| 2026-12-06 – 12-09 | 6 | 213 | 11.4 |

Combined for 2026-12-06 – 12-09: **14 clicks, 375 impressions → 3.5 clicks/day, 94 impr/day**.
Without the collision queries (bare `diarium` and its misspellings, not the brand query
`mini diarium`), October had about 7.8 clicks/day and about 170 impr/day. This gives a
**provisional** drop of about 55 % in clicks and 45 % in impressions. Limits of this estimate:
it compares 30 days with 4 days; the collision rule was applied only to October (the old-domain
December rows still contain a few `diarium` impressions); query-level filters leave out
anonymized queries; and the 104-click November–December row covers the old property only. A
matched comparison needs both properties over the same post-move dates with one written collision
rule (see "Next steps").

Rankings did not move with the pages yet (same page, old position in Sep–Dec on mini-diarium.com
vs. 2026-12-06 – 12-09 on fenmark.app):

| Page | Old pos. (old domain) | New pos. (fenmark.app) |
|---|---|---|
| `/` | 6.5 | 3.4 |
| `/encrypted-journal/` | 5.3 | 13.5 |
| `/blog/secure-journal-app/` | 7.4 | 16.5 |
| `/blog/private-journal-app-how-to-choose/` | 8.3 | 40.4 |
| `/blog/password-protected-journal-app/` | 6.7 | 7.4 |

This table is an **early observation**, not a ranking comparison: the old averages span
September–December (they include the move), the new averages span four days, and the query,
device and country mix can differ. Compare matched page/query groups with impression counts in
the January review.

Daily impressions on the old domain fell from about 300–370 per day (September–October) to about
150–250 in the first week of November, and to about 30–50 per day in December (whole 3-month
daily series, not only the four-day row).

### 2. Traffic before and after the move (Bing)

- Old site `mini-diarium.com`: about 30 impr/day and 1–2 clicks/day before the move; about
  10–15 impr/day in December. Top query is still "diarium" (1.0K impr, 0.59 % CTR), then
  "mini diarium" (363 impr, 98 clicks).
- New site `fenmark.app`: added recently; Search Performance says "Please check back in 48 hours".
  **No sitemap submitted** (0 known sitemaps).
- The Site Move tool is not in the current Bing menu (Configuration has only Crawl Control and
  Block URLs). Bing's advice is 301 redirects plus a sitemap on the new site.

### 3. Search Console configuration

| Item | mini-diarium.com | fenmark.app |
|---|---|---|
| Property type, owner | Domain property, verified | Domain property, verified, added **2026-12-07** |
| Sitemap submitted | `https://mini-diarium.com/sitemap.xml` (301s to the new sitemap; read 2026-12-08, 40 URLs) | **None** |
| Indexed pages | 4 (`/`, `/blog/local-first-journaling-and-ownership/`, `/docs/statistics/`, `/donate/`) | 42 |
| Not indexed | 50: 36 "Page with redirect", 8 crawled-not-indexed, 3 alternate-canonical, 3 404 | 24: 12 alternate-canonical (the `.md` mirrors, correct), 9 "Page with redirect" (http/www variants, correct), 2 crawled-not-indexed (`feed.xml`, `llms-full.txt`), 1 404 |
| Change of Address | **Not filed**. The tool needs a 301 on the old homepage | n/a |
| Crawl stats | n/a | 66 crawl requests in 90 days (low) |

URL inspection of `https://mini-diarium.com/` (last crawl 2026-12-03): user-declared canonical
`https://fenmark.app/`, **Google-selected canonical: the inspected URL itself**. So Google does not
follow the cross-domain canonical. A likely reason is that the transition page has different
content from the new homepage, but the inspection result does not state the reason. The old
homepage carried 13.4K of the old property's 20.4K impressions in the last 3 months.

The rebrand decision log recorded this cost when the transition page was chosen: "Search Console
Change of Address needs a homepage 301, so it is not available while the page is up" (DEC-001,
2026-11-01, local plan file).

### 4. Redirects and HTTP behavior (curl, 2026-12-11)

| Request | Result | Verdict |
|---|---|---|
| `https://mini-diarium.com/` | 200, transition page | Blocks Change of Address; not consolidated (finding 3) |
| `https://www.mini-diarium.com/` | 200, same transition page | Duplicate of the line above |
| `https://mini-diarium.com/<any path>` | 301 → same path on `https://fenmark.app` | Correct |
| `http://mini-diarium.com/encrypted-journal/` | 301 → https old → 301 → fenmark.app | Two hops; acceptable |
| `http://fenmark.app/` | **302** → `https://fenmark.app/` | Should be 301 |
| `http://www.fenmark.app/` | **302** → `https://www.fenmark.app/` → 301 → apex | 302 plus a chain |
| `https://www.fenmark.app/` | 301 → apex | Correct |
| `https://fenmark.app/nonexistent-xyz/` | **200** (homepage via `try_files ... /index.html`) | Soft 404 (existing, now on the new domain) |
| `https://fenmark.app/legacy-domain/` | 404 | Correct |
| IndexNow key file | 200 on fenmark.app | Correct |

Both domains go through Cloudflare (`Server: cloudflare`).

### 5. On-site defects that the crawl data shows

- **Broken relative links in the docs.** `website/docs-src/02-navigating.md` lines 14, 16, 34 and
  44 link to `writing-entries#…` and `preferences` without a leading `/docs/`. From
  `/docs/navigating/` they resolve to `/docs/navigating/writing-entries` and
  `/docs/navigating/preferences`, which the soft-404 fallback serves as the homepage with HTTP 200.
  Google crawled both URLs (2026-12-03).
- **Cloudflare Email Obfuscation** rewrites `mailto:` links into `/cdn-cgi/l/email-protection`
  (2 hits on `/privacy/`, 1 on `/`). Google lists that URL as a 404 on both domains. Harmless
  noise in the reports; leave the feature on unless visitors have a contact problem.
- **Entity markup is present.** The homepage JSON-LD has `alternateName: "Mini Diarium"` and
  `sameAs` links: Microsoft Store on `SoftwareApplication` (`website/index.html:131`), GitHub and
  `x.com/MiniDiarium` on `Organization` (`:141`). Optional later: add Flathub to the application
  `sameAs`, and decide about the X handle that still carries the old name (rebrand plan follow-up).
- **`llms.txt` describes current articles with the old name in the present tense** (for example
  "Mini Diarium encrypts the whole journal ..." for `/blog/password-protected-journal-app/`,
  `website/llms.txt:43` onward). These lines come from the generator maps, not from the post
  bodies, so a fix does not rewrite historical posts (rebrand plan rule 3). Note: Google says it
  does not use `llms.txt` for Search or its AI features; the file matters for other AI tools only.
- Correct on the new site: canonical, `og:url`, hreflang `x-default`, `robots` meta,
  `softwareVersion` 0.9.0 = `tauri.conf.json`, `robots.txt`, sitemap (40 URLs, all fenmark.app),
  `llms.txt`.

### 6. External profiles and links

| Profile | State (2026-12-11) | Action |
|---|---|---|
| GitHub repo `fjrevoredo/mini-diarium` | Homepage field = `https://mini-diarium.com/` | Change to `https://fenmark.app/` |
| Microsoft Store listing | Title "Fenmark", but 4 links to mini-diarium.com | Update website/privacy URLs in Partner Center |
| SourceForge | Title "Mini-Diarium", website link mini-diarium.com | Rebrand Task 5.4 (still open) |
| Flathub | Title "Fenmark", links fenmark.app | Done |
| AlternativeTo, Product Hunt, LinuxLinks, Linux Mint community | Old name in search results; pages behind bot protection | Check by hand and request a name/URL change |
| In-app `public/notifications.json` | 3 links to mini-diarium.com (lines 99, 131, 241) | Low priority: they redirect; update when the file changes next |

Every link to the old **homepage** lands on the 200 transition page, so until D1 is decided these
links do not pass to fenmark.app by redirect.

### 7. State of the earlier SEO work (`docs/seo/`)

- The last review cycle ran on 2026-08-22. No cycle ran in September, October or November, so
  there is no measured pre-move baseline after August. The October numbers in this doc fill that
  gap.
- `action-plan.md` items #16 (image width/height) and #17 (static-page `updated` dates) are done
  on master (`website/docs/getting-started/index.html` has `width`/`height`;
  `scripts/generate-website-blog.mjs:124-151` has `updated:` constants) but their boxes are still
  open.
- Items #12, #14 and #15 cannot be read during the move: position and CTR changes now come from
  the migration, not from content.
- The `diarium` collision problem (#10): no collision queries appear in the available
  fenmark.app rows (four days). Bing still shows them on the old site. #10 already excludes the
  cluster from CTR tracking; keep that rule.
- `docs/seo/` (README, STRATEGY, action plan, product-marketing context) still uses the name
  "Mini Diarium" and URLs on mini-diarium.com in its verify commands.
- `STRATEGY.md`'s thesis (topical depth, measurement as hypotheses, GEO passes on ranking pages,
  entity/brand consistency) still holds. What changed: entity/brand consistency is now the top
  item, and every metric needs a new baseline after the move settles.

## Options compared

D1, the old homepage:

| Option | How it works | Pros | Cons |
|---|---|---|---|
| A. Keep the transition page (now) | `/` on the old host serves 200, rest 301 | Visitors read the explanation | No Change of Address; Google keeps the old homepage indexed; homepage signals do not move; GitHub/Store/SourceForge homepage links stop at it |
| B. 301 the old homepage to `https://fenmark.app/` | Remove the `location = /` block; the whole old host 301s | Change of Address becomes available; Google consolidates the homepage; standard migration practice | Visitors from the old URL see the new homepage without the explanation (the site-wide rename banner and the announcement post still explain it) |
| C. 301 the old homepage to `/blog/mini-diarium-is-now-fenmark/` | Homepage → announcement post | Explanation kept | Google's Change of Address check wants homepage → homepage; the post would absorb homepage signals; not recommended |

## Risks and unknowns

- Normal domain moves lose traffic for weeks to months. Some of the drop is expected and will
  recover without action. — Check: compare again in mid-January and in February.
- TODO-0156 plans to remove the website rename banner 4–8 weeks after 2026-11-02 (that is now).
  If option B is chosen, the banner is the only explanation for visitors who come from the old
  URL. — Keep the banner until D1 is done and a few weeks after.
- Google's answer for how long a cross-domain canonical stays ignored is unknown. — Not
  testable in a read-only check.
- GEO (ChatGPT, Perplexity, AI Overviews) knowledge of the name "Fenmark" was not checked. — The
  manual GEO spot-check (action-plan #14) is still open; run it with both names in the next cycle.

## Recommended direction

Sequence the work, do not freeze it on a calendar (Google recommends sequencing large changes,
but gives no fixed freeze period or recovery promise). Fix the configuration now (P0) and fix
broken links and false 200 responses now (P1), because they are defects, not experiments. Defer
only **discretionary** rewrites of titles, metas and content of ranking pages until the priority
old URLs are recrawled and their new URLs are indexed, so that the January review can read the
migration cleanly. Choose option B for D1: it follows Google's homepage-to-homepage guidance,
unlocks the Change of Address tool, and the rename banner plus the announcement post already
explain the new name.
Keep a permanent, small "formerly Mini Diarium" mention on fenmark.app (D2), because the old name
still gets real searches (Google: 126 impr/58 clicks in 30 days; Bing: 363 impr/98 clicks).

## Decisions

| ID | Question | Recommended | User answer (date) |
|---|---|---|---|
| D1 | Old homepage: keep the transition page or 301 it to fenmark.app? | B: 301 to `https://fenmark.app/`, test all old entry points, then file Change of Address for the apex and for `www` | |
| D2 | Keep a permanent "formerly Mini Diarium" mention (footer or About section, plus `alternateName`) when TODO-0156 removes the banner? | Yes; change TODO-0156 scope for the website | |
| D3 | When to restart the monthly review cycle? | Mid-January 2027 (first post-move read, both properties), new baseline in March 2027 | |

## Next steps

P0, panel and hosting (user actions, no decision needed):

- [ ] Google, fenmark.app property: submit `https://fenmark.app/sitemap.xml` (a discovery aid).
- [ ] Bing, fenmark.app: submit the same sitemap; then run the IndexNow workflow once. IndexNow
      submits new-host URLs only. Optional: submit the top old URLs through Bing's URL Submission
      tool so Bing sees their redirects sooner.
- [ ] Make `http://fenmark.app` and `http://www.fenmark.app` answer with a **single** 301 to the
      final `https://fenmark.app/...` URL where practical (a Cloudflare redirect rule, or the
      Coolify/Traefik redirect set to permanent). "Always Use HTTPS" alone fixes the status but
      leaves a second hop for `www`.
- [ ] GitHub repo homepage → `https://fenmark.app/`.
- [ ] Microsoft Store (Partner Center): website and privacy URLs → fenmark.app.
- [ ] SourceForge title, description and website URL (rebrand Task 5.4).
- [ ] AlternativeTo, Product Hunt, LinuxLinks: request the name and URL update.

P0, D1 = B cutover (in this order; the redirect change is a repo change but it is a P0 step):

1. [ ] Remove the `location = /` block for the old host in `website/nginx.conf`. Update
       `scripts/release-verify.mjs:71`, `docs/releasing/RELEASING.md:223`, `website/CLAUDE.md:384`
       and `:440`. Decide whether `website/legacy-domain/` stays. Deploy.
2. [ ] Check Cloudflare rule order and Coolify routing for all four old hosts. Keep DNS and TLS
       of mini-diarium.com working.
3. [ ] Test all four old entry points (`http`/`https` × apex/`www`): each must 301 to the same
       path on `https://fenmark.app/`. Also test a few deep links and a URL with a query string
       (the query string must stay).
4. [ ] Confirm the same Google account owns both Domain properties, and keep the DNS
       verification records.
5. [ ] File Change of Address from the old property for the **apex** host, and file it **again
       for `www.mini-diarium.com`**: Google says an apex request does not include `www`, also in
       a Domain property. Each request covers both protocols of its host.
6. [ ] Keep the redirects for at least a year, ideally always (TODO-0156 already says one year).
       The 180-day Change of Address window is a separate clock.

P1, repo changes (separate tasks, can start now):

- [ ] Fix the relative links in `website/docs-src/02-navigating.md` (lines 14, 16, 34, 44).
- [ ] Serve a real 404 for unknown paths (soft-404 TODO from the rebrand plan).
- [ ] Rewrite the present-tense old-name summaries in `llms.txt` (generator maps only; the
      post bodies stay as they are).
- [ ] D2: change TODO-0156 so the website keeps a permanent "formerly Mini Diarium" mention.
- [ ] Optional: add Flathub to the `SoftwareApplication` `sameAs`.

P2, process:

- [ ] `docs/seo/`: rename to Fenmark, change verify commands to fenmark.app, mark #16/#17 as
      implemented with their outcome checks still pending, keep #10's exclusion rule, park
      #12/#15 until the priority old URLs are recrawled.
- [ ] `seo-performance-review` skill: during the migration, export **both** properties over the
      same dates, with one written collision rule (bare `diarium` and misspellings, not
      `mini diarium`), and report raw totals next to the filtered numbers.
- [ ] D3: first post-move cycle in mid-January 2027; run the manual GEO check (#14) there with
      both names, labeled as a snapshot. New baseline in March 2027.

## Review disposition

Round 1: GPT-6.2 Sol (Codex), read-only, 2026-12-11. Verdict: **revise**. Panel numbers were
checked for internal consistency only (the reviewer has no panel access).

| ID | Severity | Finding | Decision | Change |
|---|---|---|---|---|
| R1 | High | D1 filing misses `www`; redirect deployment sits in P1 while filing sits in P0 | Accept | New ordered "D1 = B cutover" block in P0: deploy, check edge, test four entry points and query strings, confirm ownership, file apex **and** `www`, keep redirects |
| R2 | High | The 55 %/45 % drop is a 30-day vs 4-day snapshot; collision rule applied to one side only | Accept | Labeled provisional; limits listed in Finding 1; matched two-property export added to P2 |
| R3 | Medium | Late property add and different content are stated as causes, not observations | Accept | Assumption rewritten as a measurement limit; summary no longer quantifies causes; canonical reason marked "likely" |
| R4 | Medium | Ranking table and "collision solved" outrun four days of data | Accept | Table marked early observation; #10 wording changed to "not observed" |
| R5 | Medium | `sameAs` already exists; `llms.txt` uses the old name in the present tense | Accept (verified at `website/index.html:131`, `:141`, `website/llms.txt:43`) | `sameAs` finding and task removed; `llms.txt` finding and task added; Flathub `sameAs` optional |
| R6 | Medium | A fixed 2–3 month freeze delays defect fixes | Accept | Direction changed to sequencing: fix defects now, defer only discretionary rewrites until recrawl |
| R7 | Low | Single-hop permanent redirect; leave Email Obfuscation on | Accept | P0 item asks for one 301 to the final URL; obfuscation item removed |
| R8 | Low | Bing IndexNow does not cover old-host redirects; profile strength unranked | Accept | Optional Bing URL Submission of old URLs added; "strongest links" wording removed |

No High finding is open after this round.

## Sources

- Google Search Console, `sc-domain:mini-diarium.com`: Performance (3 months, daily; queries
  2026-10-03 – 11-01 and 2026-11-10 – 12-09), Page indexing, URL inspection of `/`, Sitemaps,
  Change of address, Messages (checked 2026-12-11, data to 2026-12-09)
- Google Search Console, `sc-domain:fenmark.app`: Performance, Page indexing, Sitemaps, Settings
  (checked 2026-12-11)
- Bing Webmaster Tools, `mini-diarium.com` Search Performance (3 months) and `fenmark.app` Search
  Performance and Sitemaps (checked 2026-12-11)
- `curl` status and header checks of both domains (2026-12-11)
- `website/nginx.conf`, `website/legacy-domain/index.html`, `website/sitemap.xml`,
  `website/docs-src/02-navigating.md`, `scripts/release-verify.mjs`, `public/notifications.json`
  on `origin/master` `3ca2e0f` (2026-12-11)
- `docs/seo/README.md`, `docs/seo/STRATEGY.md`, `docs/seo/action-plan.md` (2026-12-11)
- Local rebrand plan and decision log (`docs/plans/2026-09-20-mini-diarium-display-name-rebrand-plan.md`,
  `-decisions.md`, DEC-001), not in git (2026-12-11)
- `gh repo view fjrevoredo/mini-diarium` (homepage field), SourceForge, Flathub and Microsoft Store
  pages via `curl` (2026-12-11)
- Google, Change of Address tool: https://support.google.com/webmasters/answer/9370220 (checked
  2026-12-11)
- Google, site moves with URL changes:
  https://developers.google.com/search/docs/crawling-indexing/site-move-with-url-changes (checked
  2026-12-11)
- Google, adding a property (data collection starts at first add):
  https://support.google.com/webmasters/answer/34592 (via review, 2026-12-11)
- Google, canonicalization: https://developers.google.com/search/docs/crawling-indexing/canonicalization
  (via review, 2026-12-11)
- Google, AI features and `llms.txt`: https://developers.google.com/search/docs/fundamentals/ai-optimization-guide
  (via review, 2026-12-11)
- Bing, URL Submission: https://www.bing.com/webmasters/help/URL-Submission-62f2860b (via review,
  2026-12-11)
- Microsoft Tech Community, Bing domain move tool thread:
  https://techcommunity.microsoft.com/discussions/bing/domain-move-tool/2144750 (checked
  2026-12-11)
