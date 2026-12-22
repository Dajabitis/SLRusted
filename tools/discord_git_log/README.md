# SLRusted Discord development notices

The private repository remains private. On owner authorization, one notice per eligible normal branch push contains real first-line commit subjects, validated actual branch, actual commit count from the complete push payload, UTC date, and configurable title/color/footer. No body text, author, email, SHA, links, source, paths or private repo identity is intentionally published. No automatic notices until the owner sets DISCORD_GIT_LOG_ENABLED exactly true after the distinct fixed test is visually confirmed.

## Setup

Owner configures the existing named secret DISCORD_GIT_LOG_WEBHOOK in GitHub; never paste its value into a file, variable, workflow input or log. Set DISCORD_GIT_LOG_WEBHOOK_ID to the separately verified nonsecret numeric webhook ID. Guild is fixed to 1584946664811008014, channel to 1584971561897828557 and webhook name SLRusted GitHub. Before any POST, a bounded GET using the secret must confirm that exact ID, guild, channel and name. The secret never appears in dry-run or public payload.

Optional owner-managed variables, with defaults if absent/empty:
- DISCORD_GIT_LOG_COLOR: C77B42 (six hex digits, optional #).
- DISCORD_GIT_LOG_TITLE: SLRusted — Development Update.
- DISCORD_GIT_LOG_FOOTER: SLRusted • Build. Extend. Evolve.
Unsafe or malformed style values refuse delivery; title/footer are bounded to 100 characters and conservative text. Owner must keep config public-safe. Config is data passed through environment, never a shell expression.

## One separately authorized fixed test

Previous V7 test failed before any Discord request; preserve that failed run and its history. The V10 test also failed before any POST. Both attempts remain in history. After exact read-only target verification and nonsecret configuration correction, the owner separately authorized one V13 demonstration using distinct stable key live-test-v13 for 2026-12-22 UTC only. Keep automatic gate OFF, set DISCORD_GIT_LOG_TEST_ENABLED exactly true, set the exact verified nonsecret webhook ID and the original approved default style values. The test job and helper require actual personal repository owner ID, private/default main, first attempt, mode live-test with no arbitrary text inputs, auto gate off, and the original approved style. Fixed description is "Dry-run example only. Internal validation is in progress; this is not a release announcement.", branch main, commits 0, date 2026-12-22 UTC. Run once; clear test gate immediately even if failed or uncertain. Never re-run. Owner visually verifies exact one notice in #git-log before enabling automation. No change to previous run or its key.

## Automatic publication

Set DISCORD_GIT_LOG_ENABLED exactly true only after owner visual approval; test gate absent/false. A branch-only push job validates the exact event, normal nondeleted/nonforced push (new branch only with explicit matching complete count), first attempt, exact before/after/head record and unique commit IDs, 1..2047 entries (2048 may be truncated). No arbitrary event text is executed. Commit messages are never printed into job logs; only first-line subjects are eligible, and full messages are examined for suspicious content. ASCII subjects are limited to 180 characters, message max 16384, one description max 3500. Subjects with links/email, paths, code-like syntax, private known identifiers, hashes, credential/secret-looking words or long/high-entropy-looking tokens, controls and mass mentions are omitted. Also omit body-containing suspicious values even if the first line looks safe. No truncation of private text; use generic omitted-count notice. Count reflects all commits, not just public subjects. No fabricated summary. Filters are conservative (legitimate subjects may be omitted), not a reliable semantic confidentiality detector. Keep all main commit subjects and config suitable for public release; do not put confidential detail in commit text. Other languages/non-ASCII subjects may be omitted. Disable gate if uncertain.

Each push uses a per-branch-and-head concurrency group. Read-only GitHub Actions history must report exactly the current unique same-workflow push run for the exact branch and head, with first attempt. Any duplicate including a failed/canceled attempt, malformed/incomplete history or unavailable API refuses publication. The manual test queries complete bounded main dispatch history for its distinct stable key (max1000, exact current record); any duplicate refuses. GitHub history is not permanent and API consistency, administrator deletions, malicious changes or retention can invalidate it. No durable external exactly-once claim; do not delete history or retry uncertain delivery. Per-head concurrency may replace a pending duplicate; unrelated branches/heads have separate groups.

Discord sends one embed, no mentions (allowed_mentions.parse=[]), exact expected message response (HTTP200 with channel ID and embed). Redirects refused and no response/body/URL/token logged. Explicit 429 rejection permits at most one bounded retry with identical bytes; timeout, 5xx, 204, invalid/mismatched response or any uncertain state never retries. No new PAT, remote state writes or paid environment approval feature.

## Validation

python -B tools/discord_git_log/test_notice.py; python -B tools/discord_git_log/notice.py dry-run. Tests are fully synthetic and use mocked network transport; actual GitHub/Discord behavior is verified only by an authorized separate workflow run. Deploy only the four reviewed files from the verified default main; no gameplay source publication.

Official limits and contracts: https://docs.github.com/en/rest/actions/workflow-runs ; https://docs.github.com/en/webhooks/webhook-events-and-payloads#push ; https://discord.com/safety/using-webhooks-and-embeds .


## All-branch publication (V13)

Only branch pushes (no tags), with a normal complete event; deleted/forced or ambiguous events remain denied; new branch creation allowed only with zero before and explicit matching nonempty complete size. Public branch names must pass conservative ASCII segment, length, sensitive-pattern and known-private-identity checks. Unsafe branch names skip the whole push and are not printed. The exact branch is included in the otherwise unchanged public embed. API lookup binds the URL-encoded branch and exact head, and concurrency is per branch plus head. Manual test remains owner-only main. Temporary read-only diagnostics are removed; the real guard still checks the exact configured ID, guild, channel and name. GitHub evaluates the workflow revision on the pushed branch: only branches containing this reviewed definition can participate. Do not edit frozen branches or bypass branch protection to install it. Automatic enablement remains OFF until authorized visual verification.


## Temporary exact existing-message diagnostic (V14)

The V13 fixed test appeared once in the verified channel, but the strict response guard returned unconfirmed. Never rerun it. With both publication gates disabled, owner sets DISCORD_GIT_LOG_DIAGNOSTIC_ENABLED=true and dispatches mode message-diagnostic on main once. This separate job verifies the existing webhook's exact ID/guild/channel/name, then reads only the already-observed message ID using the official GET Webhook Message endpoint. It never POSTs or edits/deletes anything. Outputs only equality booleans, official-known extra embed/footer member names and counts of unknown extra names (never actual values, token, URL, response body or unknown names). Stored message observations do not recreate the original POST response. Clear flag after observation, remove temporary mode; do not retry previous tests. Official references: https://docs.discord.com/developers/resources/webhook#get-webhook-message and https://docs.discord.com/developers/resources/message#embed-object .
