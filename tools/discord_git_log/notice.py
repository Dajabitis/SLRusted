"""Local-only validation and explicitly approved Discord development notices."""
import argparse
import datetime as dt
import hashlib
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


def capture_push(env, event, date):
    """Return only exact ordinary main-push metadata; no raw messages or authors."""
    try:
        if (env.get("GITHUB_EVENT_NAME") != "push" or env.get("GITHUB_RUN_ATTEMPT") != "1"
                or env.get("GITHUB_REF") != "refs/heads/main" or event["ref"] != "refs/heads/main"
                or not _number(env.get("GITHUB_RUN_ID"))):
            return None
        before, head = event["before"], event["after"]
        if (head != env.get("GITHUB_SHA") or not SHA.fullmatch(before) or not SHA.fullmatch(head)
                or before == head or "0" * 40 in (before, head)
                or any(event.get(k) is not False for k in ("created", "deleted", "forced"))):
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
        return {"run_id": env["GITHUB_RUN_ID"], "before": before, "head": head,
                "count": len(commits), "date": date.isoformat()}
    except (ValueError, KeyError, TypeError, AttributeError):
        return None


def _owner_dispatch(env, event):
    owner = event["repository"]["owner"]
    return (env.get("GITHUB_EVENT_NAME") == "workflow_dispatch"
            and env.get("GITHUB_REF") == "refs/heads/main"
            and env.get("GITHUB_RUN_ATTEMPT") == "1"
            and _number(env.get("GITHUB_RUN_ID"))
            and _number(env.get("GITHUB_ACTOR_ID"))
            and owner.get("type") == "User" and str(owner["id"]) == env["GITHUB_ACTOR_ID"]
            and event["repository"]["private"] is True
            and event["repository"]["default_branch"] == "main")


def _public_summary(text, capture, env):
    if (not isinstance(text, str) or not 1 <= len(text) <= 500 or text != text.strip()
            or any(not 32 <= ord(ch) <= 126 for ch in text) or not re.search(r"[A-Za-z]", text)
            or re.search(r"[@<>`]|://|\bwww\.|\b[a-fA-F0-9]{7,}\b", text)):
        return False
    # Raw commit text/author is intentionally not retained. Human approval is required.
    private = ["refs/heads/main", "main", capture["before"], capture["head"],
               env.get("GITHUB_ACTOR", ""), env.get("GITHUB_REPOSITORY", "")]
    return not any(isinstance(v, str) and len(v.strip()) >= 3
                   and v.strip().casefold() in text.casefold() for v in private)


def _valid_capture(value):
    return (isinstance(value, dict) and set(value) == {"run_id", "before", "head", "count", "date"}
            and _number(value["run_id"]) and SHA.fullmatch(value["before"]) and SHA.fullmatch(value["head"])
            and value["before"] != value["head"] and "0" * 40 not in (value["before"], value["head"])
            and type(value["count"]) is int and 1 <= value["count"] < 2048
            and dt.date.fromisoformat(value["date"]).isoformat() == value["date"])


def _dispatch_inputs(event):
    """GitHub omits unsupplied optional string inputs; only known modes allow blanks."""
    inputs = event.get("inputs")
    if (not isinstance(inputs, dict) or set(inputs) - {"mode", "push_run_id", "head"}
            or not isinstance(inputs.get("mode"), str)):
        return None
    mode = inputs["mode"]
    if mode in ("dry-run", "live-test"):
        push_run_id, head = inputs.get("push_run_id", ""), inputs.get("head", "")
        if push_run_id != "" or head != "":
            return None
        return {"mode": mode, "push_run_id": "", "head": ""}
    if (mode == "publish" and set(inputs) == {"mode", "push_run_id", "head"}
            and _number(inputs["push_run_id"]) and isinstance(inputs["head"], str)
            and SHA.fullmatch(inputs["head"])):
        return inputs
    return None


