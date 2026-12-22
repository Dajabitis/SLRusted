"""Local-only validation and explicitly approved Discord development notices."""
import argparse
import datetime as dt
import hashlib
import hmac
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


def _public_summary(text, event, env):
    if not isinstance(text, str) or not 1 <= len(text) <= 500:
        return False
    if text != text.strip() or any(not 32 <= ord(ch) <= 126 for ch in text):
        return False
    if not re.search(r"[A-Za-z]", text):
        return False
    if re.search(r"[@<>`]|://|\bwww\.|\b[a-fA-F0-9]{7,}\b", text):
        return False
    # Owner approval is the source of the text; these are extra accidental-leak guards.
    private = [event["ref"], event["ref"].removeprefix("refs/heads/"),
               event["before"], event["after"], env.get("GITHUB_ACTOR", ""),
               env.get("GITHUB_REPOSITORY", "")]
    commits = event["commits"]
    for commit in commits:
        if not isinstance(commit, dict):
            return False
        message = commit.get("message", "")
        if isinstance(message, str):
            private.extend([message, *message.splitlines()])
        private.append(commit.get("id", ""))
        for key in ("author", "committer"):
            who = commit.get(key, {})
            if isinstance(who, dict):
                private.extend(who.get(k, "") for k in ("name", "email", "username"))
    lowered = text.casefold()
    return not any(isinstance(v, str) and len(v.strip()) >= 3
                   and v.strip().casefold() in lowered for v in private)


def canonical(value):
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode("utf-8")


def approval_digest(envelope):
    return hashlib.sha256(canonical(envelope)).hexdigest()


def plan(env, event, timestamp):
    """Return one publishable payload, or None without leaking the reason/data."""
    try:
        if (env.get("GITHUB_EVENT_NAME") != "push"
                or env.get("GITHUB_RUN_ATTEMPT") != "1"
                or env.get("DISCORD_GIT_LOG_ENABLED") != "true"):
            return None
        ref = event["ref"]
        before, head = event["before"], event["after"]
        if (not isinstance(ref, str) or not ref.startswith("refs/heads/")
                or ref != env.get("GITHUB_REF") or head != env.get("GITHUB_SHA")
                or not isinstance(before, str) or not SHA.fullmatch(before)
                or not isinstance(head, str) or not SHA.fullmatch(head)
                or before == head or "0" * 40 in (before, head)
                or any(event.get(k) is not False for k in ("created", "deleted", "forced"))):
            return None
        allowed = _parse(env.get("DISCORD_GIT_LOG_ALLOWED_REFS", "[]"))
        if (not isinstance(allowed, list)
                or not all(isinstance(v, str) and v.startswith("refs/heads/")
                           and not any(ch in v for ch in "*?[]") for v in allowed)
                or ref not in allowed):
            return None
        approval = _parse(env.get("DISCORD_GIT_LOG_APPROVAL", "{}"))
        if (not isinstance(approval, dict) or set(approval) != {"ref", "before", "head", "summary", "webhook_id", "channel_id"}
                or (approval["ref"], approval["before"], approval["head"]) != (ref, before, head)):
            return None
        webhook_id, channel_id = approval["webhook_id"], approval["channel_id"]
        if not isinstance(webhook_id, str) or not SNOWFLAKE.fullmatch(webhook_id) or channel_id != CHANNEL_ID:
            return None
        commits = event["commits"]
        if not isinstance(commits, list) or not 1 <= len(commits) < 2048:
            return None
        if "size" in event and (type(event["size"]) is not int or event["size"] != len(commits)):
            return None
        ids = []
        for commit in commits:
            if (not isinstance(commit, dict) or not isinstance(commit.get("id"), str)
                    or not SHA.fullmatch(commit["id"]) or not isinstance(commit.get("message"), str)):
                return None
            ids.append(commit["id"])
        head_record = event.get("head_commit")
        if (len(set(ids)) != len(ids) or head not in ids or not isinstance(head_record, dict)
                or head_record.get("id") != head
                or head_record.get("message") != commits[ids.index(head)]["message"]):
            return None
        stamp = dt.datetime.fromisoformat(timestamp)
        if stamp.tzinfo != dt.timezone.utc or timestamp != stamp.isoformat(timespec="seconds"):
            return None
        summary = approval["summary"]
        if not _public_summary(summary, event, env):
            return None
        payload = {"allowed_mentions": {"parse": []},
                   "embeds": [{"title": TITLE, "description": summary, "color": 0xC77B42,
                               "fields": [{"name": "Commits", "value": str(len(commits)), "inline": True},
                                          {"name": "Date (UTC)", "value": stamp.date().isoformat(), "inline": True}],
                               "footer": {"text": FOOTER}}]}
        return {"timestamp": timestamp, "webhook_id": webhook_id, "channel_id": channel_id,
                "event_binding": {"ref": ref, "before": before, "head": head}, "payload": payload}
    except (ValueError, KeyError, TypeError, AttributeError):
        return None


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


