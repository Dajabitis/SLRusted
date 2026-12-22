# Owner-reviewed Discord development notices

Private repository and main only. Pushes never send; they publish one short-lived private artifact named approved-push-metadata with capture.json (run_id, before, head, count, UTC date), after a normal first-attempt main push and exact commit count validation. No raw messages, authors, names or source are retained in the artifact. It expires after one day. The push job has no webhook or delivery code.

The owner invokes workflow_dispatch on main only. Default dry-run prints the fixed synthetic example and runs mocked tests, without a secret. Live-test and publish require the repository to have a personal User owner, private visibility and default main; the actual github.actor_id must equal that owner ID. The helper also verifies the API run actor, workflow, branch, revision and first attempt. No environment-required-reviewer feature, plan requirement, PAT or extra secret. No automatic delivery; setting a variable is not enough without the owner's own dispatch.

## One-time fixed demonstration

Only on 2026-12-22 UTC; no renewal. Before admitting the test, verify the V7 deployment push's successful exact capture run on main. Keep DISCORD_GIT_LOG_ENABLED absent/false. Set DISCORD_GIT_LOG_TEST_ENABLED exactly true and DISCORD_GIT_LOG_TEST_APPROVAL to the exact JSON:
{"anchor_run_id":"<exact V7 capture run ID>","anchor_head":"<exact V7 deployment commit SHA>","webhook_id":"<approved nonsecret numeric ID>","channel_id":"1584971561897828557","payload_sha256":"45cb474564fb7d0299ddbc9f24b230675be8dd0eef968068f2ca01b88a17b01f"}
Dispatch exactly once with mode live-test and both other inputs empty. Never enter URL/token. Only the already approved count-0 fixed demo, date 2026-12-22, will be sent. Clear test gate and approval immediately after the single attempt (even if ambiguous or failed). Owner verifies exact notice visually before any publish gate is enabled. No second attempt.

## Later owner-approved publication

Keep the test gate off. Only after owner approves visual result, DISCORD_GIT_LOG_ENABLED exactly true permits a subsequent owner dispatch to be considered. It never makes a push send. Read exact capture.json from a successful current V7 main push less than 24h old. The owner approves public English summary and these exact capture values plus the already approved target. Set DISCORD_GIT_LOG_APPROVAL:
{"run_id":"<capture run ID>","before":"<exact old SHA>","head":"<exact new SHA>","count":2,"date":"2026-12-22","summary":"Improved local stability checks. Validation is in progress.","webhook_id":"<approved numeric ID>","channel_id":"1584971561897828557"}
Dispatch mode publish, exact push_run_id and head. No raw commit messages, private refs/identities/links, names, source or secrets in the approved summary. Human approval is required; since raw commit metadata is deliberately not retained, the extra leak filter cannot compare it with past commit text. It rejects obvious identifier/mention/URL patterns and known context, not arbitrary sensitive prose. Clear approval after each attempt. A later notice requires a distinct exact approved capture; never retry the same key even after an uncertain result.

## Duplicate and target admission

One static concurrency group, cancel-in-progress false, may still replace an older pending run; do not rely on queue order. Stable run display title is live-test or publish-<head>. Before any Discord GET/POST, actions:read uses the ordinary job token to verify the current and anchor run, exact capture artifact (same workflow/repo/main/head/first attempt, anchor succeeded; only bare workflow path or exact @main suffix accepted, one named nonexpired artifact). The standard download-artifact action reads that run's artifact; only capture.json is parsed, with strict shape/size/approval checks. History lookup pages at most 1000 entries; any API refusal, incomplete count, duplicate IDs/numbers, missing current/anchor or sequence gap fails closed. Any other workflow_dispatch with the same stable key, including canceled, failure or ambiguous attempt, also fails closed. No durable external write or extra credential.

Anchor expiry (24 hours) and the one-day demo approval bound the admitted history. GitHub history is not permanent, and admin deletion, malicious workflow edits, retention or API consistency can invalidate it; never erase history to retry. This is conservative duplicate prevention, not a cryptographic exactly-once protocol. The owner's independent request is required and should never be repeated. If any history/anchor evidence is unavailable, no send, no workaround.

The existing DISCORD_GIT_LOG_WEBHOOK secret is used only in the owner-delivery runner after checks. No redirect, raw response, URL or credential logs. A bounded GET before POST must confirm the approved webhook id, exact channel id, and existing name SLRusted GitHub. Then send one embed with approved English description, count and UTC date, fixed SLRusted title/color/footer, allowed_mentions.parse empty. HTTP200 must return the actual message ID and exact channel+embed. Only explicit 429 rejection permits one bounded retry with identical bytes; 5xx, timeout, malformed/mismatched response and other ambiguous cases never retry.

## Offline and deployment

python -B tools/discord_git_log/test_notice.py; python -B tools/discord_git_log/notice.py dry-run. Tests use synthetic inputs and mocked transport. Deploy only the four reviewed workflow files to the verified private main; do not merge unrelated gameplay changes. No owner approval is inferred from arbitrary input or commit.


## Temporary no-send diagnostic (V8)

The first live-test attempt failed admission before any Discord request. It remains a consumed attempt; never rerun it or delete history. A new diagnostic dispatch on main by the owner is separate and has no webhook secret, no Discord call and no delivery path. With both publication gates disabled, set the nonsecret DISCORD_GIT_LOG_DIAGNOSTIC variable to {"anchor_run_id":"<exact original capture run>","anchor_head":"<exact original deployment SHA>","prior_run_id":"<exact failed live-test run>"}. Dispatch mode diagnostic with optional inputs omitted in the same manner as the failed test. It prints only booleans about field shape/owner admission and generic history status codes, using an in-memory synthetic approval and read-only GitHub history. It cannot retrieve the original raw event and is not proof of the original failure cause by itself. Clear the variable after diagnosis. No live retry.
