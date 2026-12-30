"""Local-only validation and explicitly approved Discord development notices."""
import argparse
import datetime as dt
import json
import math
import os
import re
import time
import urllib.error
import urllib.parse
import urllib.request

SHA = re.compile(r"[0-9a-f]{40}\Z")
WEBHOOK = re.compile(r"/api(?:/v\d+)?/webhooks/([0-9]{17,20})/[A-Za-z0-9_-]+\Z")
SNOWFLAKE = re.compile(r"[0-9]{17,20}\Z")
CHANNEL_ID = "1584971561897828557"
MAX_REPLY = 65536
TITLE = "SLRusted — Development Update"
FOOTER = "SLRusted • Build. Extend. Evolve."


def _parse(text):
    def pairs(items):
        result = {}
        for key, value in items:
            if key in result:
                raise ValueError("duplicate key")
            result[key] = value
        return result
    return json.loads(text, object_pairs_hook=pairs)


def canonical(value):
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode("utf-8")


def _number(value):
    return isinstance(value, str) and re.fullmatch(r"[1-9][0-9]{0,19}", value) is not None


# Conservative text policy, not a proof of semantic confidentiality.
SUSPICIOUS = re.compile(
    r"(?i)(?:[@<>`/\\{}\[\]=;]|://|\bwww\.|\b[a-f0-9]{7,}\b|"
    r"\b(?:password|passwd|secret|token|credential|private|internal|confidential|authorization)\b|"
    r"\b(?:api|access|client)[ _-]?key\b|\bgh[pousr]_[A-Za-z0-9_]+|\bgithub_pat_|"
    r"\b(?:fn|class|struct|using|import|var|const|let)\s+[A-Za-z_][A-Za-z0-9_]*\s*[:(]|"
    r"\b[A-Za-z0-9_-]{32,}\b|\b[A-Za-z0-9-]+\.[A-Za-z]{2,12}\b|\b(?:[0-9]{1,3}\.){3}[0-9]{1,3}\b)")
LONG_TOKEN = re.compile(r"[A-Za-z0-9_+-]{20,}")
MAX_DESCRIPTION = 3500
MAX_SUBJECT = 180
MAX_MESSAGE = 16384
TEST_KEY = "live-test-v13"


def _risky(text):
    if SUSPICIOUS.search(text):
        return True
    return any(any(c.isdigit() for c in token) and any(c.isupper() for c in token)
               and any(c.islower() for c in token) for token in LONG_TOKEN.findall(text))


def _private_terms(event, env, commits):
    values = [env.get("GITHUB_ACTOR", ""), env.get("GITHUB_REPOSITORY", ""),
              event.get("before", ""), event.get("after", "")]
    for row in commits:
        values.append(row.get("id", ""))
        for key in ("author", "committer"):
            who = row.get(key)
            if isinstance(who, dict):
                values.extend(who.get(k, "") for k in ("name", "email", "username"))
    return {v.strip().casefold() for v in values if isinstance(v, str) and len(v.strip()) >= 3}


def _safe_subject(message, private):
    if (not isinstance(message, str) or not 1 <= len(message) <= MAX_MESSAGE
            or any(not (32 <= ord(ch) <= 126 or ch == "\n") for ch in message)
            or _risky(message)
            or any(value in message.casefold() for value in private)):
        return None
    subject = message.split("\n", 1)[0]
    if (not 1 <= len(subject) <= MAX_SUBJECT or subject != subject.strip()
            or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9 .,:()_+!?'-]*", subject)
            or not re.search(r"[A-Za-z]", subject)):
        return None
    return subject


def _style_text(value, default):
    if value == "":
        return default
    if (not isinstance(value, str) or not 1 <= len(value) <= 100 or value != value.strip()
            or _risky(value)
            or any(not (ch.isalpha() or ch.isdecimal() or ch in " .,:()_+!?'-–—•’") for ch in value)):
        raise ValueError("unsafe style")
    return value


