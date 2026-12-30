"""Offline synthetic tests; no actual secrets or network."""
import copy
import datetime as dt
import json
import io
import unittest
from contextlib import redirect_stdout
from unittest.mock import Mock, mock_open, patch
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

    def public_beta_inputs(self):
        env, event = inputs()
        env.update(GITHUB_REPOSITORY=notice.PUBLIC_BETA_REPO,
                   GITHUB_REF=notice.PUBLIC_BETA_REF,
                   GITHUB_ACTOR_ID=str(notice.PUBLIC_BETA_OWNER_ID))
        event["repository"].update(id=notice.PUBLIC_BETA_REPO_ID,
                                   full_name=notice.PUBLIC_BETA_REPO, private=False,
                                   owner={"id": notice.PUBLIC_BETA_OWNER_ID, "type": "User"})
        event["ref"] = notice.PUBLIC_BETA_REF
        return env, event

    def test_public_beta_summary_contains_only_fixed_public_metadata(self):
        env, event = self.public_beta_inputs()
        event["commits"][0]["message"] = "@everyone private history https://example.invalid"
        env["DISCORD_GIT_LOG_TITLE"] = "Private style text"
        request = notice.public_beta_request(env, event, TODAY)
        self.assertIsNotNone(request)
        self.assertIsNone(notice.push_request(env, event, TODAY))
        payload = request["payload"]
        self.assertEqual(payload["allowed_mentions"], {"parse": []})
        embed = payload["embeds"][0]
        self.assertEqual(embed["description"], "Public beta source update. " + notice.PUBLIC_BETA_LINK)
        self.assertEqual(embed["title"], notice.TITLE)
        self.assertEqual(embed["fields"][0]["value"], "beta")
        self.assertEqual(embed["fields"][1]["value"], "2")
        encoded = json.dumps(payload)
        for forbidden in ("@everyone", "private history", "example.invalid", "Private Author",
                          "Private style text", BEFORE, HEAD):
            self.assertNotIn(forbidden, encoded)

    def test_public_beta_rejects_other_repos_nonowner_and_ambiguous_events(self):
        for key, value in (("GITHUB_REPOSITORY", "other/repo"), ("GITHUB_REF", "refs/heads/main"),
                           ("GITHUB_ACTOR_ID", "123"), ("GITHUB_RUN_ATTEMPT", "2"),
                           ("DISCORD_GIT_LOG_ENABLED", "false"), ("DISCORD_GIT_LOG_TEST_ENABLED", "true")):
            env, event = self.public_beta_inputs(); env[key] = value
            self.assertIsNone(notice.public_beta_request(env, event, TODAY))
        for key, value in (("created", True), ("deleted", True), ("forced", True),
                           ("before", "0" * 40), ("size", 3), ("head_commit", None),
                           ("ref", "refs/heads/main"), ("commits", [{"id": HEAD}, {"id": HEAD}])):
            env, event = self.public_beta_inputs(); event[key] = value
            self.assertIsNone(notice.public_beta_request(env, event, TODAY))
        for key, value in (("id", 123), ("full_name", "other/repo"), ("private", True)):
            env, event = self.public_beta_inputs(); event["repository"][key] = value
            self.assertIsNone(notice.public_beta_request(env, event, TODAY))

    def test_public_beta_history_rechecks_public_repo_and_rejects_duplicate(self):
        env, event = self.public_beta_inputs()
        request = notice.public_beta_request(env, event, TODAY)
        get, rows, current = history_mock("push", "beta")
        current["repository"] = {"id": notice.PUBLIC_BETA_REPO_ID,
                                 "full_name": notice.PUBLIC_BETA_REPO, "private": False}
        current["actor"]["id"] = notice.PUBLIC_BETA_OWNER_ID
        self.assertTrue(notice.public_beta_history_admits(env, event, request, get))
        current["repository"]["private"] = True
        self.assertFalse(notice.public_beta_history_admits(env, event, request, get))
        current["repository"]["private"] = False
        rows.append({**current, "id": 1004})
        self.assertFalse(notice.public_beta_history_admits(env, event, request, get))

    def test_public_beta_main_never_contacts_webhook_for_bad_event(self):
        env, event = self.public_beta_inputs()
        env["GITHUB_EVENT_PATH"] = "synthetic-event.json"
        event["forced"] = True
        with patch.dict(notice.os.environ, env, clear=True), \
                patch("sys.argv", ["notice.py", "public-beta-notice"]), \
                patch("builtins.open", mock_open(read_data=json.dumps(event))), \
                patch.object(notice, "public_beta_history_admits") as history, \
                patch.object(notice, "target_matches") as target, \
                patch.object(notice, "deliver") as delivery, redirect_stdout(io.StringIO()) as out:
            self.assertEqual(notice.main(), 1)
            history.assert_not_called(); target.assert_not_called(); delivery.assert_not_called()
            self.assertEqual(out.getvalue(), "Notice not admitted.\n")

    def test_public_repository_never_delivers_notice(self):
        for created in (False, True):
            env, event = inputs()
            event["repository"]["private"] = False
            env["GITHUB_REF"] = event["ref"] = "refs/heads/beta"
            env["GITHUB_EVENT_PATH"] = "synthetic-event.json"
            if created:
                event.update(created=True, before="0" * 40)
            with self.subTest(created=created), patch.dict(notice.os.environ, env, clear=True), \
                    patch("sys.argv", ["notice.py", "push-notice"]), \
                    patch("builtins.open", mock_open(read_data=json.dumps(event))), \
                    patch.object(notice, "history_admits") as history, \
                    patch.object(notice, "target_matches") as target, \
                    patch.object(notice, "deliver") as delivery, redirect_stdout(io.StringIO()) as out:
                self.assertEqual(notice.main(), 1)
                self.assertEqual(out.getvalue(), "Notice not admitted.\n")
                history.assert_not_called()
                target.assert_not_called()
                delivery.assert_not_called()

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

    def test_new_branch_creation_never_admits_commit_history(self):
        env, event = inputs()
        env["GITHUB_REF"] = event["ref"] = "refs/heads/feature/new"
        event["created"] = True
        event["before"] = "0"*40
        self.assertIsNone(notice.push_request(env, event, TODAY))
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

    def test_final_calendar_date_branch_suffix_admitted(self):
        for branch in ("integration/sem-final-fdd-verified-20261224", "fix/physics-20240229"):
            with self.subTest(branch=branch):
                env, event = inputs()
                env["GITHUB_REF"] = event["ref"] = "refs/heads/" + branch
                request = notice.push_request(env, event, TODAY)
                self.assertIsNotNone(request)
                self.assertEqual(request["payload"]["embeds"][0]["fields"][0]["value"], branch)
                get, _, current = history_mock("push", branch)
                self.assertTrue(notice.history_admits(env, event, request, get))
                current["head_branch"] = "main"
                self.assertFalse(notice.history_admits(env, event, request, get))
                event["created"] = True
                event["before"] = "0" * 40
                self.assertIsNone(notice.push_request(env, event, TODAY))
                del event["size"]
                self.assertIsNone(notice.push_request(env, event, TODAY))
        # The narrow branch exception must not change the subject filter.
        self.assertIsNone(notice._safe_subject("Update 20261224", set()))

    def test_created_branch_cli_skips_without_history_or_delivery(self):
        branch = "integration/sem-provisional-managed-devtools-20261225"
        for size in (None, 0, 2, 2048):
            env, event = inputs()
            env["GITHUB_REF"] = event["ref"] = "refs/heads/" + branch
            env["GITHUB_EVENT_PATH"] = "synthetic-event.json"
            event.update(created=True, before="0" * 40)
            if size is None:
                del event["size"]
            elif size == 0:
                event.update(commits=[], size=0, head_commit=None)
            elif size == 2048:
                event["commits"] = [{"id": f"{i + 10:040x}", "message": "Old private history"}
                                    for i in range(2047)] + [event["head_commit"]]
                event["size"] = size
            with self.subTest(size=size), patch.dict(notice.os.environ, env, clear=True), \
                    patch("sys.argv", ["notice.py", "push-notice"]), \
                    patch("builtins.open", mock_open(read_data=json.dumps(event))), \
                    patch.object(notice, "history_admits") as history, \
                    patch.object(notice, "target_matches") as target, \
                    patch.object(notice, "deliver") as delivery, redirect_stdout(io.StringIO()) as out:
                self.assertEqual(notice.main(), 0)
                self.assertEqual(out.getvalue(), "Notice skipped: new branch history range is unverified.\n")
                history.assert_not_called(); target.assert_not_called(); delivery.assert_not_called()
                self.assertNotIn("Old private history", out.getvalue())

    def test_created_branch_malformed_does_not_get_skip_success(self):
        for changes in ({"before": BEFORE}, {"after": "0" * 40}, {"deleted": True}, {"forced": True},
                        {"created": "true"}, {"ref": "refs/tags/new"}, {"commits": None},
                        {"commits": [{}]}, {"commits": [{"id": HEAD, "message": None}]},
                        {"commits": [{"id": HEAD, "message": "safe"}] * 2},
                        {"head_commit": []}, {"head_commit": {"id": BEFORE, "message": "wrong head"}},
                        {"size": True}, {"size": -1}, {"size": 0}, {"size": 1}):
            env, event = inputs()
            env["GITHUB_REF"] = event["ref"] = "refs/heads/feature/new"
            env["GITHUB_EVENT_PATH"] = "synthetic-event.json"
            event.update(created=True, before="0" * 40)
            event.update(changes)
            with self.subTest(changes=changes), patch.dict(notice.os.environ, env, clear=True), \
                    patch("sys.argv", ["notice.py", "push-notice"]), \
                    patch("builtins.open", mock_open(read_data=json.dumps(event))), \
                    patch.object(notice, "history_admits") as history, \
                    patch.object(notice, "target_matches") as target, \
                    patch.object(notice, "deliver") as delivery, redirect_stdout(io.StringIO()) as out:
                self.assertEqual(notice.main(), 1)
                self.assertEqual(out.getvalue(), "Notice not admitted.\n")
                history.assert_not_called(); target.assert_not_called(); delivery.assert_not_called()

    def test_exact_long_provisional_branch_only_for_normal_push(self):
        branch = "integration/sem-provisional-managed-devtools-20261225"
        env, event = inputs()
        env["GITHUB_REF"] = event["ref"] = "refs/heads/" + branch
        request = notice.push_request(env, event, TODAY)
        self.assertIsNotNone(request)
        self.assertEqual(request["payload"]["embeds"][0]["fields"][0]["value"], branch)
        get, rows, current = history_mock("push", branch)
        current["path"] = notice.WORKFLOW + "@" + branch
        self.assertTrue(notice.history_admits(env, event, request, get))
        rows.append({**current, "id": 1004})
        self.assertFalse(notice.history_admits(env, event, request, get))
        env["GITHUB_ACTOR"] = "provisional"
        self.assertIsNone(notice.push_request(env, event, TODAY))
        env["GITHUB_ACTOR"] = "private-user"
        event.update(created=True, before="0" * 40)
        self.assertIsNone(notice.push_request(env, event, TODAY))
        for other in (branch + "x", branch.replace("20261225", "20261226"),
                      branch.replace("devtools", "credentials"), branch.replace("integration", "fix")):
            env, event = inputs()
            env["GITHUB_REF"] = event["ref"] = "refs/heads/" + other
            self.assertIsNone(notice.push_request(env, event, TODAY))
        self.assertIsNone(notice._safe_subject("Update sem-provisional-managed-devtools", set()))

    def test_date_exception_retains_branch_privacy_and_structure(self):
        for branch in (
                "fix/physics-20260229", "fix/physics-20261301", "fix/physics-20260431",
                "fix/physics-20260000", "fix/20261224", "fix/physics-20261224/extra",
                "fix/physics-20261224-20261225", "fix/issue42-20261224", "fix/deadbeef-20261224",
                "fix/abcdef1234", "fix/abcdefghijklmno-long-stem-20261224",
                "fix/private-notes-20261224", "fix/internal-notes-20261224", "fix/api-key-20261224",
                "fix/credential-check-20261224", "fix/ghp_example-20261224", "fix/../physics-20261224",
                "fix/physics@everyone-20261224", "fix/PRIVATE-notes-20261224", "fix/unsafe.-20261224",
                "integration/sem-nextgen-private-final-20261225",
                "integration/sem-nextgen-private-final-20261224-extra",
                "integration/sem-nextgen-private-final-20261224/extra",
                "integration/sem-nextgen-private-final-20261224/abcdef1234",
                "integration/sem-nextgen-private-final-20261224/ghp_example",
                "integration/sem-nextgen-PRIVATE-final-20261224",
                "fix/sem-nextgen-private-final-20261224",
                "integration/sem-nextgen-private-final-20260230"):
            with self.subTest(branch=branch):
                env, event = inputs()
                env["GITHUB_REF"] = event["ref"] = "refs/heads/" + branch
                self.assertIsNone(notice.push_request(env, event, TODAY))
        env, event = inputs()
        env["GITHUB_ACTOR"] = "physics"
        env["GITHUB_REF"] = event["ref"] = "refs/heads/fix/physics-20261224"
        self.assertIsNone(notice.push_request(env, event, TODAY))

    def test_explicit_private_runtime_branch_only(self):
        branch = "integration/sem-nextgen-private-final-20261224"
        env, event = inputs()
        env["GITHUB_REF"] = event["ref"] = "refs/heads/" + branch
        request = notice.push_request(env, event, TODAY)
        self.assertIsNotNone(request)
        self.assertEqual(request["payload"]["embeds"][0]["fields"][0]["value"], branch)
        self.assertEqual(request["payload"]["allowed_mentions"], {"parse": []})
        get, rows, current = history_mock("push", branch)
        current["path"] = notice.WORKFLOW + "@" + branch
        self.assertTrue(notice.history_admits(env, event, request, get))
        rows.append({**current, "id": 1001, "conclusion": "failure"})
        self.assertFalse(notice.history_admits(env, event, request, get))
        self.assertIsNone(notice._safe_subject("Update private runtime", set()))
        env["GITHUB_ACTOR"] = "nextgen"
        self.assertIsNone(notice.push_request(env, event, TODAY))
        env, event = inputs()
        env["GITHUB_REF"] = "refs/heads/" + branch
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

    def test_discord_response_metadata_does_not_invalidate_exact_embed(self):
        reply = self.reply()
        reply["embeds"][0]["server_metadata"] = 1
        reply.update(mentions=[], mention_roles=[], mention_everyone=False, attachments=[], components=[])
        post = Mock(return_value=(200, None, json.dumps(reply).encode()))
        self.assertTrue(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post))
        post.assert_called_once()
        for field, value in (("mentions", [{"id": MESSAGE_ID}]), ("mention_roles", [MESSAGE_ID]),
                             ("mention_everyone", True), ("mention_channels", [MESSAGE_ID]),
                             ("attachments", [{"id": MESSAGE_ID}]), ("components", [{}])):
            bad = copy.deepcopy(reply)
            bad[field] = value
            post = Mock(return_value=(200, None, json.dumps(bad).encode()))
            self.assertFalse(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post))
            post.assert_called_once()
        for field in ("url", "timestamp", "image", "thumbnail", "video", "audio", "provider", "author", "components"):
            bad = copy.deepcopy(reply)
            bad["embeds"][0][field] = "unexpected"
            post = Mock(return_value=(200, None, json.dumps(bad).encode()))
            self.assertFalse(notice.deliver(self.approved(), FAKE_WEBHOOK, post=post))
            post.assert_called_once()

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
