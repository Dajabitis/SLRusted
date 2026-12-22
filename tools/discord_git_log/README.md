# SLRusted Discord development notices

The private repository remains private. On owner authorization, one notice per eligible normal main push contains real first-line commit subjects, branch main, actual commit count from the complete push payload, UTC date, and configurable title/color/footer. No body text, author, email, SHA, links, source, paths or private repo identity is intentionally published. No automatic notices until the owner sets DISCORD_GIT_LOG_ENABLED exactly true after the distinct fixed test is visually confirmed.

## Setup

Owner configures the existing named secret DISCORD_GIT_LOG_WEBHOOK in GitHub; never paste its value into a file, variable, workflow input or log. Set DISCORD_GIT_LOG_WEBHOOK_ID to the separately verified nonsecret numeric webhook ID. Channel is fixed to 1584971561897828557 and webhook name SLRusted GitHub. Before any POST, a bounded GET using the secret must confirm that exact ID, channel and name. The secret never appears in dry-run or public payload.

Optional owner-managed variables, with defaults if absent/empty:
- DISCORD_GIT_LOG_COLOR: C77B42 (six hex digits, optional #).
- DISCORD_GIT_LOG_TITLE: SLRusted — Development Update.
- DISCORD_GIT_LOG_FOOTER: SLRusted • Build. Extend. Evolve.
Unsafe or malformed style values refuse delivery; title/footer are bounded to 100 characters and conservative text. Owner must keep config public-safe. Config is data passed through environment, never a shell expression.

## One separately authorized fixed test

Previous V7 test failed before any Discord request; preserve that failed run and its history. The owner separately authorized one V10 demonstration using distinct stable key live-test-v10 for 2026-12-22 UTC only. Keep automatic gate OFF, set DISCORD_GIT_LOG_TEST_ENABLED exactly true, set the exact verified nonsecret webhook ID and the original approved default style values. The test job and helper require actual personal repository owner ID, private/default main, first attempt, mode live-test with no arbitrary text inputs, auto gate off, and the original approved style. Fixed description is "Dry-run example only. Internal validation is in progress; this is not a release announcement.", branch main, commits 0, date 2026-12-22 UTC. Run once; clear test gate immediately even if failed or uncertain. Never re-run. Owner visually verifies exact one notice in #git-log before enabling automation. No change to previous run or its key.

## Automatic publication

Set DISCORD_GIT_LOG_ENABLED exactly true only after owner visual approval; test gate absent/false. A main-only push job validates the exact event, normal noncreated/nondeleted/nonforced push, first attempt, exact before/after/head record and unique commit IDs, 1..2047 entries (2048 may be truncated). No arbitrary event text is executed. Commit messages are never printed into job logs; only first-line subjects are eligible, and full messages are examined for suspicious content. ASCII subjects are limited to 180 characters, message max 16384, one description max 3500. Subjects with links/email, paths, code-like syntax, private known identifiers, hashes, credential/secret-looking words or long/high-entropy-looking tokens, controls and mass mentions are omitted. Also omit body-containing suspicious values even if the first line looks safe. No truncation of private text; use generic omitted-count notice. Count reflects all commits, not just public subjects. No fabricated summary. Filters are conservative (legitimate subjects may be omitted), not a reliable semantic confidentiality detector. Keep all main commit subjects and config suitable for public release; do not put confidential detail in commit text. Other languages/non-ASCII subjects may be omitted. Disable gate if uncertain.

Each push uses a per-head concurrency group. Read-only GitHub Actions history must report exactly the current unique same-workflow main push run for the same head, with first attempt. Any duplicate including a failed/canceled attempt, malformed/incomplete history or unavailable API refuses publication. The manual test queries complete bounded main dispatch history for its distinct stable key (max1000, exact current record); any duplicate refuses. GitHub history is not permanent and API consistency, administrator deletions, malicious changes or retention can invalidate it. No durable external exactly-once claim; do not delete history or retry uncertain delivery. Per-head concurrency may replace a pending duplicate; unrelated heads have separate groups.

Discord sends one embed, no mentions (allowed_mentions.parse=[]), exact expected message response (HTTP200 with channel ID and embed). Redirects refused and no response/body/URL/token logged. Explicit 429 rejection permits at most one bounded retry with identical bytes; timeout, 5xx, 204, invalid/mismatched response or any uncertain state never retries. No new PAT, remote state writes or paid environment approval feature.

## Validation

python -B tools/discord_git_log/test_notice.py; python -B tools/discord_git_log/notice.py dry-run. Tests are fully synthetic and use mocked network transport; actual GitHub/Discord behavior is verified only by an authorized separate workflow run. Deploy only the four reviewed files from the verified default main; no gameplay source publication.

Official limits and contracts: https://docs.github.com/en/rest/actions/workflow-runs ; https://docs.github.com/en/webhooks/webhook-events-and-payloads#push ; https://discord.com/safety/using-webhooks-and-embeds .


## Temporary destination diagnostic (V11)

The V10 fixed test was denied before POST because the destination preflight did not confirm the expected target. This remains a consumed attempt. With both publication gates disabled, the owner may set DISCORD_GIT_LOG_DIAGNOSTIC_ENABLED=true and dispatch mode diagnostic once on main. The separate job uses the same existing secret only to inspect shape in memory, then at most one GET to the exact authorized discord.com endpoint and matching nonsecret ID (no fallback, no redirects, no legacy-domain GET). It emits only booleans and status class; no URL/token, actual target values, response or body. No POST or call to delivery. Clear the diagnostic flag immediately after observation and remove the temporary diagnostic mode. Never retry either prior fixed test.


## Temporary exact target verification (V12)

V11 observed a canonical Discord.com secret whose path ID differs from the configured nonsecret ID; no GET or POST occurred. In the separately authorized diagnostic only, V12 permits one read-only GET to the canonical endpoint represented by the existing secret, independent of the stale expected ID. It emits the nonsecret path ID only if the response confirms that exact ID, guild 1584946664811008014, channel 1584971561897828557 and name SLRusted GitHub. All mismatches/errors emit only booleans and status class, never actual ID/URL/token/body. No fallback or automatic correction; owner reviews result before changing any variable. The real delivery guard still requires configured ID and is unchanged. No live retry.
