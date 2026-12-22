"""Offline synthetic tests; no actual secrets or network."""
import copy
import datetime as dt
import json
import unittest
from unittest.mock import Mock
import notice

REF = "refs/heads/main"
BEFORE, HEAD = "1" * 40, "2" * 40
FAKE_WEBHOOK = "https://discord.com/api/webhooks/1234567890123456789/fake-test-token"
WEBHOOK_ID = "1234567890123456789"
MESSAGE_ID = "9876543210123456789"
TODAY = dt.date(2026, 12, 22)
REPO_ID, OWNER_ID = 24680, 13579
RUN_ID = "1003"


def inputs(mode="push"):
    env = {"GITHUB_EVENT_NAME": mode, "GITHUB_RUN_ATTEMPT": "1", "GITHUB_RUN_ID": RUN_ID,
           "GITHUB_REF": REF, "GITHUB_SHA": HEAD, "GITHUB_ACTOR": "private-user", "GITHUB_ACTOR_ID": str(OWNER_ID),
           "GITHUB_REPOSITORY": "private/repository", "DISCORD_GIT_LOG_ENABLED": "true",
           "DISCORD_GIT_LOG_WEBHOOK_ID": WEBHOOK_ID}
    event = {"repository": {"id": REPO_ID, "private": True, "default_branch": "main",
                            "owner": {"id": OWNER_ID, "type": "User"}},
             "ref": REF, "before": BEFORE, "after": HEAD, "created": False,
             "deleted": False, "forced": False, "size": 2,
             "commits": [{"id": "3" * 40, "message": "Improve local checks\nDetailed validation notes",
                          "author": {"name": "Private Author", "email": "internal@example.invalid"}},
                         {"id": HEAD, "message": "Fix game lifecycle"}],
             "head_commit": {"id": HEAD, "message": "Fix game lifecycle"}}
    if mode == "workflow_dispatch":
        env.update(DISCORD_GIT_LOG_ENABLED="false", DISCORD_GIT_LOG_TEST_ENABLED="true")
        event["inputs"] = {"mode": "live-test"}
    return env, event


def history_mock(mode, branch="main"):
    current = {"repository": {"id": REPO_ID}, "workflow_id": 1234, "path": notice.WORKFLOW,
               "head_branch": branch, "head_sha": HEAD, "run_attempt": 1, "actor": {"id": OWNER_ID},
               "id": int(RUN_ID), "event": mode,
               "display_title": "branch-push" if mode == "push" else notice.TEST_KEY}
    rows = [current]
    if mode == "workflow_dispatch":
        rows += [{**current, "id": 1001, "display_title": "live-test", "conclusion": "failure"},
                 {**current, "id": 1002, "display_title": "live-test-v10", "conclusion": "failure"}]
    def get(env, key):
        if key == "runs/" + RUN_ID:
            return current
        if key == "workflows/1234/runs?event=push&branch=" + notice.urllib.parse.quote_plus(branch) + "&per_page=100&head_sha=" + HEAD:
            return {"total_count": len(rows), "workflow_runs": rows}
        if key == "workflows/1234/runs?event=workflow_dispatch&branch=main&per_page=100&page=1":
            return {"total_count": len(rows), "workflow_runs": rows}
        raise ValueError("unavailable")
    return get, rows, current