def _style(env):
    raw = env.get("DISCORD_GIT_LOG_COLOR", "") or "C77B42"
    if not isinstance(raw, str) or not re.fullmatch(r"#?[0-9A-Fa-f]{6}", raw):
        raise ValueError("unsafe color")
    return (_style_text(env.get("DISCORD_GIT_LOG_TITLE", ""), TITLE),
            int(raw.removeprefix("#"), 16),
            _style_text(env.get("DISCORD_GIT_LOG_FOOTER", ""), FOOTER))


def _payload(description, count, date, style, branch="main"):
    title, color, footer = style
    return {"allowed_mentions": {"parse": []},
            "embeds": [{"title": title, "description": description, "color": color,
                        "fields": [{"name": "Branch", "value": branch, "inline": True},
                                   {"name": "Commits", "value": str(count), "inline": True},
                                   {"name": "Date (UTC)", "value": date.isoformat(), "inline": True}],
                        "footer": {"text": footer}}]}


def _context(env, event, mode):
    repo = event["repository"]
    return (env.get("GITHUB_EVENT_NAME") == mode
            and env.get("GITHUB_RUN_ATTEMPT") == "1" and _number(env.get("GITHUB_RUN_ID"))
            and _number(env.get("GITHUB_ACTOR_ID")) and SHA.fullmatch(env.get("GITHUB_SHA", ""))
            and repo["private"] is True and repo["default_branch"] == "main")


def _main_context(env, event, mode):
    return env.get("GITHUB_REF") == "refs/heads/main" and _context(env, event, mode)


def _safe_dated_branch_suffix(part):
    # Only a final, short, lowercase word-based segment may end in a calendar
    # date. Keep the existing privacy checks on its stem; the exception does not
    # apply to subject/style text, long tokens, hex-like stems or other segments.
    if len(part) >= 32:
        return False
    dated = re.fullmatch(r"([a-z]+(?:-[a-z]+)*)-([0-9]{8})", part)
    if dated is None or _risky(dated[1]):
        return False
    value = dated[2]
    try:
        dt.date(int(value[:4]), int(value[4:6]), int(value[6:]))
    except ValueError:
        return False
    return True


# The owner explicitly approved this exact name for public Git-log notices.
# "private" here names the bundled .NET runtime; do not broaden the exception.
APPROVED_PRIVATE_RUNTIME_BRANCH = "integration/sem-nextgen-private-final-20261224"
# This exact generic working branch is longer than the ordinary segment limit.
# Only its known public name is exempt for existing-branch pushes; no other
# long branch, subject, style or private identity is exempted.
APPROVED_PROVISIONAL_BRANCH = "integration/sem-provisional-managed-devtools-20261225"


def _branch_segment_allowed(branch, part, index, parts):
    if not _risky(part):
        return True
    if index != len(parts) - 1:
        return False
    if branch == APPROVED_PRIVATE_RUNTIME_BRANCH:
        # Only the fixed known segment may omit its harmless designation for
        # the ordinary date/stem check. The emitted branch remains exact.
        part = part.replace("-private-", "-", 1)
    return _safe_dated_branch_suffix(part)


def _branch(env, event):
    ref = env.get("GITHUB_REF", "")
    if ref != event.get("ref") or not ref.startswith("refs/heads/"):
        return None
    branch = ref.removeprefix("refs/heads/")
    if not 1 <= len(branch) <= 80:
        return None
    if branch == APPROVED_PROVISIONAL_BRANCH and event.get("created") is False:
        return branch
    parts = branch.split("/")
    if not 1 <= len(parts) <= 4 or any(
            not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,39}", part)
            or ".." in part or part.endswith(".")
            or not _branch_segment_allowed(branch, part, index, parts)
            for index, part in enumerate(parts)):
        return None
    return branch