def approved_request(env, event, capture, today):
    """Owner-approved fixed test or exact captured push. No automatic push send."""
    try:
        if not _owner_dispatch(env, event):
            return None
        inputs = _dispatch_inputs(event)
        if inputs is None:
            return None
        auto, test = env.get("DISCORD_GIT_LOG_ENABLED", ""), env.get("DISCORD_GIT_LOG_TEST_ENABLED", "")
        if inputs["mode"] == "live-test":
            if (auto.casefold() == "true" or test != "true" or inputs["push_run_id"] or inputs["head"]
                    or today.isoformat() != "2026-12-22"):
                return None
            approval = _parse(env.get("DISCORD_GIT_LOG_TEST_APPROVAL", "{}"))
            if (set(approval) != {"anchor_run_id", "anchor_head", "webhook_id", "channel_id", "payload_sha256"}
                    or not _number(approval["anchor_run_id"]) or not SHA.fullmatch(approval["anchor_head"])):
                return None
            payload = synthetic()
            if approval["payload_sha256"] != hashlib.sha256(canonical(payload)).hexdigest():
                return None
            key, anchor, expected_head = "live-test", approval["anchor_run_id"], approval["anchor_head"]
        elif inputs["mode"] == "publish":
            if (auto != "true" or test.casefold() == "true" or not _valid_capture(capture)
                    or inputs["push_run_id"] != capture["run_id"] or inputs["head"] != capture["head"]
                    or not 0 <= (today - dt.date.fromisoformat(capture["date"])).days <= 1):
                return None
            approval = _parse(env.get("DISCORD_GIT_LOG_APPROVAL", "{}"))
            if (set(approval) != {"run_id", "before", "head", "count", "date", "summary", "webhook_id", "channel_id"}
                    or any(approval[k] != capture[k] for k in capture)
                    or type(approval["count"]) is not int or not _public_summary(approval["summary"], capture, env)):
                return None
            payload = {"allowed_mentions": {"parse": []},
                       "embeds": [{"title": TITLE, "description": approval["summary"], "color": 0xC77B42,
                                   "fields": [{"name": "Commits", "value": str(capture["count"]), "inline": True},
                                              {"name": "Date (UTC)", "value": capture["date"], "inline": True}],
                                   "footer": {"text": FOOTER}}]}
            key, anchor, expected_head = "publish-" + capture["head"], capture["run_id"], capture["head"]
        else:
            return None
        if (not SNOWFLAKE.fullmatch(approval["webhook_id"]) or approval["channel_id"] != CHANNEL_ID):
            return None
        return {"key": key, "anchor_run_id": anchor, "expected_head": expected_head,
                "webhook_id": approval["webhook_id"], "channel_id": CHANNEL_ID, "payload": payload}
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