class NoticeTests(unittest.TestCase):
    def approved(self):
        return notice.push_request(*inputs(), TODAY)

    def test_exact_subjects_no_body_or_metadata(self):
        payload = self.approved()["payload"]
        self.assertEqual(payload["allowed_mentions"], {"parse": []})
        embed = payload["embeds"][0]
        self.assertEqual(embed["description"], "- Improve local checks\n- Fix game lifecycle")
        self.assertEqual(embed["fields"], [{"name": "Branch", "value": "main", "inline": True},
                                           {"name": "Commits", "value": "2", "inline": True},
                                           {"name": "Date (UTC)", "value": "2026-12-22", "inline": True}])
        for private in (BEFORE, HEAD, "Detailed validation notes", "Private Author",
                        "internal@example.invalid", "private-user", "private/repository", FAKE_WEBHOOK):
            self.assertNotIn(private, json.dumps(payload))

    def test_sensitive_subject_and_body_omitted(self):
        for message in ("Notify @everyone", "Send me at somebody@example.invalid", "Use https://example.invalid",
                        "Update D:\\path", "Update foo/bar", "Fix abcdef1234", "Ref refs/heads/another",
                        "Use ghp_example", "Use aB12cD34eF56gH78iJ90", "Update 192.168.0.1",
                        "Update private-user", "Update Private Author", "Fix item\npassword: hidden",
                        "Fix item\n```code```", "Fix item\nhttps://example.invalid", "Fix item\tbad",
                        "Fix item\nconst x = 1", "Use " + ("x" * 32), "X" * 181):
            env, event = inputs()
            event["commits"][0]["message"] = message
            payload = notice.push_request(env, event, TODAY)["payload"]
            self.assertEqual(payload["embeds"][0]["description"],
                             "- Fix game lifecycle\n1 commit subject(s) omitted by privacy or length checks.")
        env, event = inputs()
        for row in event["commits"]:
            row["message"] = "secret message"
        event["head_commit"]["message"] = "secret message"
        self.assertEqual(notice.push_request(env, event, TODAY)["payload"]["embeds"][0]["description"],
                         "2 commit subject(s) omitted by privacy or length checks.")

    def test_long_push_bounded_one_embed_exact_count(self):
        env, event = inputs()
        event["commits"] = [{"id": f"{i:040x}", "message": "Improve behavior " + "word " * 28 + "done"}
                            for i in range(1, 201)]
        event["commits"][-1]["id"] = HEAD
        event["head_commit"] = {**event["commits"][-1]}
        event["size"] = 200
        payload = notice.push_request(env, event, TODAY)["payload"]
        self.assertEqual(len(payload["embeds"]), 1)
        embed = payload["embeds"][0]
        self.assertEqual(embed["fields"][1]["value"], "200")
        self.assertLessEqual(len(embed["description"]), notice.MAX_DESCRIPTION)
        self.assertIn("omitted by privacy or length checks", embed["description"])

    def test_style_variables_and_invalid_values(self):
        env, event = inputs()
        env.update(DISCORD_GIT_LOG_COLOR="#112233", DISCORD_GIT_LOG_TITLE="Project Update",
                   DISCORD_GIT_LOG_FOOTER="Build. Extend. Evolve.")
        embed = notice.push_request(env, event, TODAY)["payload"]["embeds"][0]
        self.assertEqual((embed["title"], embed["color"], embed["footer"]["text"]),
                         ("Project Update", 0x112233, "Build. Extend. Evolve."))
        for key, value in (("DISCORD_GIT_LOG_COLOR", "oops"), ("DISCORD_GIT_LOG_TITLE", "@everyone"),
                           ("DISCORD_GIT_LOG_TITLE", "private-user"), ("DISCORD_GIT_LOG_FOOTER", "password"),
                           ("DISCORD_GIT_LOG_FOOTER", "x" * 101)):
            env, event = inputs(); env[key] = value
            self.assertIsNone(notice.push_request(env, event, TODAY))

    def test_default_off_strict_normal_push_and_malformed(self):
        for key, value in (("GITHUB_REF", "refs/heads/other"), ("GITHUB_RUN_ATTEMPT", "2"),
                           ("DISCORD_GIT_LOG_ENABLED", ""), ("DISCORD_GIT_LOG_ENABLED", "TRUE"),
                           ("DISCORD_GIT_LOG_TEST_ENABLED", "true"), ("DISCORD_GIT_LOG_WEBHOOK_ID", "")):
            env, event = inputs(); env[key] = value
            self.assertIsNone(notice.push_request(env, event, TODAY))
        for key in ("created", "deleted", "forced"):
            env, event = inputs(); event[key] = True
            self.assertIsNone(notice.push_request(env, event, TODAY))
        for changes in ({"size": 3}, {"head_commit": None}, {"head_commit": {"id": HEAD, "message": "wrong"}},
                        {"commits": [{"id": HEAD, "message": "x"}, {"id": HEAD, "message": "x"}]},
                        {"commits": [{"id": HEAD, "message": None}]}):
            env, event = inputs(); event.update(changes)
            self.assertIsNone(notice.push_request(env, event, TODAY))

    def test_safe_nonmain_branch_and_exact_branch_history(self):
        env, event = inputs()
        branch = "feature/physics-fix"
        env["GITHUB_REF"] = event["ref"] = "refs/heads/" + branch
        request = notice.push_request(env, event, TODAY)
        self.assertEqual(request["payload"]["embeds"][0]["fields"][0]["value"], branch)
        get, rows, current = history_mock("push", branch)
        current["path"] = notice.WORKFLOW + "@" + branch
        self.assertTrue(notice.history_admits(env, event, request, get))
        current["head_branch"] = "main"
        self.assertFalse(notice.history_admits(env, event, request, get))
        for ref in ("refs/tags/v1", "refs/heads/private-data", "refs/heads/user@example",
                    "refs/heads/feature/../secret", "refs/heads/feature/abc123def",
                    "refs/heads/private-user", "refs/heads/feature/https://example.invalid",
                    "refs/heads/feature/" + "x"*32, "refs/heads/feature/x\n"):
            env, event = inputs()
            env["GITHUB_REF"] = event["ref"] = ref
            self.assertIsNone(notice.push_request(env, event, TODAY))

    def test_new_branch_creation_requires_explicit_complete_count(self):
        env, event = inputs()
        env["GITHUB_REF"] = event["ref"] = "refs/heads/feature/new"
        event["created"] = True
        event["before"] = "0"*40
        self.assertIsNotNone(notice.push_request(env, event, TODAY))
        del event["size"]
        self.assertIsNone(notice.push_request(env, event, TODAY))
        event["size"] = 1
        self.assertIsNone(notice.push_request(env, event, TODAY))
        event["size"] = 2
        event["forced"] = True
        self.assertIsNone(notice.push_request(env, event, TODAY))

    def test_new_branch_creation_rejects_empty_truncated_and_malformed(self):
        for changes in ({"commits": [], "size": 0}, {"size": True}, {"size": 2048},
                        {"created": "true"}, {"after": "0"*40}, {"deleted": True}):
            env, event = inputs()
            env["GITHUB_REF"] = event["ref"] = "refs/heads/feature/new"
            event.update(created=True, before="0"*40)
            event.update(changes)
            self.assertIsNone(notice.push_request(env, event, TODAY))

    def test_branch_history_refuses_wrong_path_or_same_head_other_branch(self):
        env, event = inputs()
        branch = "release/1.0"
        env["GITHUB_REF"] = event["ref"] = "refs/heads/" + branch
        request = notice.push_request(env, event, TODAY)
        self.assertIsNotNone(request)
        get, rows, current = history_mock("push", branch)
        current["path"] = notice.WORKFLOW + "@" + branch
        self.assertTrue(notice.history_admits(env, event, request, get))
        current["path"] = notice.WORKFLOW + "@main"
        self.assertFalse(notice.history_admits(env, event, request, get))
        current["path"] = notice.WORKFLOW + "@" + branch
        rows[0] = {**current, "head_branch": "another"}
        self.assertFalse(notice.history_admits(env, event, request, get))

    def test_fixed_manual_owner_only_and_exact_style(self):
        env, event = inputs("workflow_dispatch")
        request = notice.manual_request(env, event, TODAY)
        self.assertEqual(request["payload"], notice.synthetic())
        self.assertEqual(request["payload"]["embeds"][0]["fields"][1]["value"], "0")
        self.assertEqual(request["payload"]["embeds"][0]["fields"][0]["value"], "main")
        env.update(DISCORD_GIT_LOG_COLOR="#C77B42", DISCORD_GIT_LOG_TITLE=notice.TITLE,
                   DISCORD_GIT_LOG_FOOTER=notice.FOOTER)
        self.assertIsNotNone(notice.manual_request(env, event, TODAY))
        for key, value in (("GITHUB_ACTOR_ID", "999"), ("GITHUB_REF", "refs/heads/another"),
                           ("DISCORD_GIT_LOG_ENABLED", "true"), ("DISCORD_GIT_LOG_TEST_ENABLED", ""),
                           ("DISCORD_GIT_LOG_COLOR", "#112233"), ("GITHUB_RUN_ATTEMPT", "2")):
            env, event = inputs("workflow_dispatch"); env[key] = value
            self.assertIsNone(notice.manual_request(env, event, TODAY))
        env, event = inputs("workflow_dispatch")
        self.assertIsNone(notice.manual_request(env, event, TODAY+dt.timedelta(days=1)))
        event["inputs"]["message"] = "unapproved"
        self.assertIsNone(notice.manual_request(env, event, TODAY))




    def test_existing_message_diagnostic_exact_shape_and_no_data_leak(self):
        target = {"id": WEBHOOK_ID, "channel_id": notice.CHANNEL_ID,
                  "guild_id": "1584946664811008014", "name": "SLRusted GitHub"}
        actual = {"id": notice.DIAGNOSTIC_MESSAGE_ID, "channel_id": notice.CHANNEL_ID,
                  "webhook_id": WEBHOOK_ID, "content": "", "mentions": [], "mention_roles": [],
                  "mention_everyone": False, "embeds": [{**notice.synthetic()["embeds"][0], "type": "rich"}]}
        get = Mock(side_effect=[target, actual])
        report = notice.message_diagnostic(FAKE_WEBHOOK, WEBHOOK_ID, get)
        self.assertTrue(report["confirmed_by_current_guard"])
        self.assertTrue(report["id_exact"] and report["mentions_empty"])
        self.assertEqual(get.call_count, 2)
        self.assertEqual(get.call_args_list[1].args[0], FAKE_WEBHOOK + "/messages/" + notice.DIAGNOSTIC_MESSAGE_ID)
        for hidden in (FAKE_WEBHOOK, WEBHOOK_ID, notice.DIAGNOSTIC_MESSAGE_ID, notice.TITLE):
            self.assertNotIn(hidden, json.dumps(report))
        actual["embeds"][0]["untrusted-name-value"] = "untrusted-string"
        actual["embeds"][0]["url"] = "https://example.invalid"
        actual["embeds"][0]["fields"][0]["name"] = "wrong"
        report = notice.message_diagnostic(FAKE_WEBHOOK, WEBHOOK_ID, Mock(side_effect=[target, actual]))
        self.assertFalse(report["confirmed_by_current_guard"])
        self.assertFalse(report["fields"][0]["name_exact"])
        self.assertEqual(report["embed_extra_shape"]["known_extra_names"], ["type", "url"])
        self.assertEqual(report["embed_extra_shape"]["unknown_extra_count"], 1)
        for hidden in ("untrusted-name-value", "untrusted-string", "https://example.invalid", "wrong"):
            self.assertNotIn(hidden, json.dumps(report))

    def test_message_diagnostic_target_denial_and_owner_gate(self):
        get = Mock(return_value={"id": WEBHOOK_ID, "channel_id": "wrong"})
        report = notice.message_diagnostic(FAKE_WEBHOOK, WEBHOOK_ID, get)
        self.assertFalse(report["message_get_attempted"])
        get.assert_called_once()
        env, event = inputs("workflow_dispatch")
        env.update(DISCORD_GIT_LOG_DIAGNOSTIC_ENABLED="true", DISCORD_GIT_LOG_TEST_ENABLED="false")
        event["inputs"] = {"mode": "message-diagnostic"}
        self.assertTrue(notice.message_diagnostic_admitted(env, event))
        for key, value in (("GITHUB_ACTOR_ID", "999"), ("DISCORD_GIT_LOG_ENABLED", "true"),
                           ("DISCORD_GIT_LOG_TEST_ENABLED", "true"), ("GITHUB_RUN_ATTEMPT", "2")):
            self.assertFalse(notice.message_diagnostic_admitted(dict(env, **{key: value}), event))

    def test_unique_push_history_and_prior_attempt(self):
        env, event = inputs(); request = self.approved()
        get, rows, current = history_mock("push")
        self.assertTrue(notice.history_admits(env, event, request, get))
        current["path"] = notice.WORKFLOW + "@main"
        self.assertTrue(notice.history_admits(env, event, request, get))
        rows.append({**current, "id": 1001, "conclusion": "failure"})
        self.assertFalse(notice.history_admits(env, event, request, get))
        rows.pop()
        current["run_attempt"] = 2
        self.assertFalse(notice.history_admits(env, event, request, get))
        self.assertFalse(notice.history_admits(env, event, request, Mock(side_effect=OSError())))

    def test_separate_test_key_historical_failed_original_and_duplicate(self):
        env, event = inputs("workflow_dispatch"); request = notice.manual_request(env, event, TODAY)
        get, rows, current = history_mock("workflow_dispatch")
        self.assertTrue(notice.history_admits(env, event, request, get))
        rows.append({**current, "id": 1004, "conclusion": "failure"})
        self.assertFalse(notice.history_admits(env, event, request, get))
        rows.pop()
        def incomplete(env, key):
            result = get(env, key)
            if "workflows/" in key:
                result["total_count"] += 1
            return result
        self.assertFalse(notice.history_admits(env, event, request, incomplete))
        current["path"] = notice.WORKFLOW + "@other"
        self.assertFalse(notice.history_admits(env, event, request, get))

    def test_preflight_webhook_target_mismatch_denied(self):
        request = self.approved()
        target = {"id": WEBHOOK_ID, "channel_id": notice.CHANNEL_ID, "guild_id": "1584946664811008014", "name": "SLRusted GitHub"}
        get = Mock(return_value=target)
        self.assertTrue(notice.target_matches(request, FAKE_WEBHOOK, get))
        get.assert_called_once_with(FAKE_WEBHOOK)
        for key, value in (("id", MESSAGE_ID), ("channel_id", MESSAGE_ID), ("guild_id", MESSAGE_ID), ("name", "other")):
            self.assertFalse(notice.target_matches(request, FAKE_WEBHOOK, Mock(return_value={**target, key:value})))
        self.assertFalse(notice.target_matches(request, FAKE_WEBHOOK, Mock(side_effect=OSError())))

    def reply(self):
        return {"id": MESSAGE_ID, "channel_id": notice.CHANNEL_ID, "webhook_id": WEBHOOK_ID,
                "content": "", "embeds": [{**self.approved()["payload"]["embeds"][0], "type": "rich"}]}

    def reply_bytes(self):
        return json.dumps(self.reply()).encode()

    def test_one_success_mock(self):
        post = Mock(return_value=(200, None, self.reply_bytes()))
        sleep = Mock()
        self.assertTrue(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=sleep))
        post.assert_called_once()
        sleep.assert_not_called()
        url, body = post.call_args.args
        self.assertEqual(json.loads(body), self.approved()["payload"])
        self.assertNotIn(FAKE_WEBHOOK.encode(), body)

    def test_explicit_429_at_most_one_retry_same_bytes(self):
        post = Mock(side_effect=[(429, "0.5", b""), (200, None, self.reply_bytes())])
        sleep = Mock()
        self.assertTrue(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=sleep))
        self.assertEqual(post.call_count, 2)
        self.assertEqual(post.call_args_list[0], post.call_args_list[1])
        sleep.assert_called_once_with(0.5)
        post = Mock(return_value=(429, "0", b""))
        self.assertFalse(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=Mock()))
        self.assertEqual(post.call_count, 2)

    def test_ambiguous_network_or_server_failure_not_retried(self):
        for result in ((None, None, b""), (500, None, b""), (302, None, b""), (400, None, b""), (429, "11", b""),
                       (429, None, b""), (429, "nan", b""), (204, None, b"")):
            post, sleep = Mock(return_value=result), Mock()
            self.assertFalse(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=sleep))
            post.assert_called_once()
            sleep.assert_not_called()
        post = Mock(side_effect=TimeoutError())
        self.assertFalse(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=Mock()))
        post.assert_called_once()

    def test_unconfirmed_reply_no_retry_and_no_success(self):
        variants = [b"", b"not-json", b"x" * (notice.MAX_REPLY + 1)]
        for field, value in (("id", "invalid"), ("channel_id", MESSAGE_ID), ("webhook_id", MESSAGE_ID),
                             ("content", "extra")):
            reply = self.reply()
            reply[field] = value
            variants.append(json.dumps(reply).encode())
        for field, value in (("description", "changed"), ("footer", {"text": "wrong"}),
                             ("color", 0), ("url", "https://example.invalid"),
                             ("fields", [{"name": "Commits", "value": "999"}])):
            reply = self.reply()
            reply["embeds"][0][field] = value
            variants.append(json.dumps(reply).encode())
        for body in variants:
            post, sleep = Mock(return_value=(200, None, body)), Mock()
            self.assertFalse(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post, sleep=sleep))
            post.assert_called_once()
            sleep.assert_not_called()

    def test_bad_webhook_or_exact_secret_text_never_sent(self):
        for url in ("", "http://discord.com/api/webhooks/123/a", "https://example.invalid/api/webhooks/123/a",
                    FAKE_WEBHOOK + "?thread_id=1", FAKE_WEBHOOK + "\n",
                    FAKE_WEBHOOK.replace(WEBHOOK_ID, MESSAGE_ID)):
            post = Mock()
            self.assertFalse(notice.deliver(self.approved(), url, post=post, sleep=Mock()))
            post.assert_not_called()
        payload = copy.deepcopy(self.approved())
        payload["payload"]["embeds"][0]["description"] = "fake-test-token"
        post = Mock()
        self.assertFalse(notice.deliver(payload, FAKE_WEBHOOK, post=post, sleep=Mock()))
        post.assert_not_called()


if __name__ == "__main__":
    unittest.main(verbosity=2)