def _created_branch_skip(env, event):
    """New refs have no verified prior tip; never send their ancestor history.

    This is only a no-delivery outcome. It must not depend on a commit count or
    disclose the branch, payload, or a guessed comparison range. Malformed or
    disabled events remain rejected, and ordinary push admission is unchanged.
    """
    try:
        if (env.get("DISCORD_GIT_LOG_ENABLED") != "true"
                or env.get("DISCORD_GIT_LOG_TEST_ENABLED", "").casefold() == "true"
                or not _context(env, event, "push")):
            return False
        ref, head = event["ref"], event["after"]
        if (ref != env.get("GITHUB_REF") or not isinstance(ref, str)
                or not ref.startswith("refs/heads/")
                or not isinstance(head, str) or not SHA.fullmatch(head)
                or head == "0" * 40 or head != env["GITHUB_SHA"]
                or event["before"] != "0" * 40 or event.get("created") is not True
                or event.get("deleted") is not False or event.get("forced") is not False):
            return False
        # Structural ref validation only; this name is never emitted. The
        # publishing allowlist and length/privacy policy remain in _branch.
        parts = ref.removeprefix("refs/heads/").split("/")
        if any(not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]*", part)
               or ".." in part or part.endswith((".", ".lock")) for part in parts):
            return False
        commits, tip = event["commits"], event["head_commit"]
        if (not isinstance(commits, list) or len(commits) > 2048
                or not all(isinstance(row, dict) and isinstance(row.get("id"), str)
                           and SHA.fullmatch(row["id"]) and isinstance(row.get("message"), str)
                           for row in commits)
                or len({row["id"] for row in commits}) != len(commits)
                or (tip is not None and (not isinstance(tip, dict) or tip.get("id") != head
                                        or not isinstance(tip.get("message"), str)))
                or ("size" in event and (type(event["size"]) is not int or event["size"] < len(commits)))):
            return False
        return True
    except (AttributeError, KeyError, TypeError, ValueError):
        return False


def _push_commits(env, event):
    if not _context(env, event, "push") or _branch(env, event) is None:
        return None
    before, head = event["before"], event["after"]
    if (head != env["GITHUB_SHA"] or not SHA.fullmatch(before) or not SHA.fullmatch(head)
            or before == head or before == "0" * 40 or head == "0" * 40
            or event.get("deleted") is not False or event.get("forced") is not False
            or event.get("created") is not False):
        return None
    commits = event["commits"]
    if not isinstance(commits, list) or not 1 <= len(commits) < 2048:
        return None
    if "size" in event and (type(event["size"]) is not int or event["size"] != len(commits)):
        return None
    if (not all(isinstance(row, dict) and isinstance(row.get("id"), str)
                and isinstance(row.get("message"), str) for row in commits)
            or not isinstance(event["head_commit"], dict)
            or not isinstance(event["head_commit"].get("id"), str)
            or not isinstance(event["head_commit"].get("message"), str)):
        return None
    ids = [row["id"] for row in commits]
    if (not all(SHA.fullmatch(value) for value in ids) or len(set(ids)) != len(ids)
            or head not in ids or event["head_commit"]["id"] != head
            or event["head_commit"]["message"] != commits[ids.index(head)]["message"]):
        return None
    return commits


def push_request(env, event, today):
    try:
        if (env.get("DISCORD_GIT_LOG_ENABLED") != "true"
                or env.get("DISCORD_GIT_LOG_TEST_ENABLED", "").casefold() == "true"):
            return None
        webhook_id = env.get("DISCORD_GIT_LOG_WEBHOOK_ID", "")
        if not SNOWFLAKE.fullmatch(webhook_id):
            return None
        commits = _push_commits(env, event)
        if not commits:
            return None
        style = _style(env)
        branch = _branch(env, event)
        private = _private_terms(event, env, commits)
        if branch is None or any(value in branch.casefold() for value in private):
            return None
        # Style is owner-configured, but still must not accidentally expose a
        # known private identity. The explicitly approved public brand is allowed.
        if any(value in text.casefold() for value in private for text in (style[0], style[2])):
            return None
        subjects, used = [], 0
        for row in commits:
            subject = _safe_subject(row["message"], private)
            if subject is not None and used + len(subject) + 3 <= MAX_DESCRIPTION - 100:
                subjects.append("- " + subject)
                used += len(subject) + 3
        omitted = len(commits) - len(subjects)
        if omitted:
            subjects.append(f"{omitted} commit subject(s) omitted by privacy or length checks.")
        description = "\n".join(subjects)
        return {"mode": "push", "branch": branch, "webhook_id": webhook_id, "channel_id": CHANNEL_ID,
                "payload": _payload(description, len(commits), today, style, branch)}
    except (AttributeError, KeyError, TypeError, ValueError):
        return None