def history_admits(env, event, request, now, get=github_get):
    """Fail closed on missing/ambiguous history; no durable remote write or retry."""
    try:
        current = get(env, "runs/" + env["GITHUB_RUN_ID"])
        anchor = get(env, "runs/" + request["anchor_run_id"])
        repo_id = event["repository"]["id"]
        workflow_id = current["workflow_id"]
        def common(run):
            return (run["repository"]["id"] == repo_id and run["workflow_id"] == workflow_id
                    and run["path"] in (WORKFLOW, WORKFLOW + "@main") and type(run["id"]) is int
                    and type(run["run_number"]) is int and run["run_number"] > 0)
        if (not common(current) or not common(anchor) or type(workflow_id) is not int
                or str(current["id"]) != env["GITHUB_RUN_ID"] or current["event"] != "workflow_dispatch"
                or current["head_branch"] != "main" or current["head_sha"] != env["GITHUB_SHA"]
                or str(current["actor"]["id"]) != env["GITHUB_ACTOR_ID"]
                or current["run_attempt"] != 1 or current["display_title"] != request["key"]
                or str(anchor["id"]) != request["anchor_run_id"] or anchor["event"] != "push"
                or anchor["head_branch"] != "main" or anchor["run_attempt"] != 1
                or anchor["status"] != "completed" or anchor["conclusion"] != "success"
                or anchor["display_title"] != "capture"
                or anchor["run_number"] >= current["run_number"]
                or anchor["head_sha"] != request["expected_head"]):
            return False
        created = dt.datetime.fromisoformat(anchor["created_at"].replace("Z", "+00:00"))
        if not dt.timedelta(0) <= now - created <= dt.timedelta(hours=24):
            return False
        artifacts = get(env, "runs/" + request["anchor_run_id"] + "/artifacts?per_page=100&page=1")
        if artifacts["total_count"] != 1 or len(artifacts["artifacts"]) != 1:
            return False
        artifact = artifacts["artifacts"][0]
        if (artifact["name"] != "approved-push-metadata" or artifact["expired"] is not False
                or artifact["workflow_run"]["id"] != anchor["id"]
                or artifact["workflow_run"]["head_sha"] != anchor["head_sha"]):
            return False
        # The anchor must be the same reviewed workflow's recent capture; a gap
        # in sequence or an absent current/anchor record is unknown, not approval.
        all_runs, total = [], None
        for page in range(1, 11):
            data = get(env, f"workflows/{workflow_id}/runs?per_page=100&page={page}")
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
        by_number = {row["run_number"]: row for row in all_runs}
        if (len(by_id) != total or len(by_number) != total
                or by_id.get(current["id"], {}).get("display_title") != request["key"]
                or by_id.get(anchor["id"], {}).get("head_sha") != anchor["head_sha"]):
            return False
        if (current["run_number"] - anchor["run_number"] >= total
                or any(n not in by_number for n in range(anchor["run_number"], current["run_number"] + 1))):
            return False
        # Any other dispatch with this stable key is a possible attempt, including
        # failures/cancellations. Never re-send under a fresh dispatch ID.
        return not any(row["id"] != current["id"] and row["event"] == "workflow_dispatch"
                       and row["display_title"] == request["key"] for row in all_runs)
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
                or ("webhook_id" in message and message["webhook_id"] != envelope["webhook_id"])):
            return False
        expected, embeds = envelope["payload"]["embeds"][0], message.get("embeds")
        if not isinstance(embeds, list) or len(embeds) != 1 or not isinstance(embeds[0], dict):
            return False
        actual = embeds[0]
        if (set(actual) - set(expected) - {"type", "flags"}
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
    return {"allowed_mentions": {"parse": []},
            "embeds": [{"title": TITLE,
                        "description": "Dry-run example only. Internal validation is in progress; this is not a release announcement.",
                        "color": 0xC77B42,
                        "fields": [{"name": "Commits", "value": "0", "inline": True},
                                   {"name": "Date (UTC)", "value": "2026-12-22", "inline": True}],
                        "footer": {"text": FOOTER}}]}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("capture", "owner-delivery", "dry-run"))
    args = parser.parse_args()
    if args.mode == "dry-run":
        print(json.dumps(synthetic(), ensure_ascii=True))
        return 0
    try:
        with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as file:
            event = _parse(file.read())
        now = dt.datetime.now(dt.timezone.utc)
        if args.mode == "capture":
            capture = capture_push(os.environ, event, now.date())
            if not capture:
                print("Push metadata not eligible.")
                return 1
            with open("capture.json", "xb") as file:
                file.write(canonical(capture))
            print("Private push metadata captured.")
            return 0
        capture = None
        if event.get("inputs", {}).get("mode") == "publish":
            from pathlib import Path
            pin = Path("approved-capture/capture.json")
            if pin.is_symlink() or not pin.is_file() or pin.stat().st_size > 4096:
                return 1
            capture = _parse(pin.read_text(encoding="utf-8"))
        request = approved_request(os.environ, event, capture, now.date())
        if not request or not history_admits(os.environ, event, request, now):
            print("Owner delivery not admitted.")
            return 1
        secret = os.environ.get("DISCORD_GIT_LOG_WEBHOOK", "")
        if not target_matches(request, secret):
            print("Approved destination not confirmed.")
            return 1
        success = deliver(request, secret)
        print("Owner delivery confirmed." if success else "Delivery not confirmed; no ambiguous retry.")
        return 0 if success else 1
    except Exception:
        print("Notice validation or delivery unavailable.")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