def admitted_envelope(env, event):
    timestamp = env.get("DISCORD_GIT_LOG_GATE_TIMESTAMP", "")
    envelope = plan(env, event, timestamp)
    if (not envelope or env.get("DISCORD_GIT_LOG_ENV_READY") != "true"
            or not hmac.compare_digest(approval_digest(envelope),
                                       env.get("DISCORD_GIT_LOG_GATE_DIGEST", ""))):
        return None
    return envelope


def approved_test_envelope(env, event):
    """Fixed owner-approved demonstration bound to one explicit Actions run."""
    try:
        if (env.get("GITHUB_EVENT_NAME") != "workflow_dispatch"
                or env.get("GITHUB_RUN_ATTEMPT") != "1"
                or env.get("DISCORD_GIT_LOG_ENABLED", "").casefold() == "true"
                or env.get("DISCORD_GIT_LOG_TEST_ENABLED") != "true"
                or env.get("DISCORD_GIT_LOG_ENV_READY") != "true"
                or not isinstance(event, dict) or event.get("inputs") != {"mode": "live-test"}):
            return None
        run_id, ref = env.get("GITHUB_RUN_ID", ""), env.get("GITHUB_REF", "")
        if not re.fullmatch(r"[1-9][0-9]{0,19}", run_id) or not ref.startswith("refs/heads/"):
            return None
        approval = _parse(env.get("DISCORD_GIT_LOG_TEST_APPROVAL", "{}"))
        if (not isinstance(approval, dict)
                or set(approval) != {"run_id", "ref", "webhook_id", "channel_id", "payload_sha256"}
                or (approval["run_id"], approval["ref"], approval["channel_id"]) != (run_id, ref, CHANNEL_ID)
                or not isinstance(approval["webhook_id"], str)
                or not SNOWFLAKE.fullmatch(approval["webhook_id"])):
            return None
        payload = synthetic()
        if not isinstance(approval["payload_sha256"], str) or not hmac.compare_digest(
                hashlib.sha256(canonical(payload)).hexdigest(), approval["payload_sha256"]):
            return None
        return {"webhook_id": approval["webhook_id"], "channel_id": CHANNEL_ID, "payload": payload}
    except (ValueError, KeyError, TypeError, AttributeError):
        return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=("check", "send", "dry-run", "manual-test"))
    args = parser.parse_args()
    if args.mode == "dry-run":
        print(json.dumps(synthetic(), ensure_ascii=True))
        return 0
    try:
        with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as file:
            event = json.load(file)
        if args.mode == "manual-test":
            envelope = approved_test_envelope(os.environ, event)
            if not envelope:
                print("Manual test not admitted.")
                return 1
            success = deliver(envelope, os.environ.get("DISCORD_GIT_LOG_WEBHOOK", ""))
            print("Manual test delivery confirmed." if success
                  else "Manual test delivery not confirmed; no ambiguous retry.")
            return 0 if success else 1
        if args.mode == "check":
            timestamp = dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds")
            envelope = plan(os.environ, event, timestamp)
            with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as file:
                file.write("approved=" + ("true" if envelope else "false") + "\n")
                if envelope:
                    file.write("digest=" + approval_digest(envelope) + "\n")
                    file.write("timestamp=" + timestamp + "\n")
            print("Public notice eligible." if envelope else "No approved public notice.")
            return 0
        envelope = admitted_envelope(os.environ, event)
        if not envelope:
            print("Delivery not admitted.")
            return 1
        success = deliver(envelope, os.environ.get("DISCORD_GIT_LOG_WEBHOOK", ""))
        print("Public notice delivered." if success else "Delivery not confirmed; no ambiguous retry.")
        return 0 if success else 1
    except Exception:
        print("Notice validation or delivery unavailable.")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