# Explicitly approved public beta summary, separate from private publication.
PUBLIC_BETA_REPO = "klo344343/SLRusted"
PUBLIC_BETA_REPO_ID = 1475296748
PUBLIC_BETA_OWNER_ID = 149226857
PUBLIC_BETA_REF = "refs/heads/beta"
PUBLIC_BETA_LINK = "https://github.com/klo344343/SLRusted/tree/beta"


def _public_beta_repo(repo):
    return (repo.get("id") == PUBLIC_BETA_REPO_ID
            and repo.get("full_name") == PUBLIC_BETA_REPO
            and repo.get("private") is False)


def public_beta_request(env, event, today):
    """Owner-authorized public beta updates only; never render commit text."""
    try:
        repo, owner = event["repository"], event["repository"]["owner"]
        webhook_id = env.get("DISCORD_GIT_LOG_WEBHOOK_ID", "")
        if (env.get("DISCORD_GIT_LOG_ENABLED") != "true"
                or env.get("DISCORD_GIT_LOG_TEST_ENABLED", "").casefold() == "true"
                or env.get("GITHUB_REPOSITORY") != PUBLIC_BETA_REPO
                or not _public_beta_repo(repo) or repo.get("default_branch") != "main"
                or owner.get("type") != "User" or owner.get("id") != PUBLIC_BETA_OWNER_ID
                or env.get("GITHUB_ACTOR_ID") != str(PUBLIC_BETA_OWNER_ID)
                or env.get("GITHUB_EVENT_NAME") != "push" or env.get("GITHUB_RUN_ATTEMPT") != "1"
                or not _number(env.get("GITHUB_RUN_ID"))
                or env.get("GITHUB_REF") != PUBLIC_BETA_REF or event.get("ref") != PUBLIC_BETA_REF
                or not SNOWFLAKE.fullmatch(webhook_id)):
            return None
        before, head = event["before"], event["after"]
        if (not SHA.fullmatch(before) or not SHA.fullmatch(head)
                or before == head or before == "0" * 40 or head == "0" * 40
                or head != env.get("GITHUB_SHA") or event.get("created") is not False
                or event.get("deleted") is not False or event.get("forced") is not False):
            return None
        commits, tip = event["commits"], event["head_commit"]
        if (not isinstance(commits, list) or not 1 <= len(commits) < 2048
                or ("size" in event and (type(event["size"]) is not int or event["size"] != len(commits)))
                or not all(isinstance(row, dict) and isinstance(row.get("id"), str)
                           and SHA.fullmatch(row["id"]) for row in commits)
                or len({row["id"] for row in commits}) != len(commits)
                or head not in {row["id"] for row in commits}
                or not isinstance(tip, dict) or tip.get("id") != head):
            return None
        payload = _payload("Public beta source update. " + PUBLIC_BETA_LINK, len(commits), today,
                           (TITLE, 0xC77B42, FOOTER), "beta")
        return {"mode": "push", "branch": "beta", "webhook_id": webhook_id,
                "channel_id": CHANNEL_ID, "payload": payload}
    except (AttributeError, KeyError, TypeError, ValueError):
        return None


def manual_request(env, event, today):
    try:
        owner = event["repository"]["owner"]
        webhook_id = env.get("DISCORD_GIT_LOG_WEBHOOK_ID", "")
        if (not _main_context(env, event, "workflow_dispatch")
                or owner.get("type") != "User" or str(owner["id"]) != env.get("GITHUB_ACTOR_ID")
                or event["inputs"] != {"mode": "live-test"} or today.isoformat() != "2026-12-22"
                or env.get("DISCORD_GIT_LOG_TEST_ENABLED") != "true"
                or env.get("DISCORD_GIT_LOG_ENABLED", "").casefold() == "true"
                or not SNOWFLAKE.fullmatch(webhook_id) or _style(env) != (TITLE, 0xC77B42, FOOTER)):
            return None
        return {"mode": "workflow_dispatch", "webhook_id": webhook_id, "channel_id": CHANNEL_ID,
                "payload": synthetic()}
    except (AttributeError, KeyError, TypeError, ValueError):
        return None


WORKFLOW = ".github/workflows/discord-git-log.yml"
MAX_API_REPLY = 8 * 1024 * 1024


def github_get(env, suffix):
    """Only fixed GitHub API GETs; token is never forwarded through redirects."""
    repo = env["GITHUB_REPOSITORY"]
    if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repo) or not env.get("GH_TOKEN"):
        raise ValueError("unavailable")
    req = urllib.request.Request("https://api.github.com/repos/" + repo + "/actions/" + suffix,
                                 headers={"Authorization": "Bearer " + env["GH_TOKEN"],
                                          "Accept": "application/vnd.github+json",
                                          "X-GitHub-Api-Version": "2022-11-28",
                                          "User-Agent": "SLRusted-GitLog/1"})
    with urllib.request.build_opener(NoRedirect()).open(req, timeout=10) as response:
        data = response.read(MAX_API_REPLY + 1)
        if response.status != 200 or len(data) > MAX_API_REPLY:
            raise ValueError("unavailable")
        return _parse(data.decode("utf-8"))


def history_admits(env, event, request, get=github_get):
    """Fail closed if same-head push or distinct test key already has another run."""
    try:
        mode = request["mode"]
        branch = request["branch"] if mode == "push" else "main"
        if mode == "push" and _branch(env, event) != branch:
            return False
        current = get(env, "runs/" + env["GITHUB_RUN_ID"])
        repo_id = event["repository"]["id"]
        workflow_id = current["workflow_id"]
        def common(run):
            return (run["repository"]["id"] == repo_id and run["workflow_id"] == workflow_id
                    and run["path"] in (WORKFLOW, WORKFLOW + "@" + branch)
                    and run["head_branch"] == branch and run["event"] == mode
                    and type(run["id"]) is int and type(run["run_attempt"]) is int)
        if (mode not in ("push", "workflow_dispatch") or type(workflow_id) is not int
                or not common(current) or str(current["id"]) != env["GITHUB_RUN_ID"]
                or current["head_sha"] != env["GITHUB_SHA"] or current["run_attempt"] != 1
                or str(current["actor"]["id"]) != env["GITHUB_ACTOR_ID"]):
            return False
        key = "branch-push" if mode == "push" else TEST_KEY
        if current["display_title"] != key:
            return False
        query = f"workflows/{workflow_id}/runs?" + urllib.parse.urlencode(
            {"event": mode, "branch": branch, "per_page": 100})
        if mode == "push":
            # A matching prior run of any conclusion, even a failed attempt,
            # consumes this head. No need to read more pages if there is another.
            data = get(env, query + "&head_sha=" + env["GITHUB_SHA"])
            rows = data["workflow_runs"]
            return (type(data["total_count"]) is int and data["total_count"] == 1
                    and isinstance(rows, list) and len(rows) == 1
                    and common(rows[0]) and rows[0]["id"] == current["id"]
                    and rows[0]["head_sha"] == env["GITHUB_SHA"] and rows[0]["run_attempt"] == 1
                    and rows[0]["display_title"] == key)
        all_runs, total = [], None
        for page in range(1, 11):
            data = get(env, query + f"&page={page}")
            rows, count = data["workflow_runs"], data["total_count"]
            if (type(count) is not int or not 1 <= count <= 1000
                    or (total is not None and total != count) or not isinstance(rows, list)
                    or len(rows) != min(100, max(0, count - len(all_runs)))):
                return False
            total = count
            all_runs.extend(rows)
            if len(all_runs) == total:
                break
        if len(all_runs) != total or not all(common(row) for row in all_runs):
            return False
        by_id = {row["id"]: row for row in all_runs}
        if (len(by_id) != total or by_id.get(current["id"], {}).get("display_title") != key
                or by_id[current["id"]]["run_attempt"] != 1):
            return False
        return not any(row["id"] != current["id"] and row["display_title"] == key for row in all_runs)
    except Exception:
        return False


def public_beta_history_admits(env, event, request, get=github_get):
    """Reconfirm that the actual first workflow run belongs to the public repo."""
    try:
        if env.get("GITHUB_REPOSITORY") != PUBLIC_BETA_REPO or not _public_beta_repo(event["repository"]):
            return False
        current_key = "runs/" + env["GITHUB_RUN_ID"]
        current = get(env, current_key)
        if not _public_beta_repo(current["repository"]):
            return False
        def checked_get(env, key):
            return current if key == current_key else get(env, key)
        return history_admits(env, event, request, get=checked_get)
    except Exception:
        return False


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def _webhook_url(secret, expected_id):
    try:
        u = urllib.parse.urlsplit(secret)
        if (isinstance(secret, str) and secret == secret.strip()
                and not any(ord(ch) < 33 for ch in secret)
                and u.scheme == "https" and u.netloc == "discord.com"
                and not u.query and not u.fragment and (match := WEBHOOK.fullmatch(u.path))
                and match.group(1) == expected_id):
            return u.geturl() + "?wait=true"
    except (ValueError, TypeError):
        pass
    return None


def _get_webhook(url):
    req = urllib.request.Request(url, method="GET", headers={"User-Agent": "SLRusted-GitLog/1"})
    with urllib.request.build_opener(NoRedirect()).open(req, timeout=10) as response:
        data = response.read(MAX_REPLY + 1)
        if response.status != 200 or len(data) > MAX_REPLY:
            return None
        return _parse(data.decode("utf-8"))


def target_matches(request, secret, get=_get_webhook):
    """Confirm exact approved webhook and channel in memory before any POST."""
    try:
        url = _webhook_url(secret, request["webhook_id"])
        if not url:
            return False
        target = get(url.removesuffix("?wait=true"))
        return (isinstance(target, dict) and target.get("id") == request["webhook_id"]
                and target.get("channel_id") == request["channel_id"]
                and target.get("guild_id") == "1584946664811008014"
                and target.get("name") == "SLRusted GitHub")
    except Exception:
        return False


def _post(url, body):
    """Read bounded success response only for validation; never log it or a URL."""
    try:
        req = urllib.request.Request(url, data=body, method="POST",
                                     headers={"Content-Type": "application/json",
                                              "User-Agent": "SLRusted-GitLog/1"})
        opener = urllib.request.build_opener(NoRedirect())
        with opener.open(req, timeout=10) as response:
            return response.status, None, response.read(MAX_REPLY + 1) if response.status == 200 else b""
    except urllib.error.HTTPError as error:
        status, retry = error.code, error.headers.get("Retry-After")
        error.close()
        return status, retry, b""
    except (OSError, ValueError):
        return None, None, b""


def _confirmed_reply(reply, envelope):
    try:
        if not isinstance(reply, bytes) or len(reply) > MAX_REPLY:
            return False
        message = _parse(reply.decode("utf-8"))
        if (not isinstance(message, dict) or not isinstance(message.get("id"), str)
                or not SNOWFLAKE.fullmatch(message["id"])
                or message.get("channel_id") != envelope["channel_id"]
                or message.get("content") != ""
                or ("webhook_id" in message and message["webhook_id"] != envelope["webhook_id"])
                or message.get("mention_everyone", False) is not False
                or any(message.get(field, []) != [] for field in
                       ("mentions", "mention_roles", "mention_channels", "attachments", "components"))):
            return False
        expected, embeds = envelope["payload"]["embeds"][0], message.get("embeds")
        if not isinstance(embeds, list) or len(embeds) != 1 or not isinstance(embeds[0], dict):
            return False
        actual = embeds[0]
        # Discord can add response-only metadata; verify all display fields instead.
        unexpected_display = {"url", "timestamp", "image", "thumbnail", "video", "audio",
                              "provider", "author", "components"}
        if (unexpected_display.intersection(actual)
                or ("type" in actual and actual["type"] != "rich")
                or ("flags" in actual and actual["flags"] != 0)
                or any(actual.get(key) != expected[key] for key in ("title", "description", "color"))):
            return False
        footer = actual.get("footer")
        if not isinstance(footer, dict) or footer != expected["footer"]:
            return False
        fields = actual.get("fields")
        if not isinstance(fields, list) or len(fields) != len(expected["fields"]):
            return False
        return all(isinstance(got, dict) and set(got) == set(want) and got.get("name") == want["name"]
                   and got.get("value") == want["value"] and got.get("inline") is want["inline"]
                   for got, want in zip(fields, expected["fields"]))
    except (ValueError, KeyError, TypeError, UnicodeError):
        return False


def deliver(envelope, secret, post=_post, sleep=time.sleep):
    if not envelope:
        return False
    url = _webhook_url(secret, envelope["webhook_id"])
    if not url:
        return False
    body = canonical(envelope["payload"])
    # Do not publish even an accidentally approved exact webhook token.
    token = urllib.parse.urlsplit(secret).path.rsplit("/", 1)[-1]
    if token.encode("utf-8") in body or secret.encode("utf-8") in body:
        return False
    for attempt in range(2):
        try:
            status, retry, reply = post(url, body)
        except Exception:
            return False
        if status == 200:
            return _confirmed_reply(reply, envelope)
        if status != 429 or attempt:
            return False  # timeout/5xx/redirect/unknown: never retry a possibly accepted request
        try:
            delay = float(retry)
        except (ValueError, TypeError):
            return False
        if not math.isfinite(delay) or not 0 <= delay <= 10:
            return False
        sleep(delay)
    return False


def synthetic():
    return _payload("Dry-run example only. Internal validation is in progress; this is not a release announcement.",
                    0, dt.date(2026, 12, 22), (TITLE, 0xC77B42, FOOTER))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("push-notice", "public-beta-notice", "manual-test", "dry-run"))
    args = parser.parse_args()
    if args.mode == "dry-run":
        print(json.dumps(synthetic(), ensure_ascii=True))
        return 0
    try:
        with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as file:
            event = _parse(file.read())
        if args.mode == "push-notice" and _created_branch_skip(os.environ, event):
            print("Notice skipped: new branch history range is unverified.")
            return 0
        today = dt.datetime.now(dt.timezone.utc).date()
        if args.mode == "public-beta-notice":
            request = public_beta_request(os.environ, event, today)
            admits = public_beta_history_admits
        else:
            request = (push_request(os.environ, event, today) if args.mode == "push-notice"
                       else manual_request(os.environ, event, today))
            admits = history_admits
        if not request or not admits(os.environ, event, request):
            print("Notice not admitted.")
            return 1
        secret = os.environ.get("DISCORD_GIT_LOG_WEBHOOK", "")
        if not target_matches(request, secret):
            print("Approved destination not confirmed.")
            return 1
        success = deliver(request, secret)
        print("Notice delivery confirmed." if success else "Delivery not confirmed; no ambiguous retry.")
        return 0 if success else 1
    except Exception:
        print("Notice validation or delivery unavailable.")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
