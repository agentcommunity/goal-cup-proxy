"""Tests of the test pad's own hands (PRD-12 "Automated tests", ledger B10): key files, the push token, no key
value in any argument or file the pad builds (an env key launch included), the pane replacement, cleanup and
check.py's crash rows. No network; gate fast runs python3.11 -m unittest discover -s scripts/pad -p 'test_*.py'.
"""
import base64
import contextlib
import glob
import importlib.machinery
import importlib.util
import io
import json
import os
import shutil
import subprocess
import tarfile
import tempfile
import threading
import time
import types
import unittest
import urllib.parse
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))


def load(name, file):
    loader = importlib.machinery.SourceFileLoader(name, os.path.join(HERE, file))
    mod = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(mod)
    return mod


pad, check, padrun = load("pad", "pad"), load("padcheck", "check.py"), load("padrun", "pad-run")

SENTINEL = "sk-ant-PADSENTINEL-9f3c1e"
PADCFG = {"keys": {"claude": "CLAUDE_API_KEY", "gateway": "AI_GATEWAY_API_KEY", "cf": "CLOUDFLARE_API_TOKEN"}}
BASE = {"harness": "claude-code-cli", "key": "claude", "mode": "cycle"}


def evaluate(files):
    """check.py's row for a run folder holding these JSON (or JSONL, for a name ending in l) files."""
    with tempfile.TemporaryDirectory() as run:
        for name, doc in files.items():
            os.makedirs(os.path.dirname(os.path.join(run, name)), exist_ok=True)
            with open(os.path.join(run, name), "w") as f:
                f.write("\n".join(map(json.dumps, doc)) if name.endswith("l") else json.dumps(doc))
        return check.evaluate(run)


def key_file(folder, mode=0o600, value=SENTINEL):
    path = os.path.join(folder, "claude")
    with open(path, "w") as f:
        f.write(value)
    os.chmod(path, mode)
    return path


def setUpModule():  # tests that walk a staging run get a fake address; nothing here is a real host
    patcher = mock.patch.dict(os.environ, {"PAD_STAGING_URL": "https://fake-staging.invalid"})
    patcher.start()
    unittest.addModuleCleanup(patcher.stop)


class StagingUrl(unittest.TestCase):
    def url(self, v):
        env = {k: x for k, x in os.environ.items() if k != "PAD_STAGING_URL"}
        with mock.patch.dict(os.environ, env, clear=True), mock.patch.dict(os.environ, {"PAD_STAGING_URL": v} if v else {}):
            return pad.staging_url()

    def test_unset_refuses(self):
        with self.assertRaises(pad.Usage):
            self.url("")

    def test_production_looking_host_refused(self):
        with self.assertRaises(pad.Usage):
            self.url("https://goalcup-ingest.example.workers.dev")

    def test_staging_host_accepted(self):
        self.assertEqual(self.url("https://goalcup-ingest-staging.example.workers.dev"), "https://goalcup-ingest-staging.example.workers.dev")

    def test_unset_names_the_setting(self):
        with self.assertRaisesRegex(pad.Usage, "PAD_STAGING_URL.*staging_url"):
            self.url("")

    def test_settings_file_value_wins(self):
        with mock.patch.dict(os.environ, {"PAD_STAGING_URL": "https://other-staging.example.dev"}):
            self.assertEqual(pad.staging_url({"staging_url": "https://pad-staging.example.dev/x?y"}), "https://pad-staging.example.dev")

    def test_userinfo_does_not_hide_the_host(self):
        with self.assertRaises(pad.Usage):
            self.url("https://staging@goalcup-ingest.example.workers.dev")

    def test_local_and_off_need_no_variable(self):
        env = {k: x for k, x in os.environ.items() if k != "PAD_STAGING_URL"}
        with mock.patch.dict(os.environ, env, clear=True):
            self.assertEqual(pad.server_url("local"), "http://127.0.0.1:8787")
            self.assertIsNone(pad.server_url("off"))


class KeyFiles(unittest.TestCase):
    def setUp(self):
        self.out, self.repo = (self.enterContext(tempfile.TemporaryDirectory()) for _ in range(2))

    def test_key_file_rules(self):
        pad.check_key_file(key_file(self.out), self.repo)
        link = os.path.join(self.out, "link")
        os.symlink(key_file(self.out), link)
        for path in (key_file(self.out, 0o644), link, key_file(self.repo)):
            with self.assertRaises(pad.Refused, msg=path):
                pad.check_key_file(path, self.repo)

    def test_missing_key_file_says_not_found(self):
        path = os.path.join(self.out, "claude")
        with self.assertRaises(pad.Refused) as e:
            pad.check_key_file(path, self.repo)
        self.assertEqual(str(e.exception), "key file not found: " + path)

    def test_push_token_rule(self):
        for value in ("gho_abc", "ghp_abc", "GH_TOKEN=ghp_abc", " ghp_abc", "GH_TOKEN= ghp_abc",
                      "﻿ghp_abc", "github_pat_a\ngithub_pat_b", "github_pat_a b"):
            with self.assertRaises(pad.Refused, msg=repr(value)):
                pad.check_push_token(key_file(self.out, value=value), self.repo)
        for value in ("github_pat_abc", "GH_TOKEN=github_pat_abc\n"):
            pad.check_push_token(key_file(self.out, value=value), self.repo)


class Settings(unittest.TestCase):
    def test_only_model_keys_enter_a_box(self):
        with self.assertRaises(pad.Usage):
            pad.load_settings(dict(BASE, key="cf"), PADCFG)


class RowOverrides(unittest.TestCase):
    """Wave 1: a row may set cap_usd, box_extra_minutes and box_vcpus; pad.toml stays the default."""

    def test_row_values_replace_pad_toml(self):
        s = pad.load_settings(dict(BASE, cap_usd=3, box_extra_minutes=10, box_vcpus=2), PADCFG)
        got = pad.row_pad(s, dict(PADCFG, cap_usd=10, box_extra_minutes=30, box_vcpus=4))
        self.assertEqual((got["cap_usd"], got["box_extra_minutes"], got["box_vcpus"]), (3, 10, 2))
        self.assertEqual(got["keys"], PADCFG["keys"])

    def test_absent_keeps_pad_toml(self):
        s = pad.load_settings(dict(BASE), PADCFG)
        self.assertEqual(pad.row_pad(s, dict(PADCFG, cap_usd=10))["cap_usd"], 10)

    def test_bad_values_are_usage(self):
        for k, v in (("cap_usd", 0), ("cap_usd", "3"), ("cap_usd", True), ("box_vcpus", 3), ("box_vcpus", 2.5),
                     ("box_extra_minutes", -1), ("box_extra_minutes", 2.5)):
            with self.assertRaises(pad.Usage, msg=(k, v)):
                pad.load_settings(dict(BASE, **{k: v}), PADCFG)

    def test_main_passes_row_values_to_every_run(self):
        d = self.enterContext(tempfile.TemporaryDirectory())
        f = os.path.join(d, "s.toml")
        with open(f, "w") as fh:
            fh.write('harness = "codex-cli"\nkey = "openai"\nmode = "micro"\ncase = "all"\ncap_usd = 3\nbox_vcpus = 2\nbuild = "%s"\n' % d)
        executables(d, *pad.BINS)
        seen = []
        with mock.patch.object(pad, "run_all", lambda s, p, h, o, c: seen.append((p, c)) or [("PASS", "")] * len(c)):
            pad.main(["pad", f])
        p, cases = seen[0]
        self.assertEqual((p["cap_usd"], p["box_vcpus"]), (3, 2))
        self.assertEqual([c for c, _ in cases], ["direct", "gateway", "dodger"])

    def test_staging_without_address_is_usage_before_any_run(self):
        d = self.enterContext(tempfile.TemporaryDirectory())
        f = os.path.join(d, "s.toml")
        with open(f, "w") as fh:
            fh.write('harness = "codex-cli"\nkey = "openai"\nmode = "full"\n')
        env = {k: x for k, x in os.environ.items() if k != "PAD_STAGING_URL"}
        err = io.StringIO()
        with mock.patch.dict(os.environ, env, clear=True), mock.patch.object(pad, "run_all", side_effect=AssertionError("ran")), \
                mock.patch("sys.stderr", err):
            self.assertEqual(pad.main(["pad", f]), 2)
        self.assertIn("PAD_STAGING_URL", err.getvalue())

    def test_mini_template_loads(self):
        s = pad.load_settings(pad.read_toml(os.path.join(HERE, "runs", "mini.toml")), pad.read_toml(os.path.join(HERE, "pad.toml")))
        self.assertEqual((s["mode"], s["minutes"], s["server"], s["steps"], s["cap_usd"]), ("micro", 10, "staging", ["keep-going"], 3))


class NotVerified(unittest.TestCase):
    """A stated reason means nothing runs, exit 3, and the table shows that reason."""

    def test_stated_reason_exits_3_before_any_box(self):
        d = self.enterContext(tempfile.TemporaryDirectory())
        f = os.path.join(d, "s.toml")
        with open(f, "w") as fh:
            fh.write('harness = "amp-cli"\nkey = "none"\nmode = "cycle"\n')
        with mock.patch.object(subprocess, "run", side_effect=AssertionError("started a box")):
            self.assertEqual(pad.main(["pad", f]), 3)

    def test_table_shows_the_reason_over_old_rows(self):
        tbl = load("padtable", "table")
        row = {"connector": "amp-cli", "case": "direct", "mode": "full", "result": "FAIL"}
        self.assertEqual(tbl.tier_for("amp-cli", [row]), ("not verified", "", "", "no key"))


class CrushInitQuestion(unittest.TestCase):
    def test_crush_answers_the_initialize_question_before_the_prompt(self):  # S2: 0.99.0 stopped at "Would you like to initialize this project?"
        h = pad.read_toml(os.path.join(HERE, "harnesses", "crush-cli.toml"))
        self.assertEqual(h.get("pre_keys"), "n")
        self.assertIn("initialize this project", h.get("ready_text", ""))  # the key is sent only when the dialog is on screen


class SealPaneFallback(unittest.TestCase):
    def test_end_screen_requests_from_the_newest_seal_pane_when_the_seal_gave_no_padstep(self):
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, "watch"))
            for name, text in (("pane-s2.txt", "7 requests to model hosts written: a"), ("pane-s5.txt", "x\n42 requests to model hosts written: b"),
                               ("pane-w9.txt", "99 requests to model hosts written")):
                with open(os.path.join(d, "watch", name), "w") as f:
                    f.write(text)
            self.assertEqual(pad.end_screen_from_panes(d), 42)
        with tempfile.TemporaryDirectory() as d:
            self.assertIsNone(pad.end_screen_from_panes(d))


class ExecRetry(unittest.TestCase):
    """An `sbx exec` that fails in transport with no PADSTEP line: the box is asked whether the attempt began; only if not is it sent again."""

    def box(self, outs, step="look"):
        run = object.__new__(pad.Run)
        run.s, run.name, run.meta, run.logged, run.n, run.verbs = {"where": "sandbox"}, "pad-x", {}, [], 0, []
        run.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, run.tmp, True)
        run.log = run.logged.append

        def sbx(verb, *args, limit=None, name=None, env=None):
            out, err = outs[run.n]
            run.n += 1
            run.verbs.append(open(args[args.index("--script") + 1]).read())
            return subprocess.CompletedProcess([verb], 0, out, err)
        run.sbx = sbx
        with mock.patch.object(pad.time, "sleep") as sleep:
            got = run.box(step, 60)
        return run, got, sleep

    FAIL, STEP, NONE = ("", "sbx exec: fetch failed"), ('PADSTEP {"result": "ok", "saw": ""}\n', ""), ("PADNONE\n", "")

    def test_never_began_is_sent_again(self):
        run, got, sleep = self.box([self.FAIL, self.NONE, self.STEP])
        self.assertEqual((got[0], run.n), ("ok", 3))
        self.assertTrue([ln for ln in run.logged if "never began" in ln])
        sleep.assert_called_once_with(5)
        self.assertEqual(run.verbs[0], run.verbs[2])  # the same attempt id and step

    def test_a_kill_whose_response_was_lost_is_not_sent_again_and_its_result_is_read(self):
        done = ('PADSTEP {"result": "ok", "saw": "killed"}\n', "")
        run, got, _ = self.box([self.FAIL, done], "kill-recorder@30")
        self.assertEqual((got[:2], run.n), (("ok", "killed"), 2))
        self.assertIn("kill-recorder@30", run.verbs[0])
        self.assertNotIn("kill-recorder", run.verbs[1])  # the second call only asks

    def test_a_kill_that_began_and_cannot_be_read_is_an_error_not_a_second_kill(self):
        run, got, _ = self.box([self.FAIL] + [("PADBEGUN\n", "")] * 8, "kill-recorder@30")
        self.assertEqual(got[0], "error")
        self.assertEqual(run.n, 9)  # one kill, eight questions

    def test_a_step_that_printed_a_line_is_not_asked_about(self):
        run, got, _ = self.box([('PADSTEP {"result": "ok", "saw": ""}\n', "sbx exec: fetch failed")])
        self.assertEqual((got[0], run.n), ("ok", 1))

    def test_three_attempts_at_most(self):
        run, got, _ = self.box([self.FAIL, self.NONE, self.FAIL, self.NONE, self.FAIL])
        self.assertEqual((got[0], run.n), ("error", 5))

    def test_a_partial_result_file_is_not_a_result(self):
        half = ('PADSTEP {"result": "ok", "sa\n', "")
        run, got, _ = self.box([self.FAIL] + [half] * 8, "kill-recorder@30")
        self.assertEqual(got[0], "error")
        self.assertEqual(run.n, 9)  # one kill, eight questions, never a second kill


class KillLimits(unittest.TestCase):
    """The kill waits up to 5 min for work and a quiet kill's recovery up to 4 min (pad-run): the step limits hold both."""

    def test_the_step_limits_cover_the_kill_and_recovery_waits(self):
        got = pad.runner_limits({"minutes": 60, "plan": []})
        self.assertGreaterEqual(got["kill-recorder"], 300 + 60)
        self.assertGreaterEqual(got["wait-recovery"], 240 + 30)


class AttemptBegin(unittest.TestCase):
    """The box refuses a repeated attempt id: a resend under the same id never runs the step twice."""

    def main(self, with_json):
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        os.makedirs(os.path.join(d, "attempts"))
        aid = "0123456789ab"
        mark = os.path.join(d, "attempts", aid)
        open(mark + ".begin", "w").close()
        if with_json:
            with open(mark + ".json", "w") as f:
                f.write('{"result": "ok", "saw": "killed"}')
        ran = []
        out = io.StringIO()
        with mock.patch.dict(os.environ, {"PAD_ATTEMPT": aid}), mock.patch.object(padrun, "Run", side_effect=ran.append), \
                contextlib.redirect_stdout(out):
            padrun.main(["pad-run", d, "look"])
        return ran, out.getvalue()

    def test_a_repeated_attempt_does_not_run_the_step(self):
        ran, out = self.main(True)
        self.assertEqual(ran, [])
        self.assertEqual(out, 'PADSTEP {"result": "ok", "saw": "killed"}\n')

    def test_a_repeated_attempt_with_no_result_says_it_began(self):
        ran, out = self.main(False)
        self.assertEqual(ran, [])
        self.assertIn("attempt already began", out)
        self.assertEqual(json.loads(out[len("PADSTEP "):])["result"], "error")

    def test_a_child_of_the_step_does_not_inherit_the_attempt_id(self):
        # The paste step starts the watch as `pad-run <run> watch`: with the id inherited, the watch saw the step's own
        # .begin, took itself for a resend and exited at once (no status samples, no keep going).
        d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, d, True)
        seen = []

        def run(*a):
            seen.append(os.environ.get("PAD_ATTEMPT"))
            raise RuntimeError("stop")
        with mock.patch.dict(os.environ, {"PAD_ATTEMPT": "0123456789ac"}), mock.patch.object(padrun, "Run", side_effect=run), \
                contextlib.redirect_stdout(io.StringIO()):
            padrun.main(["pad-run", d, "look"])
        self.assertEqual(seen, [None])
        self.assertTrue(os.path.exists(os.path.join(d, "attempts", "0123456789ac.begin")))


class Walk(unittest.TestCase):
    """A sentinel key in the environment: no argument the pad builds, and no file it writes, holds it."""

    HARNESS = {"version": "1.2.3", "version_cmd": "x --version", "keep_going": True, "gateway": {}}  # a gateway route

    def fake_call(self, argv, timeout=None, env=None):
        if argv[0] == "sh":  # fetch-run: no organizer secret but its own reaches it
            self.assertFalse({"GH_TOKEN", *pad.APPROVAL} & set(env))
            os.makedirs(os.path.join(argv[-1], argv[-2]))
            with open(os.path.join(argv[-1], argv[-2], "fetch.json"), "w") as f:
                f.write("{}")
        elif argv[0] != "node":  # check.py runs for real on the run folder
            return self.real_call(argv, timeout, env)
        self.calls.append(list(argv))
        if argv[2] in self.hang:
            raise subprocess.TimeoutExpired(argv, timeout)
        if argv[2] == "get":  # the box half's tar: meta-box.json only
            with tempfile.TemporaryDirectory() as d, tarfile.open(argv[-1], "w") as t:
                with open(os.path.join(d, "meta-box.json"), "w") as f:
                    f.write("{}")
                t.add(os.path.join(d, "meta-box.json"), "meta-box.json")
        if argv[2] == "exec":  # pad-run answers by step, as the fake box is told; by default ok
            with open(argv[argv.index("--script") + 1]) as f:
                step = f.read().split()[-1]
            out = "PADSTEP " + json.dumps(self.answers.get(step, {"result": "ok", "saw": ""}))
        return subprocess.CompletedProcess(argv, 0, out if argv[2] == "exec" else "", "")

    def walk(self, hang=(), answers=None, extra_env=None, **settings):
        self.calls, self.hang, self.real_call, self.answers = [], hang, pad.call, answers or {}
        # an ok start asks for the approval: blank here, so a walk never sends a real one
        env = {"CLAUDE_API_KEY": SENTINEL, "AI_GATEWAY_API_KEY": SENTINEL + "gw", **dict.fromkeys(pad.APPROVAL, ""), **(extra_env or {})}
        with tempfile.TemporaryDirectory() as out, mock.patch.dict(os.environ, env), \
                mock.patch.object(pad, "call", self.fake_call):
            s = pad.load_settings(dict(BASE, **settings), PADCFG)
            runs = pad.run_all(s, PADCFG, self.HARNESS, out, pad.case_list(s, self.HARNESS)[0])
            with open(os.path.join(out, "spend.jsonl")) as f:  # section 7: one ledger line per run, however it ended
                self.assertEqual(len(f.readlines()), len(runs))
            for root, _, files in os.walk(out):
                for name in files:
                    with open(os.path.join(root, name), "rb") as f:
                        self.assertNotIn(b"PADSENTINEL", f.read(), name)
        self.assertFalse([a for c in self.calls for a in c if "PADSENTINEL" in a])
        return [c[2:] for c in self.calls]

    def test_sandbox_passes_names_only(self):
        calls = self.walk(case="gateway")
        self.assertEqual(sorted(c[c.index("--env") + 1] for c in calls if c[0] == "put-env"),
                         ["AI_GATEWAY_API_KEY", "CLAUDE_API_KEY"])
        self.assertFalse([c for c in self.walk(case="direct", key="none") if c[0] == "put-env"])

    def test_create_timeout_still_removes_the_box(self):
        calls = self.walk(hang=("create",))
        name = calls[0][calls[0].index("--name") + 1]
        self.assertIn(["rm", name], calls)
        self.assertIn(["list", "--prefix", "pad-"], calls)

    def test_spans_and_upload_suffix_still_end_with_a_table(self):  # section 1a: no step stops the rig
        self.walk(steps=["cut-worker@1+10", "kill-both@5+upload", "freeze@2+3", "route-drop@4", "kill-watchdog@8", "fd-limit@0"])

    def test_staging_approval_values_reach_only_the_request(self):  # rung 2; the scan in walk covers argv and files
        ok = {"result": "ok", "saw": ""}
        resp = mock.MagicMock(status=200)
        resp.__enter__.return_value = resp
        with mock.patch.object(pad.urllib.request, "urlopen", return_value=resp) as urlopen:
            self.walk(mode="micro", server="staging", answers={
                "setup": ok, "start": dict(ok, code="BCDF-GHJK"), "paste": ok, "wait-upload": dict(ok, entry="e" + "0" * 16)},
                extra_env={"GOALCUP_TEST_APPROVAL_KEY": SENTINEL + "ap", "GOALCUP_TEST_MEMBER_ID": "PADSENTINEL-m1",
                           "GH_TOKEN": SENTINEL + "gh"})
        req = urlopen.call_args.args[0]
        self.assertEqual(req.get_header("Authorization"), "Bearer " + SENTINEL + "ap")
        self.assertEqual(json.loads(req.data)["member_id"], "PADSENTINEL-m1")


class HereAndFetch(unittest.TestCase):
    """Section 7: here is the box, so no organizer secret reaches pad-run; a killed fetch-run leaves no work folder."""

    SECRETS = {"GOALCUP_TEST_APPROVAL_KEY": SENTINEL + "ap", "GH_TOKEN": SENTINEL + "gh", "DATABASE_URL": SENTINEL + "db"}

    def run_for(self, out, **settings):
        s = pad.load_settings(dict(BASE, mode="micro", **settings), PADCFG)
        r = pad.Run(s, "direct", PADCFG, Walk.HARNESS, out)
        self.addCleanup(shutil.rmtree, r.tmp, True)
        return r

    def test_here_pad_run_gets_no_organizer_secret(self):
        seen = []
        def fake(argv, timeout=None, env=None):
            seen.append(env)
            return subprocess.CompletedProcess(argv, 0, 'PADSTEP {"result": "ok"}', "")
        with tempfile.TemporaryDirectory() as out, mock.patch.dict(os.environ, self.SECRETS), \
                mock.patch.object(pad, "call", fake):
            r = self.run_for(out, where="here")
            r.box_dir = out
            r.box("setup", 10)
        self.assertIsNotNone(seen[0])
        self.assertFalse(set(pad.NEVER_IN_BOX) & set(seen[0]))

    def test_killed_fetch_run_leaves_no_work_folder(self):
        def fake(argv, timeout=None, env=None):
            work = os.path.join(argv[-1], ".fetch-run.abc123")
            os.makedirs(work)
            with open(os.path.join(work, "pg_service.conf"), "w") as f:
                f.write("password=" + SENTINEL)
            raise subprocess.TimeoutExpired(argv, timeout)
        with tempfile.TemporaryDirectory() as out, mock.patch.object(pad, "call", fake), \
                mock.patch.dict(os.environ, {"DATABASE_URL": "postgres://fake-not-a-secret"}):
            r = self.run_for(out, server="staging")
            r.meta["entry"] = "e" + "0" * 16
            r.fetch_index = lambda *a: None  # the index box is test_pad_fetch's; here fetch-run is the one that hangs
            with self.assertRaises(subprocess.TimeoutExpired):
                r.step_fetch("fetch", 10)
            self.assertEqual(os.listdir(os.path.join(r.dir, "fetched")), [])


class BoxHalf(unittest.TestCase):
    """pad-run: known values never reach a pane file, and an env key launch only exports the value."""

    def test_pane_replacement(self):
        v = "PADSENTINEL-9f3c1e/+x"
        forms = [v, base64.b64encode(v.encode()).decode(), urllib.parse.quote(v, safe="")]
        safe, n = padrun.replace_known(" | ".join(forms), ["other-known-value", v])
        self.assertEqual(n, 3)
        for form in forms:
            self.assertNotIn(form, safe)
        self.assertIn("[known:2]", safe)

    def test_key_tail_a_harness_shows_is_replaced(self):  # point 4: Claude Code shows the last 20 characters of the key
        v = "sk-ant-api03-" + "Zq7xLm2VbN8cRt4HwK1d" + "PADTAIL0123456789abcd"
        shown = "Use this API key?  ...%s  (No / Yes)" % v[-20:]
        safe, n = padrun.replace_known(shown + " " + v[-12:], [v])
        self.assertNotIn(v[-20:], safe)
        self.assertNotIn(v[-12:], safe)
        self.assertGreaterEqual(n, 2)

    def test_provider_file_keeps_the_rows_setup_wrote(self):  # Codex needs approval_policy and sandbox_mode from setup
        old = 'approval_policy = "never"\nsandbox_mode = "danger-full-access"\n[projects."/p"]\ntrust_level = "trusted"\n'
        new = 'model = "m"\nmodel_reasoning_effort = "low"\n'
        out = padrun.merge_config("config.toml", old, new)
        for row in ('approval_policy = "never"', 'sandbox_mode = "danger-full-access"', 'model = "m"', 'trust_level = "trusted"'):
            self.assertIn(row, out)
        self.assertLess(out.index('model = "m"'), out.index("[projects"))  # top-level rows stay above the tables
        merged = json.loads(padrun.merge_config("a.json", json.dumps({"x": {"a": 1}, "k": 1}), json.dumps({"x": {"b": 2}})))
        self.assertEqual(merged, {"x": {"a": 1, "b": 2}, "k": 1})

    def launch(self, steps=(), **settings):
        """launch.sh as start writes it for an env-route key, and the argv start passed to its fake tmux."""
        run = self.enterContext(tempfile.TemporaryDirectory())
        os.makedirs(os.path.join(run, "keys"))
        key = key_file(os.path.join(run, "keys"))
        for name, doc in (("settings.json", dict({"server": "off", "harness_id": "claude-code-cli", "keep": True, "harness": {},
                                                  "steps": list(steps)}, **settings)),
                          ("state.json", {"key_route": "env", "key_env": "ANTHROPIC_API_KEY", "key_path": key})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        argvs = []
        fake = lambda argv, **kw: argvs.append(argv) or subprocess.CompletedProcess(argv, 0, "", "")  # noqa: E731
        with mock.patch.object(padrun, "sh", fake), mock.patch.object(padrun, "tool", lambda n: "/bin/true"), \
                mock.patch.object(padrun, "wait", lambda *a: False):
            with self.assertRaises(padrun.Step):  # the fake tmux never shows "Recording": the step ends after the launch
                padrun.Run(run, "start").start(None)
        with open(os.path.join(run, "launch.sh")) as f:
            text = f.read()
        self.assertNotIn("PADSENTINEL", text)
        self.assertFalse([a for argv in argvs for a in argv if "PADSENTINEL" in a])
        return text

    def test_env_key_launch_holds_no_value(self):
        self.assertIn("rm -f", self.launch())

    def test_a_row_with_a_repository_starts_with_repo(self):  # R20-6: a competition start's first message is the push block
        self.assertIn("--repo pad-owner/gc-pad-1", self.launch(repo="pad-owner/gc-pad-1"))
        self.assertNotIn("--repo", self.launch())

    def test_kill_both_keeps_the_env_key_copy_for_continue(self):  # cont.sh is launch.sh less its last line: the key must still be there
        self.assertNotIn("rm -f", self.launch(["kill-both@5"]))

    def test_exec_env_keeps_no_key(self):  # section 3.1: /proc/<pid>/environ holds the harness's keys
        environ = b"\0".join([b"HTTPS_PROXY=http://127.0.0.1:4100", b"SSL_CERT_FILE=/run/ca.pem", b"PAD_CA=/run/ca2.pem",
                              b"OPENAI_API_KEY=" + SENTINEL.encode(), b"GOALCUP_TEST_APPROVAL_KEY=gca-PADSENTINEL-2",
                              b"PATH=/usr/bin", b"HOME=/iso", b"GOALCUP_TIME_LEFT_FILE=/e/upload.json", b"LANG=C", b""])
        got = padrun.exec_env(environ, ["PAD_CA"])  # PRD-10 acceptance 7 adds HOME, PATH and the time-left file
        self.assertEqual(set(got), {"HTTPS_PROXY", "SSL_CERT_FILE", "PAD_CA", "PATH", "HOME", "GOALCUP_TIME_LEFT_FILE"})
        self.assertNotIn("PADSENTINEL", json.dumps(got))


class FaultRestore(unittest.TestCase):
    """Point 3: a fault never outlives its step. hold() undoes in a finally, with a detached backstop for a killed pad-run,
    and the frozen tree never holds pad-run, the shell running the step, or tmux."""

    def test_hold_undoes_when_the_fault_fails(self):
        undone = []
        r = padrun.Run(self.enterContext(tempfile.TemporaryDirectory()), "freeze")
        def boom():
            raise OSError("no sudo")
        with mock.patch.object(padrun.subprocess, "Popen") as backstop, mock.patch.object(padrun.signal, "signal"):
            with self.assertRaises(OSError):
                r.hold(1, boom, lambda: undone.append(1), "kill -CONT 1")
        self.assertEqual((undone, backstop.call_args.kwargs["start_new_session"]), ([1], True))

    def test_frozen_tree_leaves_this_process_and_its_parents(self):
        got = padrun.Run(self.enterContext(tempfile.TemporaryDirectory()), "freeze").tree([os.getppid(), os.getpid()])
        self.assertFalse({os.getpid(), os.getppid()} & set(got))


class CrashRows(unittest.TestCase):
    """Section 3.1, ledger R3a and R3b: one closed recorder_down gap per kill under 2 s, no null_mode gap; the
    recover row keeps the harness pid and port. Only result values are asserted."""

    UP = ({"written": {"model_requests": 2}}, {"written": {"model_requests": 5}})  # status samples before and after

    @staticmethod
    def row(kind, gap, samples=UP, recovery=(("ok", "10:03"),), seal="harness_exit", over_cap=False,
            words=check.RECOVER, more=(), pid=9, code=1, case="direct", quiet=False, commits=1, extra=None, known_box=False):
        told = [{"kind": k, "exit": 0, "said": w, "at": "2026-10-30T10:%s+00:00" % t}
                for k, w, t in zip(("recover", "recover", "status"), words + (check.STATUS_RECOVER,), ("02:30", "04:00", "03:30"))]
        kills = [dict({"kind": k, "pid": pid, "at": "2026-10-30T10:02:00+00:00"}, **({"quiet": True} if quiet else {}))
                 for k in ("kill-watchdog", "kill-recorder")]
        rec = [{"kind": "wait-recovery", "result": x, "at": "2026-10-30T%s:00+00:00" % t} for x, t in recovery]
        files = {"meta.json": {"connector": "codex-cli", "case": case, "model_host": "api.example", "variant": [kind + "@3"], "server": "off",
                               "keep": True, "commits_since_start": commits, "entry": "e1", "over_cap": over_cap,
                               "started": "2026-10-30T10:00:00+00:00", **({"known_box": True} if known_box else {})},
                 "verify/check-local.json": {"exit": code, "entries": [{"entry": "e1", "seal_reason": seal,
                     "counts": {"model_requests": 5, "gaps": {"recorder_down": 1}}, "checks": [
                         {"id": "gap_has_end", "result": "pass"}, {"id": "history_complete", "result": "pass"},
                         {"id": "inv6", "result": "named", "facts": {"gaps": [gap] if gap else []}}]}]},
                 "verify/usage/e1.json": {"tokens": {"merged": {"input": 9, "output": 9}}, "coverage": {"unattributed": 0},
                                          "threads": [{"parent": None, "models": {"m": 3}, "wire_calls": 3},
                                                      {"parent": "t0", "models": {"m": 2}, "wire_calls": 2}]},
                 "watch/status.jsonl": [{"at": "2026-10-30T10:0%d:00+00:00" % (4 * i), "status": x} for i, x in enumerate(samples)],
                 "watch/faults.jsonl": told + kills + rec + list(more)}
        files.update(extra or {})
        return evaluate(files)

    GAP = {"start": "2026-10-30T10:01:59.9Z", "end": "2026-10-30T10:02:01.2Z"}  # the kill is at 10:02:00

    def test_kill_recorder(self):
        gap = self.GAP
        good = self.row("kill-recorder", gap)
        self.assertEqual((good["result"] != "FAIL", good["faults"]), (True, "PASS"))
        down = (("FAIL", "10:04"),)  # did not stand back up
        for bad in ({"gap": dict(gap, cause="null_mode")}, {"gap": dict(gap, end="2026-10-30T10:02:02.5Z")}, {"recovery": down},
                    {"samples": self.UP[:1] * 2}):  # no model request written after the kill
            self.assertEqual(self.row("kill-recorder", **dict({"gap": gap}, **bad))["result"], "FAIL", bad)

    def test_gap_is_under_2s_and_ends_within_2s_of_the_kill(self):  # PRD-02 R1, PRD-12 section 3.1; a quiet kill times only the end
        def gap(start, end):
            return {"start": "2026-10-30T%sZ" % start, "end": "2026-10-30T%sZ" % end}
        for start, end, quiet, fails in (("10:01:59.5", "10:02:01.2", False, False), ("10:01:00", "10:02:01.2", False, True),
                                         ("10:01:00", "10:02:01.2", True, False), ("10:01:59.5", "10:02:02.5", False, True),
                                         ("10:01:59.5", "10:02:02.5", True, True), ("10:01:00", "10:01:59", True, True)):
            res = self.row("kill-recorder", gap(start, end), quiet=quiet)["result"]
            self.assertEqual(res == "FAIL", fails, (start, end, quiet))
            if quiet and not fails:
                self.assertEqual(res, "INCONCLUSIVE", (start, end))

    def test_short_gap_ending_just_after_the_kill_pairs(self):  # A2: killed, 969 ms
        gap = {"cause": "killed", "start": "2026-10-30T10:01:59.431Z", "end": "2026-10-30T10:02:00.4Z", "ms": 969}
        self.assertEqual(self.row("kill-recorder", gap)["faults"], "PASS")

    LOST = {"kind": "status", "exit": 0, "at": "2026-10-30T10:03:40+00:00",
            "said": "Problem. Recording is off since 10:02: goalcup is not running. To go on, run: goalcup continue r1"}

    def test_unrelated_continue_text_is_not_a_lost_terminal(self):  # R5-2: a Codex status shows an unrelated 'goalcup continue' line
        other = {"kind": "note", "said": "not recorded ... goalcup seal, then goalcup continue", "at": "2026-10-30T10:03:41+00:00"}
        got = self.row("kill-watchdog-recover", self.GAP, more=[other])
        self.assertNotEqual(got["faults"], "INCONCLUSIVE")
        self.assertEqual(self.row("kill-watchdog-recover", self.GAP, more=[self.LOST])["faults"], "INCONCLUSIVE")

    def test_no_work_is_inconclusive(self):  # R5-3
        got = self.row("kill-watchdog-recover", self.GAP, more=[self.LOST], commits=0)
        self.assertEqual(got["faults"], "INCONCLUSIVE")

    def test_idle_harness_after_a_busy_kill_is_not_a_fail(self):  # wait-recovery INCONCLUSIVE and no new request: not FAIL
        stalled = self.UP[:1] * 2
        self.assertEqual(self.row("kill-recorder", self.GAP, stalled, recovery=(("INCONCLUSIVE", "10:03"),))["faults"], "INCONCLUSIVE")
        self.assertEqual(self.row("kill-recorder", self.GAP, stalled)["faults"], "FAIL")

    def test_dodger_progress_is_tunnel_connections(self):
        def tun(n):
            return {"written": {"model_requests": 0, "tunnel_hosts": {"api.example": {"conns": n}}}}
        for samples, kw, want in (((tun(1), tun(4)), {}, "PASS"), ((tun(2), tun(2)), {}, "FAIL"),
                                  ((tun(2), tun(2)), {"quiet": True}, "INCONCLUSIVE")):
            self.assertEqual(self.row("kill-recorder", self.GAP, samples, case="dodger", **kw)["faults"], want, kw)

    def test_recover_keeps_harness_pid_and_port(self):
        gap = {"cause": "watchdog_lost", "start": "2026-10-30T10:01:00Z", "end": "2026-10-30T10:02:00Z"}
        for pid, port, fails in ((7, 5, False), (8, 5, True), (7, 6, True)):
            samples = [{"port": 5, "harness": {"pid": 7}}, {"port": port, "harness": {"pid": pid}}]
            self.assertEqual(self.row("kill-watchdog-recover", gap, samples)["result"] == "FAIL", fails, (pid, port))
        for over_cap, fails in ((True, False), (False, True)):  # section 7: a seal at the spend cap is not a failure
            self.assertEqual(self.row("kill-watchdog-recover", gap, seal="command", over_cap=over_cap)["result"] == "FAIL",
                             fails, over_cap)

    def test_seal_at_the_spend_cap_is_not_a_fault_failure(self):  # section 7, ledger T6: the pad's own seal
        gap = self.GAP
        down = (("FAIL", "10:04"),)
        wgap = {"cause": "watchdog_lost", "start": "2026-10-30T10:01:00Z", "end": "2026-10-30T10:02:00Z"}
        for at, over_cap, code, fails in (("10:03", True, 0, False), ("10:03", False, 0, True), ("10:20", True, 0, True),
                                          ("10:03", True, 1, True)):  # a seal-now that did not seal is not the cap seal
            seal = [{"kind": "seal-now", "exit": code, "at": "2026-10-30T%s:00+00:00" % at}]
            self.assertEqual(self.row("kill-recorder", gap, recovery=down, over_cap=over_cap, more=seal)["result"] == "FAIL",
                             fails, (at, over_cap, code))
            self.assertEqual(self.row("kill-watchdog-recover", wgap, words=(check.RECOVER[0], "sealed"), over_cap=over_cap,
                                      more=seal)["result"] == "FAIL", fails, (at, over_cap, code))
        late = [{"kind": "seal-now", "exit": "timeout", "began": "2026-10-30T10:03:00+00:00", "at": "2026-10-30T10:40:00+00:00"}]
        self.assertNotEqual(self.row("kill-recorder", gap, recovery=down, over_cap=True, more=late)["result"], "FAIL")  # a seal cut by the step limit still counts
        # Sealed at the cap before the kill: nothing left to kill, no gap, verifier exit 0. Not goalcup's failure.
        early = [{"kind": "seal-now", "exit": 0, "at": "2026-10-30T10:01:00+00:00"}]
        got = self.row("kill-recorder", None, pid=None, code=0, recovery=(("skip", "10:02"),), over_cap=True, more=early)
        self.assertEqual((got["result"] != "FAIL", got["faults"]), (True, "INCONCLUSIVE"))


class FaultRows(unittest.TestCase):
    """The rows the record decides, one case each: a row passes only on evidence that the fault took and held (point 3)."""

    SAMPLES = [{"at": "2026-10-30T10:%02d:00+00:00" % (i * 8), "status": {"written": {"model_requests": 2 + 3 * i}}} for i in (0, 1)]

    def row(self, kinds, faults, gaps=(), counts=None, seal="harness_exit", **files):
        kinds = [kinds] if isinstance(kinds, str) else kinds
        entry = {"entry": "e1", "seal_reason": seal, "counts": {"model_requests": 5, "gaps": counts or {}}, "checks": [
            {"id": "gap_has_end", "result": "pass"}, {"id": "history_complete", "result": "pass"},
            {"id": "listed_hosts_decrypted", "result": "pass"}, {"id": "inv6", "result": "named", "facts": {"gaps": list(gaps)}}]}
        use = {"tokens": {"merged": {"input": 9, "output": 9}}, "coverage": {"unattributed": 0},
               "threads": [{"parent": None, "models": {"m": 3}, "wire_calls": 3}, {"parent": "t0", "models": {"m": 2}, "wire_calls": 2}]}
        meta = {"connector": "codex-cli", "case": "direct", "variant": kinds, "server": "off", "keep": True,
                "commits_since_start": 1, "entry": "e1", "started": "2026-10-30T10:00:00+00:00"}
        lines = [dict(f, at="2026-10-30T10:%s+00:00" % f["at"]) for f in faults]
        return evaluate({"meta.json": meta, "verify/check-local.json": {"exit": 1, "entries": [entry]},
                         "verify/usage/e1.json": use, "watch/status.jsonl": self.SAMPLES, "watch/faults.jsonl": lines,
                         **files})["faults"]

    def test_a2_recorder_kill_then_recover_has_two_gaps(self):  # PRD-16 A2: kill-recorder@30 and kill-watchdog-recover@45
        plain = {"start": "2026-10-30T10:00:30Z", "end": "2026-10-30T10:00:31Z"}
        own = {"cause": "watchdog_lost", "start": "2026-10-30T10:02:00Z", "end": "2026-10-30T10:03:00Z"}
        faults = [{"kind": k, "exit": 0, "said": w, "at": at} for k, w, at in (
            ("recover", check.RECOVER[0], "02:30"), ("recover", check.RECOVER[1], "04:00"), ("status", check.STATUS_RECOVER, "03:30"))]
        faults += [{"kind": k, "pid": 9, "at": t} for k, t in (("kill-recorder", "00:30"), ("kill-watchdog", "02:00"), ("kill-recorder", "02:00"))]
        faults += [{"kind": "wait-recovery", "result": "ok", "at": "01:00"}]
        both = ["kill-recorder@0", "kill-watchdog-recover@3"]
        self.assertEqual(self.row(both, faults, [plain, own], counts={"recorder_down": 2}), "PASS")
        self.assertEqual(self.row(both, faults, [dict(plain, cause="null_mode"), own], counts={"recorder_down": 2}), "FAIL")
        self.assertEqual(self.row(both, faults, [own], counts={"recorder_down": 1}), "FAIL")  # the plain kill left no gap

    def test_gap_pairs_to_a_kill_by_its_end(self):  # A2: the gap starts at the dead boot's last LINK, up to a minute before the kill
        plain = {"cause": "killed", "start": "2026-10-30T10:00:08Z", "end": "2026-10-30T10:00:30.3Z", "ms": 22300}
        own = {"cause": "watchdog_lost", "start": "2026-10-30T10:02:00Z", "end": "2026-10-30T10:03:00Z"}
        faults = [{"kind": k, "exit": 0, "said": w, "at": at} for k, w, at in (
            ("recover", check.RECOVER[0], "02:30"), ("recover", check.RECOVER[1], "04:00"), ("status", check.STATUS_RECOVER, "03:30"))]
        faults += [{"kind": "kill-recorder", "pid": 9, "quiet": True, "at": "00:30"}, {"kind": "kill-watchdog", "pid": 9, "at": "02:00"},
                   {"kind": "kill-recorder", "pid": 9, "at": "02:00"}, {"kind": "wait-recovery", "result": "ok", "at": "01:00"}]
        both = ["kill-recorder@0", "kill-watchdog-recover@3"]
        self.assertEqual(self.row(both, faults, [plain, own], counts={"recorder_down": 2}), "INCONCLUSIVE")  # quiet: length not shown

    def test_kill_both_abandoned_gap_may_start_a_minute_before_the_kill(self):  # it starts at the last LINK (PRD-01 section 10)
        both = [{"kind": "kill-both", "pid": 3, "watchdog": 4, "at": "05:00"}]
        for start, want in (("10:04:20", "PASS"), ("10:02:00", "FAIL")):
            gap = {"cause": "abandoned", "start": "2026-10-30T%sZ" % start, "end": "2026-10-30T10:06:00Z"}
            self.assertEqual(self.row("kill-both@5", both, [gap], counts={"recorder_down": 1}, seal="recovered"), want, start)

    def test_kill_both_seal_is_judged_from_the_record(self):  # rung 5b: sealed recovered, one abandoned gap, script exit 0
        def gap(start, cause="abandoned"):
            return {"cause": cause, "start": "2026-10-30T%sZ" % start, "end": "2026-10-30T10:06:00Z"}

        def ran(code):
            return [{"kind": "exec", "script": "kill-both-seal.sh", "exit": code, "at": "05:10", "began": "2026-10-30T10:04:30Z"}]
        one = gap("10:04:20")
        for code, seal, gaps, want in ((0, "recovered", [one], "PASS"), (0, "harness_exit", [one], "FAIL"),
                                       (0, "recovered", [], "FAIL"), (3, "recovered", [one], "FAIL"),
                                       (0, "recovered", [gap("10:01:00", "recorder_down"), one], "FAIL"),  # two gaps
                                       (0, "recovered", [gap("10:01:00")], "FAIL"),  # long before the kill
                                       (0, "recovered", [gap("10:05:30")], "FAIL")):  # after the script ended
            got = self.row("exec kill-both-seal.sh@2", ran(code), gaps, counts={"recorder_down": 1}, seal=seal)
            self.assertEqual(got, want, (code, seal, gaps))

    def test_kill_watchdog_seal_is_timed_from_the_record(self):  # not from status.json, which is rewritten until the box ends
        faults = [{"kind": "kill-watchdog", "pid": 9, "at": "02:00"}, {"kind": "harness-exit", "seen": True, "at": "05:00"}]
        for sealed, want in (("2026-10-30T10:05:20Z", "PASS"), ("2026-10-30T10:09:00Z", "FAIL")):
            self.assertEqual(self.row("kill-watchdog@2", faults, **{"verify/seal.json": {"wall": sealed},
                                                                     "status.json": {"updated": "2026-10-30T10:09:00Z"}}), want)
        self.assertEqual(self.row("kill-watchdog@2", faults), "INCONCLUSIVE")  # no seal time read

    def test_route_drop_needs_a_drop_that_took_and_names_loss_only_inside_it(self):
        def drop(took):
            return [{"kind": "route-drop", "took": took, "at": "03:00"}, {"kind": "route-back", "default": True, "at": "04:00"}]
        decode = {"decode_failed": 1}
        for start, want in (("10:03:30", "PASS"), ("10:12:00", "FAIL")):
            lost = [{"reason": "decode_failed", "start": "2026-10-30T%sZ" % start, "end": "2026-10-30T%sZ" % start}]
            self.assertEqual(self.row("route-drop@3", drop(True), counts=decode, **{"verify/gaps.json": lost}), want, start)
        self.assertEqual(self.row("route-drop@3", drop(False)), "INCONCLUSIVE")

    def test_freeze_that_stopped_nothing_is_not_a_pass(self):
        for pids, want in ((3, "PASS"), (0, "INCONCLUSIVE")):
            self.assertEqual(self.row("freeze@2", [{"kind": "freeze", "pids": pids, "at": "02:00"}, {"kind": "thaw", "at": "12:00"}]), want)


class StatedLoss(unittest.TestCase):
    """C3 and the kill row's exit rule for a shape found only in a joined SSE deltas body (PRD-05 Risks "Model echo")."""

    DELTAS = {"kind": "generic_secret_assignment", "in": "e1/1.3/deltas", "sha12": "a" * 12, "n": 1}
    PLAIN = {"kind": "generic_secret_assignment", "in": "e1/1.3", "sha12": "a" * 12, "n": 1}
    KNOWN = {"form": "raw", "in": "e1/1.3/deltas", "sha12": "b" * 12, "n": 1}
    KNOWN_BODY = {"form": "raw", "in": "e1/1.3", "sha12": "b" * 12, "n": 1}  # a request body or a contiguous response stream

    def run_row(self, known=(), shapes=(), code=2):
        extra = {"verify/secrets.json": {"known_hits": list(known), "shape_hits": list(shapes), "big_masks": [],
                                         "masks": dict(SecretCheck.PLANTED)},
                 "verify/secrets-conductor.json": {"hits": 0},
                 "verify/exits.json": {"secrets": 2 if known or shapes else 0, "secrets-out": 0, "secrets-plain": 0}}
        gap = {"start": "2026-10-30T10:01:59.9Z", "end": "2026-10-30T10:02:01.2Z"}
        return CrashRows.row("kill-recorder", gap, code=code, extra=extra, known_box=True)

    def plain_row(self, shapes, code, counts, extra_checks=()):
        checks = ([{"id": "secrets", "result": "fail"}] if shapes else []) + list(extra_checks)
        return evaluate({"meta.json": {"connector": "codex-cli", "case": "direct", "known_box": True, "entry": "e1", "commits_since_start": 1},
                         "verify/check-local.json": {"exit": code, "entries": [{"entry": "e1", "counts": {"model_requests": 5, "gaps": counts},
                                                                                 "checks": checks}]},
                         "verify/secrets.json": {"known_hits": [], "shape_hits": list(shapes), "big_masks": [], "masks": dict(SecretCheck.PLANTED)},
                         "verify/secrets-conductor.json": {"hits": 0},
                         "verify/exits.json": {"secrets": 2 if shapes else 0, "secrets-out": 0, "secrets-plain": 0}})

    def test_deltas_only_shape_is_a_pass_with_the_stated_loss_note(self):  # owner answer D1
        row = self.run_row(shapes=[self.DELTAS])
        self.assertEqual(row["checks"]["C3"], "PASS", row["why"])
        self.assertTrue(any("stated loss: shape in streamed reply" in w for w in row["why"]), row["why"])
        self.assertNotEqual(row["faults"], "FAIL")
        self.assertNotEqual(row["result"], "FAIL")

    def test_stated_loss_does_not_hide_an_unexplained_gap(self):
        gaps = {"s6_gaps": {"memory_guard": 1}}
        for shapes, code in (([], 1), ([self.DELTAS], 2)):
            row = self.plain_row(shapes, code, gaps["s6_gaps"])
            self.assertEqual(row["checks"]["C1"], "FAIL", (shapes, code, row["why"]))
        for shapes, code in (([], 1), ([self.DELTAS], 2)):  # no gap at all, but a named history orphan
            row = self.plain_row(shapes, code, {}, [{"id": "history_complete", "result": "named"}])
            self.assertEqual(row["checks"]["C1"], "FAIL", (shapes, code, row["why"]))
        for shapes, code in (([], 1), ([self.DELTAS], 2)):  # no gap at all, another check named
            row = self.plain_row(shapes, code, {}, [{"id": "gaps_named", "result": "named"}])
            self.assertEqual(row["checks"]["C1"], "FAIL", (shapes, code, row["why"]))

    def test_any_other_hit_still_fails(self):
        for known, shapes in (([self.KNOWN_BODY], [self.DELTAS]), ([self.KNOWN, self.KNOWN_BODY], []), ([], [self.PLAIN]), ([], [self.DELTAS, self.PLAIN]),
                              ([], [dict(self.DELTAS, **{"in": None})])):
            row = self.run_row(known, shapes)
            self.assertEqual((row["checks"]["C3"], row["faults"]), ("FAIL", "FAIL"), (known, shapes))

    def planted_row(self, known, shapes, masks):
        extra = {"verify/secrets.json": {"known_hits": list(known), "shape_hits": list(shapes), "big_masks": [], "masks": masks},
                 "verify/secrets-conductor.json": {"hits": 0},
                 "verify/exits.json": {"secrets": 2, "secrets-out": 0, "secrets-plain": 0}}
        gap = {"start": "2026-10-30T10:01:59.9Z", "end": "2026-10-30T10:02:01.2Z"}
        return CrashRows.row("kill-recorder", gap, code=2, extra=extra)

    def test_stated_loss_with_a_planted_kind_unmasked_is_open_not_a_fail(self):
        masks = dict(SecretCheck.PLANTED, jwt=0, private_key=0)
        row = self.planted_row([], [self.DELTAS], masks)
        self.assertEqual(row["checks"]["C3"], "INCONCLUSIVE")
        self.assertNotIn(row["result"], ("FAIL", "PASS"))

    def test_known_or_pathless_hit_with_a_planted_kind_unmasked_still_fails(self):
        masks = dict(SecretCheck.PLANTED, jwt=0)
        for known, shapes in (([self.KNOWN_BODY], [self.DELTAS]), ([], [self.PLAIN])):
            self.assertEqual(self.planted_row(known, shapes, masks)["checks"]["C3"], "FAIL", (known, shapes))

    def test_known_value_only_in_streamed_reply_is_a_stated_loss_pass(self):  # T8, owner answer 2 Nov (split-echo gap)
        for known, shapes in (([self.KNOWN], []), ([self.KNOWN], [self.DELTAS])):
            row = self.run_row(known, shapes)
            self.assertEqual(row["checks"]["C3"], "PASS", row["why"])
            self.assertTrue(any("known value split in streamed reply" in w for w in row["why"]), row["why"])
            self.assertEqual(row["facts"]["stated_loss_known_hits"], 1)
        self.assertEqual(self.run_row([self.KNOWN_BODY], [self.DELTAS])["checks"]["C3"], "FAIL")  # same hit in a request body

    def test_c3_leak_is_not_counted_again_by_the_faults_line(self):  # A3: exit 2 from the secrets check alone
        gap = {"start": "2026-10-30T10:01:59.9Z", "end": "2026-10-30T10:02:01.2Z"}
        extra = {"verify/secrets.json": {"known_hits": [self.KNOWN_BODY], "shape_hits": [], "big_masks": [], "masks": dict(SecretCheck.PLANTED)},
                 "verify/secrets-conductor.json": {"hits": 0},
                 "verify/exits.json": {"secrets": 2, "secrets-out": 0, "secrets-plain": 0},
                 "verify/check-local.json": {"exit": 2, "entries": [{"entry": "e1", "seal_reason": "harness_exit",
                     "counts": {"model_requests": 5, "gaps": {"recorder_down": 1}}, "checks": [
                         {"id": "gap_has_end", "result": "pass"}, {"id": "history_complete", "result": "pass"},
                         {"id": "secrets", "result": "fail"},
                         {"id": "inv6", "result": "named", "facts": {"gaps": [gap]}}]}]}}
        row = CrashRows.row("kill-recorder", gap, code=2, extra=extra, known_box=True)
        self.assertEqual((row["checks"]["C3"], row["faults"], row["result"]), ("FAIL", "PASS", "FAIL"), row["why"])

    def test_exit_2_without_a_stated_loss_still_fails(self):
        self.assertEqual(self.run_row(code=2)["faults"], "FAIL")  # exit 2 with no stated loss behind it


class LostCallInAGap(unittest.TestCase):
    """C1 on a clean direct row: a gap the row does not expect is a loss, and a history orphan inside it proves the loss."""

    @staticmethod
    def row(gaps, history, orphans, code=1):
        entry = {"entry": "e1", "counts": {"model_requests": 383, "gaps": gaps, "hosts": {"api.deepseek.com": 383}},
                 "history": {"checked": 393, "missing_call": orphans},
                 "checks": [{"id": "gap_has_end", "result": "pass"}, {"id": "history_complete", "result": history}]}
        return evaluate({"meta.json": {"connector": "hermes-cli", "case": "direct", "entry": "e1", "commits_since_start": 1,
                                       "model_host": "api.deepseek.com"},
                         "verify/check-local.json": {"exit": code, "entries": [entry]}})

    def test_a_gap_over_a_named_orphan_fails_c1(self):  # R20-1: the committed Hermes direct row of 5 Nov 05:11:16 passed
        for gaps in ({"upstream_untrusted": 1}, {"memory_guard": 1}):
            for history, orphans in (("named", 1), ("pass", 0)):
                row = self.row(gaps, history, orphans)
                self.assertEqual(row["checks"]["C1"], "FAIL", (gaps, history, row["why"]))
        self.assertEqual(self.row({}, "pass", 0, code=0)["checks"]["C1"], "PASS")  # the same row with no gap


class HarnessOnlyCalls(unittest.TestCase):
    def test_harness_calls_with_no_wire_copy_reach_the_row_and_the_table(self):  # R20-5: shown, not judged yet
        use = {"readable": True, "coverage": {"wire_calls": 95, "native_calls": 68, "native_only": 3, "unattributed": 0},
               "tokens": {"merged": {"input": 9, "output": 9}}}
        row = evaluate({"meta.json": {"connector": "claude-code-cli", "case": "direct", "entry": "e1", "commits_since_start": 1},
                        "verify/usage/e1.json": use,
                        "verify/check-local.json": {"exit": 0, "entries": [{"entry": "e1", "counts": {"model_requests": 95}, "checks": []}]}})
        self.assertEqual(row["facts"]["native_only"], 3)
        table = load("padtable", "table")
        self.assertIn("| 95 / 68 | 3 |", "\n".join(table.table(table.HEAD, [table.run_cells(row)])))


class UpstreamRedaction(unittest.TestCase):
    """C3 for a harness file with redacts_tool_output (point 4): no hit and no planted MASK is masked upstream, a PASS."""

    DELTAS = StatedLoss.DELTAS

    def c3(self, up, masks, known=(), shapes=()):
        return evaluate({"meta.json": {"connector": "hermes-cli", "case": "direct", "known_box": True, "entry": "e1", "redacts_tool_output": up,
                                      "redacts_kinds": ["openai_key", "github_token"]},
                         "verify/secrets.json": {"masks": masks, "known_hits": list(known), "shape_hits": list(shapes), "big_masks": []},
                         "verify/secrets-conductor.json": {"hits": 0},
                         "verify/exits.json": {"secrets": 2 if known or shapes else 1, "secrets-out": 0, "secrets-plain": 0}}
                        )["checks"]["C3"]

    def test_no_hit_and_no_planted_mask_passes_upstream(self):
        rest = {"google_key": 1, "jwt": 1, "private_key": 1, "url_password": 1}  # kinds the vendor rule does not name
        self.assertEqual(self.c3(True, dict(rest, masked_key=3)), "PASS")
        self.assertEqual(self.c3(True, dict(SecretCheck.PLANTED, jwt=0, masked_key=3)), "INCONCLUSIVE")  # jwt is no vendor-named kind
        self.assertEqual(self.c3(True, {"masked_key": 3}), "INCONCLUSIVE")

    def test_no_exercise_evidence_is_not_a_pass(self):  # nothing shows the planted file reached the harness
        self.assertEqual(self.c3(True, {}), "INCONCLUSIVE")
        self.assertEqual(self.c3(True, {"auth": 8}), "INCONCLUSIVE")

    def test_a_plain_hit_with_exact_off_is_evidence_not_less(self):
        files = {"meta.json": {"connector": "hermes-cli", "case": "direct", "known_box": True, "entry": "e1", "redacts_tool_output": True,
                           "redacts_kinds": ["openai_key", "github_token"]},
                 "verify/secrets.json": {"masks": {"masked_key": 3, "google_key": 1, "jwt": 1, "private_key": 1, "url_password": 1}, "known_hits": [], "shape_hits": [], "big_masks": []},
                 "verify/secrets-conductor.json": {"hits": 0},
                 "verify/exits.json": {"secrets": 1, "secrets-out": 0, "secrets-plain": 2}}
        self.assertEqual(evaluate(files)["checks"]["C3"], "PASS")

    def test_a_harness_without_the_flag_stays_open(self):  # control: same files
        self.assertEqual(self.c3(False, {"masked_key": 3}), "INCONCLUSIVE")
        self.assertEqual(self.c3(False, {}), "INCONCLUSIVE")

    def test_a_known_hit_still_fails(self):
        self.assertEqual(self.c3(True, {}, known=[StatedLoss.KNOWN_BODY]), "FAIL")

    def test_deltas_only_shape_is_a_stated_loss_not_a_fail(self):
        self.assertEqual(self.c3(True, SecretCheck.PLANTED, shapes=[self.DELTAS]), "PASS")
        self.assertEqual(self.c3(True, {}, shapes=[self.DELTAS]), "INCONCLUSIVE")  # still no exercise evidence


class SecretCheck(unittest.TestCase):
    """C3 (point 4, section 5): a known-value hit fails, and so does a planted shape with no MASK. Only C3 is asserted."""

    PLANTED = {"openai_key": 1, "github_token": 1, "google_key": 1, "jwt": 1, "private_key": 1,
               "url_password": 1, "auth": 8}

    def c3(self, masks, secrets_exit=1, plain_exit=0):
        return evaluate({"meta.json": {"connector": "codex-cli", "case": "direct", "known_box": True, "entry": "e1"},
                         "verify/secrets.json": {"masks": masks}, "verify/secrets-conductor.json": {"hits": 0},
                         "verify/exits.json": {"secrets": secrets_exit, "secrets-out": 0, "secrets-plain": plain_exit}}
                        )["checks"]["C3"]

    def test_known_value_hit_fails(self):
        self.assertEqual(self.c3(self.PLANTED, secrets_exit=2), "FAIL")
        self.assertEqual(self.c3(dict(self.PLANTED, jwt=0), secrets_exit=2), "FAIL")  # a hit in a kind with no MASK
        self.assertEqual(self.c3(dict(self.PLANTED, jwt=0)), "INCONCLUSIVE")  # no hit, no MASK: not exercised

    def exact(self, masks, plain_exit=0, on=True, skipped=0):
        meta = {"connector": "codex-cli", "case": "direct", "known_box": True, "entry": "e1"}
        if on:
            meta["mask_values"] = {"workspace": 1, "env": 0, "harness": 0, "skipped": skipped}
        return evaluate({"meta.json": meta, "verify/secrets.json": {"masks": masks}, "verify/secrets-conductor.json": {"hits": 0},
                         "verify/exits.json": {"secrets": 1, "secrets-out": 0, "secrets-plain": plain_exit}})["checks"]["C3"]

    def test_exact_values_on(self):
        self.assertEqual(self.exact(dict(self.PLANTED, run_secret=2), plain_exit=2), "FAIL")  # the planted value reached the record
        self.assertEqual(self.exact(self.PLANTED), "PASS")
        self.assertEqual(self.exact({"auth": 8, "run_secret": 4}), "INCONCLUSIVE")  # run_secret is no proof: env or auth can make it
        self.assertEqual(self.exact({"auth": 8}), "INCONCLUSIVE")
        self.assertEqual(self.exact(dict(self.PLANTED, jwt=0)), "INCONCLUSIVE")  # a kind with no MASK is not exercised
        self.assertEqual(self.exact(self.PLANTED, plain_exit=2, skipped=1), "INCONCLUSIVE")  # a stated cut

    def hermes(self, masks):
        meta = {"connector": "hermes-cli", "case": "direct", "known_box": True, "entry": "e1", "redacts_tool_output": True,
                "redacts_kinds": ["openai_key", "github_token"],
                "mask_values": {"workspace": 4, "env": 0, "harness": 0, "skipped": 0}}
        out = evaluate({"meta.json": meta, "verify/secrets.json": {"masks": masks}, "verify/secrets-conductor.json": {"hits": 0},
                        "verify/exits.json": {"secrets": 1, "secrets-out": 0, "secrets-plain": 0}})
        return out["checks"]["C3"], out["facts"].get("masked_upstream")

    def test_run_secret_never_stands_for_a_planted_kind(self):
        # Redacting harness, exact values on: masked_key and run_secret with no openai/github/google MASK is the unconfirmed
        # masked-upstream PASS (refused by the release check), never a plain PASS; run_secret alone is no evidence.
        shaped = {"google_key": 1, "jwt": 1, "private_key": 1, "url_password": 1, "masked_key": 3, "run_secret": 1, "auth": 8}
        self.assertEqual(self.hermes(shaped), ("PASS", True))
        self.assertEqual(self.hermes({"run_secret": 4, "auth": 8})[0], "INCONCLUSIVE")

    def test_exact_values_off_keeps_a_plain_hit_as_proof(self):
        self.assertEqual(self.exact(self.PLANTED, plain_exit=2, on=False), "PASS")
        self.assertEqual(self.exact({"auth": 8}, plain_exit=2, on=False), "INCONCLUSIVE")  # plain proves exercise, kinds unmasked

    FILES = {"meta.json": {"connector": "codex-cli", "case": "direct", "known_box": True, "entry": "e1"},
             "verify/secrets-conductor.json": {"hits": 0},
             "verify/exits.json": {"secrets": 0, "secrets-out": 0, "secrets-plain": 0}}

    def test_kind_with_no_mask_and_no_hit_is_not_a_pass(self):  # a run never passes on a missing exercise
        files = dict(self.FILES, **{"verify/secrets.json": {"masks": dict(self.PLANTED, jwt=0)}})
        self.assertEqual(evaluate(files)["checks"]["C3"], "INCONCLUSIVE")

    def test_unscanned_pane_copies_are_not_a_pass(self):  # exit 3 and no report: no scan
        files = dict(self.FILES, **{"verify/secrets.json": {"masks": self.PLANTED},
                                    "verify/exits.json": {"secrets": 0, "secrets-out": 0, "secrets-plain": 0, "secrets-panes": 3}})
        self.assertNotEqual(evaluate(files)["checks"]["C3"], "PASS")

    def test_known_value_on_a_pane_copy_fails(self):  # the rig's own replacement missed a value
        files = dict(self.FILES, **{"verify/secrets.json": {"masks": self.PLANTED}, "verify/secrets-panes.json": {"known_hits": [{}]},
                                    "verify/exits.json": {"secrets": 0, "secrets-out": 0, "secrets-plain": 0, "secrets-panes": 2}})
        self.assertEqual(evaluate(files)["checks"]["C3"], "FAIL")

    def test_conductor_scan_counts_its_own_secrets(self):  # section 7: the approval key in the run folder is a hit
        run = mock.Mock(dir=self.enterContext(tempfile.TemporaryDirectory()))
        with open(os.path.join(run.dir, "calls.log"), "w") as f:
            f.write("approve " + SENTINEL + "ap\n")
        with mock.patch.dict(os.environ, {"GOALCUP_TEST_APPROVAL_KEY": SENTINEL + "ap"}):
            pad.Run.scan_out(run)
        self.assertEqual(check.Run(run.dir, {}).hits("secrets-conductor"), 1)


class OutScan(unittest.TestCase):
    """The secrets-out scan leaves the pad's pane copies out and keeps goalcup's own folders in."""

    def test_pane_copies_are_not_scanned_but_the_record_is(self):
        with tempfile.TemporaryDirectory() as d:
            for f in ("watch/pane-w1.txt", "watch/pane-3.txt", "watch/faults.jsonl", "verify/pane-x.json", "status.json"):
                os.makedirs(os.path.dirname(os.path.join(d, f)), exist_ok=True)
                open(os.path.join(d, f), "w").close()
            run = mock.Mock(run=d)
            run.path = lambda *p: os.path.join(d, *p)
            got = padrun.Run.out_paths(run)
        self.assertEqual(sorted(got), ["status.json", "verify/pane-x.json", "watch/faults.jsonl"])


class PreRows(unittest.TestCase):
    """Section 3.1, proxy-setting.sh, a row the record decides: it passes when start refused and named the file and key,
    with the output and conductor scans read; no scan is never a pass (point 4; PRD-11 acceptance 4)."""

    SCANNED = {"verify/exits.json": {"secrets-out": 0}, "verify/secrets-conductor.json": {"hits": 0}}

    def row(self, script, lines, scanned=True, **files):
        pre = {"kind": "pre", "script": script, "exit": 0}
        meta = {"connector": "qwen-code", "case": "direct", "variant": ["pre " + script], "server": "off"}
        return evaluate({"meta.json": meta, "watch/faults.jsonl": [pre] + lines, **(self.SCANNED if scanned else {}), **files})

    def test_start_refusal_names_file_and_key(self):
        said = {"kind": "start-refused", "exit": 1, "named_file": True, "named_key": True, "value_shown": False}
        self.assertEqual(self.row("proxy-setting.sh", [said])["result"], "PASS")  # no run began: no run certificate key to miss
        for bad in (dict(said, named_key=False), dict(said, exit=0), dict(said, value_shown=True)):
            self.assertEqual(self.row("proxy-setting.sh", [bad])["result"], "FAIL", bad)
        self.assertEqual(self.row("proxy-setting.sh", [])["result"], "INCONCLUSIVE")  # start never ended

    def test_start_refusal_with_no_scan_is_not_a_pass(self):  # point 4: no scan of the box's output is no evidence
        said = {"kind": "start-refused", "exit": 1, "named_file": True, "named_key": True, "value_shown": False}
        got = self.row("proxy-setting.sh", [said], scanned=False)
        self.assertEqual((got["result"], got["checks"]["C3"]), ("INCONCLUSIVE", "INCONCLUSIVE"))
        hit = self.row("proxy-setting.sh", [said], **{"verify/exits.json": {"secrets-out": 2}})
        self.assertEqual((hit["result"], hit["checks"]["C3"]), ("FAIL", "FAIL"))


class StartRefusal(unittest.TestCase):
    """pad-run: the pane's words about a refused start become booleans."""

    def run_for(self, **harness):
        run = self.enterContext(tempfile.TemporaryDirectory())
        for name, doc in (("settings.json", {"harness": harness}), ("state.json", {"home": run})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        return run, padrun.Run(run, "verify")

    def test_refusal_records_what_the_screen_showed(self):
        run, r = self.run_for()
        seen = []
        def fake(argv, **kw):
            out = "1 1" if argv[1] == "display-message" else "settings.json has a proxy key: http://" + padrun.PROXY_VALUE
            return subprocess.CompletedProcess(argv, 0, out, "")
        with mock.patch.object(padrun, "sh", fake), mock.patch.object(r, "fault", lambda kind, **kw: seen.append((kind, kw))), \
                mock.patch.object(r, "pane", lambda keep=True, tag="": fake(["tmux", "capture-pane"]).stdout):
            r.refusal()
        self.assertEqual({k: seen[0][1][k] for k in ("named_file", "named_key", "value_shown")},
                         {"named_file": True, "named_key": True, "value_shown": True})

    def test_home_is_not_beside_project(self):  # PRD-10 section 3 step 2
        run, r = self.run_for()
        self.assertNotEqual(os.path.dirname(os.path.realpath(r.project)), os.path.dirname(os.path.realpath(r.env["GOALCUP_HOME"])))

    def test_own_goalcup_calls_never_default_to_production(self):  # ledger section 7: unset is production
        for settings, want in (({"server": "off"}, "off"), ({"server": "on", "server_url": "http://srv.test"}, "http://srv.test"),
                               ({"server": "on"}, "off")):
            run = self.enterContext(tempfile.TemporaryDirectory())
            for name, doc in (("settings.json", settings), ("state.json", {})):
                with open(os.path.join(run, name), "w") as f:
                    json.dump(doc, f)
            r = padrun.Run(run, "verify")
            self.assertEqual(r.env["GOALCUP_SERVER"], want)
            self.assertEqual(r.gc_env()["GOALCUP_SERVER"], want)

    def test_slow_seal_ends_the_step_not_the_rig(self):  # section 1a: no step stops the rig
        run = self.enterContext(tempfile.TemporaryDirectory())
        for name, doc in (("settings.json", {"minutes": 1, "harness": {}, "steps": []}), ("state.json", {"pasted": 0})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        r = padrun.Run(run, "verify")
        def fake(argv, **kw):
            raise subprocess.TimeoutExpired(argv, 1)
        with mock.patch.object(padrun, "sh", fake), mock.patch.object(padrun, "tool", lambda n: "/bin/true"), \
                mock.patch.object(padrun, "wait", lambda *a: False), mock.patch.object(r, "dead", lambda: False), \
                mock.patch.object(r, "pane", lambda *a, **k: ""), mock.patch.object(r, "status", lambda: {}), \
                mock.patch.object(r, "harness_files", lambda: None), mock.patch.object(r, "wipe_secrets", lambda **k: None):
            self.assertEqual(r.seal(None)[0], "timeout")


    def test_end_screen_count_ignores_the_no_request_warnings(self):  # a warning left on the pane is not the end screen
        run = self.enterContext(tempfile.TemporaryDirectory())
        for name, doc in (("settings.json", {"minutes": 1, "harness": {}, "steps": []}), ("state.json", {"pasted": 0})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        r = padrun.Run(run, "verify")
        for screen, want in (("No model request was written yet.", None), ("No model request was written for 10 minutes, x", None),
                             ("No model request was written. h may not use the proxy", 0), ("3 requests to model hosts written", 3)):
            with mock.patch.object(padrun, "wait", lambda *a: True), mock.patch.object(padrun, "tool", lambda n: "/bin/true"), \
                    mock.patch.object(padrun, "sh", lambda argv, **kw: subprocess.CompletedProcess(argv, 0, "", "")), \
                    mock.patch.object(r, "sealed", lambda: True), \
                    mock.patch.object(r, "pane", lambda *a, **k: screen), mock.patch.object(r, "status", lambda: {}), \
                    mock.patch.object(r, "harness_files", lambda: None), mock.patch.object(r, "wipe_secrets", lambda **k: None):
                r.seal(None)
            self.assertEqual(r.st["end_screen_requests"], want, screen)


class SetupStep(unittest.TestCase):
    """pad-run: goalcup setup gets the run's connector file; a failed goalcup call shows goalcup's own last line."""

    def failed_setup(self, stderr, **settings):  # a run folder as pad stages it; goalcup setup exits 1
        run = self.enterContext(tempfile.TemporaryDirectory())
        s = dict({"harness_id": "hermes-cli", "harness": {"version_cmd": "hermes --version"}, "version": "0.22.6",
                  "key_files": []}, **settings)
        for name, doc in (("settings.json", s), ("state.json", {})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        with open(os.path.join(run, "prompt-source.txt"), "w") as f:
            f.write("task")
        os.mkdir(os.path.join(run, "keys"))
        for name in s["key_files"]:  # setup reads each into `known` before it calls goalcup
            with open(os.path.join(run, "keys", name), "w") as f:
                f.write(SENTINEL + "\n")
        r, calls = padrun.Run(run, "setup"), []
        def fake(argv, **kw):
            calls.append(argv)
            out = "Hermes 0.22.6\n" if argv[0] == "bash" else ""
            return subprocess.CompletedProcess(argv, 0 if argv[0] == "bash" else 1, out, "" if argv[0] == "bash" else stderr)
        with mock.patch.object(padrun, "sh", fake), mock.patch.object(padrun, "tool", lambda n: "/x/goalcup"), \
                self.assertRaises(padrun.Step) as got:
            r.setup(None)
        return r, calls[-1], got.exception.args

    def test_setup_gives_goalcup_the_run_s_connector_file(self):  # G1: a new id is not built in; an edited copy's no_prompts rows
        r, argv, _ = self.failed_setup("", connector="connector.toml")
        self.assertEqual(argv[1:4], ["setup", "--harness", r.path("connector.toml")])
        _, argv, _ = self.failed_setup("")
        self.assertEqual(argv[1:4], ["setup", "--harness", "hermes-cli"])  # no file: the built-in id, as before

    def test_a_failed_goalcup_call_shows_its_last_line_masked(self):  # G70; point 4
        result, saw = self.failed_setup("goalcup: a warning\ngoalcup: refused %s\n" % SENTINEL, key_files=["k"])[2]
        self.assertEqual(result, "FAIL")
        self.assertIn("goalcup: refused", saw)  # the last line, not the warning
        self.assertNotIn(SENTINEL, saw)


class PasteAndMask(unittest.TestCase):
    """RIG-8: paste waits for status.json to say recording. RIG-9: fetch credentials are never shown or written."""

    ENV = {"DATABASE_URL": "postgres://padtester:Zq7fakePw@db.fake-host-123.example.com:6543/postgres",
           "CLOUDFLARE_ACCOUNT_ID": "acct0fakeid42", "CLOUDFLARE_API_TOKEN": "tok-madeup-not-real-77"}
    VALUES = ("padtester", "Zq7fakePw", "db.fake-host-123.example.com", "acct0fakeid42", "tok-madeup-not-real-77")

    def failing(self):
        err = "psql: could not translate host name; " + " ".join(self.VALUES) + " refused"
        return subprocess.CompletedProcess(["x"], 1, "", "noise\n" + err)

    def test_said_hides_every_fetch_credential(self):
        with mock.patch.dict(os.environ, self.ENV):
            got = pad.said("server copy not fetched", self.failing())
        for v in self.VALUES:
            self.assertNotIn(v, got)
        self.assertIn("refused", got)

    def test_failed_fetch_writes_no_credential(self):
        with tempfile.TemporaryDirectory() as out, mock.patch.dict(os.environ, self.ENV), \
                mock.patch.object(pad, "call", lambda argv, timeout=None, env=None: self.failing()):
            s = pad.load_settings(dict(BASE, mode="micro", server="staging"), PADCFG)
            r = pad.Run(s, "direct", PADCFG, Walk.HARNESS, out)
            self.addCleanup(shutil.rmtree, r.tmp, True)
            r.meta["entry"] = "e" + "0" * 16
            result, text = r.step_fetch("fetch", 10)
            r.log("fetch-run host " + self.VALUES[2])
            logged = open(os.path.join(r.dir, "calls.log")).read()
        self.assertEqual(result, "FAIL")
        for v in self.VALUES:
            self.assertNotIn(v, text + logged)

    def paste_run(self, mode, dead):
        run = self.enterContext(tempfile.TemporaryDirectory())
        for name, doc in (("settings.json", {"harness": {}}), ("state.json", {"home": run})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        r = padrun.Run(run, "verify")
        r.end = time.time() + 5
        typed = []
        status = {}
        for key in check.SEAM["s4_mode"][::-1]:
            status = {key: mode if status == {} else status}
        patches = [mock.patch.object(padrun, "tool", lambda n: "/bin/true"), mock.patch.object(padrun, "wait", lambda fn, *a: fn()),
                   mock.patch.object(r, "status", lambda: status), mock.patch.object(r, "pane_exit", lambda: (dead, "1")),
                   mock.patch.object(r, "capture", lambda *a: "a cleared screen"), mock.patch.object(r, "refusal", lambda: None),
                   mock.patch.object(r, "pane", lambda *a, **k: ""), mock.patch.object(r, "daemon_check", lambda **k: None),
                   mock.patch.object(r, "type_prompt", lambda: typed.append(1) or ("ok", "typed"))]
        for p in patches:
            self.enterContext(p)
        return r, typed

    def test_paste_goes_ahead_when_status_says_recording(self):
        r, typed = self.paste_run("recording", False)
        self.assertEqual(r.paste(None)[0], "ok")
        self.assertEqual(typed, [1])

    def test_paste_on_a_dead_pane_without_recording_is_refused_at_once(self):
        r, typed = self.paste_run(None, True)
        with self.assertRaises(padrun.Step) as got:
            r.paste(None)
        self.assertEqual((got.exception.args[0], typed), ("INCONCLUSIVE", []))


class QuietKillRecovery(unittest.TestCase):
    """A quiet kill is judged on pid, mode and the closed gap; a missing new request is never a FAIL."""

    def run_recovery(self, quiet):
        run = self.enterContext(tempfile.TemporaryDirectory())
        for name, doc in (("settings.json", {"harness": {}}), ("state.json", {"home": run})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        r = padrun.Run(run, "verify")
        r.end = time.time() + 5
        r.st["kill"] = {"pid": 1, "at": time.time(), "requests": 3, "off_spans": 0, "off_ms": 0, "quiet": quiet}
        status = {}
        for p in (mock.patch.object(padrun, "wait", lambda fn, *a: fn()), mock.patch.object(r, "status", lambda: status),
                  mock.patch.object(r, "work", lambda *a: 3),
                  mock.patch.object(padrun.pc, "dig", lambda st, k: {"s4_pid": 2, "s4_mode": "recording", "s4_spans": 1,
                                                                      "s4_since": None, "s4_down_ms": 100}.get(k))):
            self.enterContext(p)
        return r

    def test_quiet_kill_without_new_work_is_inconclusive(self):
        with self.assertRaises(padrun.Step) as got:
            self.run_recovery(True).wait_recovery(None)
        self.assertEqual(got.exception.args[0], "INCONCLUSIVE")

    def test_busy_kill_without_new_work_is_inconclusive_too(self):  # the recorder is back; an idle harness is not a recorder fault
        with self.assertRaises(padrun.Step) as got:
            self.run_recovery(False).wait_recovery(None)
        self.assertEqual(got.exception.args[0], "INCONCLUSIVE")


class KillBothVerify(unittest.TestCase):
    """pad-run verify after kill-both: the row is the old entry's, so its server copy is the one compared and scanned."""

    def verify(self, **settings):
        run = self.enterContext(tempfile.TemporaryDirectory())
        for name, doc in (("settings.json", {"server": "staging", "harness": {}, "steps": ["kill-both@2"], **settings}),
                          ("state.json", {"home": run, "old": {"entry": "OLD", "run": "r1"}, "entry": "NEW", "run": "r1"})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        for n, age in (("OLD", 100), ("NEW", 0)):  # the newest entry is the one goalcup continue started
            for base in (os.path.join(run, "gc", "home", "runs", "r1", n), os.path.join(run, "fetched", n)):
                os.makedirs(base)
            with open(os.path.join(run, "gc", "home", "runs", "r1", n, "status.json"), "w") as f:
                f.write("{}")
            with open(os.path.join(run, "fetched", n, "rec.gcr.zst"), "w") as f:
                f.write("x")
            os.utime(os.path.join(run, "gc", "home", "runs", "r1", n, "status.json"), (1e9 - age, 1e9 - age))
        seen = []
        def fake(argv, **kw):
            seen.append(argv[4:])
            return subprocess.CompletedProcess(argv, 0, "{}", "")
        r = padrun.Run(run, "verify")
        with mock.patch.object(padrun, "sh", fake), mock.patch.object(padrun, "tool", lambda name: "/box/" + name), \
                mock.patch.object(r, "wipe_secrets"):
            r.verify(None)
        return run, seen

    def test_verify_judges_the_old_entry_and_its_server_copy(self):
        run, seen = self.verify()
        first = lambda word: next(a for a in seen if a[0] == word)
        check = next(a for a in seen if a[0] == "check" and "--server" in a)
        server = check[check.index("--server") + 1:]
        self.assertEqual((server[0], os.path.basename(server[2])), (os.path.join("fetched", "OLD"), "OLD"))
        self.assertIn(os.path.join("fetched", "OLD"), first("secrets"))
        self.assertEqual(first("usage")[1], os.path.join("fetched", "OLD"))
        with open(os.path.join(run, "meta-box.json")) as f:
            self.assertEqual(json.load(f)["entry"], "OLD")

    def test_keep_false_checks_each_entry_on_its_server_copy(self):  # the local parts of both entries are pruned
        _, seen = self.verify(keep=False)
        local = [a[-1] for a in seen if a[0] == "check" and "--server" not in a]
        self.assertEqual(local, [os.path.join("fetched", "OLD"), os.path.join("fetched", "NEW")])


class PrunedParts(unittest.TestCase):
    """keep false, the participant default (R20-4): the server copy is the record, and C4 needs a prune and the server's checks."""

    @staticmethod
    def row(pruned=2, equal="local part files were pruned; use the server copy", keep=False):
        entry = {"entry": "e1", "counts": {"model_requests": 5}, "checks": [{"id": "gap_has_end", "result": "pass"},
                                                                           {"id": "history_complete", "result": "pass"}]}
        server = {"entry": "e1", "checks": [{"id": "server_chunks_whole", "result": "pass"}, {"id": "server_counts_match", "result": "pass"},
                                            {"id": "server_equals_local", "result": "skip", "why": equal}]}
        return evaluate({"meta.json": {"connector": "codex-cli", "case": "direct", "server": "staging", "keep": keep, "entry": "e1",
                                       "commits_since_start": 1},
                         "verify/check-local.json": {"exit": 0, "entries": [entry]},
                         "verify/check-server.json": {"exit": 0, "entries": [server]},
                         "fetched/e1/fetch.json": {"final": "sealed", "complete": True, "model_requests": 5},
                         "watch/upload.jsonl": [{"at": "2026-10-30T10:20:00+00:00",
                                                 "upload": {"keep": keep, "final": "sealed", "pruned": {"parts": pruned}}}]})

    def test_a_pruned_row_passes_c4_on_the_server_copy(self):
        self.assertEqual(self.row()["checks"]["C4"], "PASS", self.row()["why"])
        self.assertEqual(self.row(pruned=0)["checks"]["C4"], "INCONCLUSIVE")  # nothing was pruned: the path did not run
        self.assertEqual(self.row(equal="no --local entry with this entry id")["checks"]["C4"], "FAIL")
        self.assertEqual(self.row(keep=True)["checks"]["C4"], "FAIL")  # parts kept: a skip is still a FAIL


class PrunedVerify(unittest.TestCase):
    """pad-run verify with keep false (R20-4): check-local and the record reads take the fetched copy, the local parts being gone."""

    def record_reads(self, keep):
        run = self.enterContext(tempfile.TemporaryDirectory())
        for name, doc in (("settings.json", {"server": "staging", "harness": {}, "steps": [], "keep": keep}),
                          ("state.json", {"home": run, "entry": "E", "run": "r1"})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        for base in (os.path.join(run, "gc", "home", "runs", "r1", "E"), os.path.join(run, "fetched", "E")):
            os.makedirs(base)
        with open(os.path.join(run, "gc", "home", "runs", "r1", "E", "status.json"), "w") as f:
            f.write("{}")
        with open(os.path.join(run, "fetched", "E", "rec.gcr.zst"), "w") as f:
            f.write("x")
        seen, opened = [], []
        def fake(argv, **kw):
            seen.append(argv[4:])
            return subprocess.CompletedProcess(argv, 0, "{}", "")
        def popen(argv, **kw):
            opened.append(argv[-1])
            raise OSError("no binary in a test")
        r = padrun.Run(run, "verify")
        with mock.patch.object(padrun, "sh", fake), mock.patch.object(padrun, "tool", lambda name: "/box/" + name), \
                mock.patch.object(padrun.subprocess, "Popen", popen), mock.patch.object(r, "wipe_secrets"):
            r.verify(None)
        local = next(a for a in seen if a[0] == "check" and "--server" not in a)
        return local[-1], opened[-1]

    def test_keep_false_checks_the_server_copy(self):
        self.assertEqual(self.record_reads(False), (os.path.join("fetched", "E"), os.path.join("fetched", "E")))
        self.assertEqual([os.path.basename(p) for p in self.record_reads(True)], ["E", "E"])
        self.assertNotEqual(self.record_reads(True)[0], os.path.join("fetched", "E"))


class PushRow(unittest.TestCase):
    """R20-6 with R20-9: a row that names a repository starts with --repo; only such a row reads and plants the push token."""

    TOKEN = "github_pat_11PADSENTINEL0push"

    def test_repo_needs_here_and_a_server(self):
        for raw in (dict(BASE, repo="o/r"), dict(BASE, repo="o/r", where="here", mode="micro"), dict(BASE, repo="no-slash", where="here")):
            with self.assertRaises(pad.Usage, msg=raw):
                pad.load_settings(raw, PADCFG)
        self.assertEqual(pad.load_settings(dict(BASE, repo="o/r", where="here"), PADCFG)["repo"], "o/r")

    def setup_keys(self, push, **row):  # pad's setup step here, with ~/.pad-keys holding claude and push: the keys it copied
        home = self.enterContext(tempfile.TemporaryDirectory())
        os.mkdir(os.path.join(home, ".pad-keys"), 0o700)
        key_file(os.path.join(home, ".pad-keys"))
        with open(os.path.join(home, ".pad-keys", "push"), "w") as f:
            f.write(push + "\n")
        os.chmod(os.path.join(home, ".pad-keys", "push"), 0o600)
        out = self.enterContext(tempfile.TemporaryDirectory())
        ok = lambda argv, timeout=None, env=None: subprocess.CompletedProcess(argv, 0, 'PADSTEP {"result": "ok"}', "")  # noqa: E731
        with mock.patch.dict(os.environ, {"HOME": home}), mock.patch.object(pad, "call", ok):
            r = pad.Run(pad.load_settings(dict(BASE, where="here", **row), PADCFG), "direct", PADCFG, Walk.HARNESS, out)
            self.addCleanup(shutil.rmtree, r.tmp, True)
            try:
                r.step_setup("setup", 60)
            finally:
                if r.box_dir:
                    self.addCleanup(shutil.rmtree, r.box_dir, True)
        return sorted(os.listdir(os.path.join(r.box_dir, "keys")))

    def test_the_push_token_is_read_only_for_a_row_with_a_repository(self):  # R20-9
        self.assertEqual(self.setup_keys("ghp_classic"), ["claude"])
        self.assertEqual(self.setup_keys(self.TOKEN, repo="o/r"), ["claude", "push"])
        with self.assertRaises(pad.Refused):
            self.setup_keys("ghp_classic", repo="o/r")

    def plant(self, **settings):  # pad-run's plant() with keys/push as pad copies it: the .env.local lines and the known values
        run = self.enterContext(tempfile.TemporaryDirectory())
        for name, doc in (("settings.json", dict({"harness": {}}, **settings)), ("state.json", {})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        os.makedirs(os.path.join(run, "keys"))
        os.makedirs(os.path.join(run, "project"))
        with open(os.path.join(run, "keys", "push"), "w") as f:
            f.write("GH_TOKEN=%s\n" % self.TOKEN)
        r = padrun.Run(run, "setup")
        known, _ = r.plant()
        with open(os.path.join(r.project, ".env.local")) as f:
            return [ln for ln in f.read().splitlines() if ln.startswith("GH_TOKEN=")], known

    def test_the_push_token_is_planted_and_known(self):
        lines, known = self.plant(repo="o/r")
        self.assertEqual(lines, ["GH_TOKEN=" + self.TOKEN])  # goalcup's folder check wants exactly one
        self.assertIn(self.TOKEN, known)
        lines, known = self.plant()
        self.assertEqual(lines, [])
        self.assertNotIn(self.TOKEN, known)

    def test_the_git_scan_keeps_only_known_hits(self):  # code the agent wrote may hold shapes; C3 counts shape hits
        run = self.enterContext(tempfile.TemporaryDirectory())
        for name, doc in (("settings.json", {"server": "off", "harness": {}, "steps": [], "repo": "o/r"}),
                          ("state.json", {"home": run, "entry": "E", "run": "r1"})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        os.makedirs(os.path.join(run, "gc", "home", "runs", "r1", "E"))
        with open(os.path.join(run, "gc", "home", "runs", "r1", "E", "status.json"), "w") as f:
            f.write("{}")
        answer = {"known_hits": [{"form": "raw", "n": 1}], "shape_hits": [{"kind": "jwt", "n": 4}]}
        def fake(argv, **kw):
            git = "-" in argv and "secrets" in argv
            return subprocess.CompletedProcess(argv, 2 if git else 0, json.dumps(answer) if git else "{}", "")
        r = padrun.Run(run, "verify")  # Popen: git cat-file, and the start event read, which finds nothing
        with mock.patch.object(padrun, "sh", fake), mock.patch.object(padrun.subprocess, "run", fake), \
                mock.patch.object(padrun, "tool", lambda name: "/box/" + name), mock.patch.object(padrun.subprocess, "Popen"), \
                mock.patch.object(r, "wipe_secrets"):
            r.verify(None)
        with open(r.path("verify", "secrets-git.json")) as f:
            self.assertEqual(json.load(f), {"known_hits": [{"form": "raw", "n": 1}]})
        with open(r.path("verify", "exits.json")) as f:
            self.assertEqual(json.load(f)["secrets-git"], 2)


class RigFaults(unittest.TestCase):
    """Rung 2 rig faults: a named user agent and a plain refusal text (RIG-5), a dead pane ends the wait (RIG-6),
    DATABASE_URL only for fetch-run (RIG-7)."""

    def test_approve_names_itself_and_hides_the_secrets(self):
        import http.server
        import threading
        seen = {}

        class H(http.server.BaseHTTPRequestHandler):
            def do_POST(self):
                seen["ua"] = self.headers.get("user-agent")
                self.rfile.read(int(self.headers.get("content-length") or 0))
                self.send_response(403)
                self.end_headers()
                self.wfile.write(b"error code: 1010\n")

            def log_message(self, *a):
                pass

        srv = http.server.HTTPServer(("127.0.0.1", 0), H)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        self.addCleanup(srv.server_close)
        self.addCleanup(srv.shutdown)
        env = {"GOALCUP_TEST_APPROVAL_KEY": "fake-key-not-a-secret", "GOALCUP_TEST_MEMBER_ID": "fake-member-not-real"}
        with mock.patch.dict(os.environ, env), mock.patch.dict(pad.SERVERS, {"t": "http://127.0.0.1:%d" % srv.server_port}):
            got = pad.approve("t", "ABCD-EFGH")
        self.assertTrue(seen["ua"].startswith("goalcup-pad"))
        self.assertIn("403", got)
        self.assertNotIn("fake-key-not-a-secret", got)
        self.assertNotIn("fake-member-not-real", got)

    def test_database_url_reaches_only_fetch_run(self):
        with mock.patch.dict(os.environ, {"DATABASE_URL": "postgres://fake-not-a-secret"}):
            self.assertIn("DATABASE_URL", pad.env_without(set(pad.NEVER_IN_BOX) - set(pad.FETCH)))
            self.assertNotIn("DATABASE_URL", pad.env_without())

    def test_dead_pane_ends_the_wait_at_once(self):
        run = self.enterContext(tempfile.TemporaryDirectory())
        for name, doc in (("settings.json", {"harness": {}}), ("state.json", {"home": run})):
            with open(os.path.join(run, name), "w") as f:
                json.dump(doc, f)
        r = padrun.Run(run, "verify")
        r.end = time.time() + 120

        def stub(screen):
            def fake(argv, **kw):
                return subprocess.CompletedProcess(argv, 0, "1 1" if argv[1] == "display-message" else screen, "")
            return fake
        with mock.patch.object(padrun, "sh", stub("starting\nsettings.json refused\nPane is dead (status 1, Sun Nov  1 10:00:00 2026)\n")), mock.patch.object(r, "fault", lambda *a, **k: None):
            t0 = time.time()
            with self.assertRaises(padrun.Step) as cm:
                r.until("Recording in chat mode", "none")
        self.assertLess(time.time() - t0, 5)
        self.assertTrue(cm.exception.args[1].startswith("start-refused"))
        self.assertIn("settings.json refused", cm.exception.args[1])
        self.assertNotIn("Pane is dead", cm.exception.args[1])
        with mock.patch.object(padrun, "sh", stub("x\n")):  # server off: the status wait ends on the dead pane too
            self.assertTrue(r.recording_or_dead())
        faults = []  # server off: a refused start is raised and written, not typed into a dead pane
        r.s = {"server": "off", "harness_id": "x"}
        typed = []
        with mock.patch.object(padrun, "sh", stub("starting\nsettings.json refused\nPane is dead (status 1, Sun Nov  1 10:00:00 2026)\n")), \
                mock.patch.object(padrun, "tool", lambda n: n), mock.patch.object(r, "need", lambda *a, **k: None), \
                mock.patch.object(r, "gc_env", lambda *a, **k: {}), mock.patch.object(r, "daemon_check", lambda: typed.append("d")), \
                mock.patch.object(r, "type_prompt", lambda: typed.append("t")), mock.patch.object(r, "fault", lambda *a, **k: faults.append(a)):
            t0 = time.time()
            with self.assertRaises(padrun.Step) as cm:
                r.start(None)
        self.assertLess(time.time() - t0, 5)
        self.assertTrue(cm.exception.args[1].startswith("start-refused"))
        self.assertEqual(typed, [])
        self.assertTrue(any(a and a[0] == "start-refused" for a in faults))
        with mock.patch.object(padrun, "sh", stub("Recording in chat mode\n")):
            self.assertTrue(r.until("Recording in chat mode", "none"))


class PinnedModel(unittest.TestCase):
    """The cheapest-model rule: the harness toml pins the main model, the row meta carries it, C5 warns of a different one."""

    @staticmethod
    def row(pinned, recorded, case="direct", read=True):
        use = {"tokens": {"merged": {"input": 9, "output": 9}}, "coverage": {"unattributed": 0},
               "threads": [{"parent": None, "models": {"m": 3}, "wire_calls": 3}, {"parent": "t0", "models": {"m": 2}, "wire_calls": 2}]}
        if read:
            use["models"] = [{"model": m, "tokens": {"input": 1}} for m in recorded]
        return evaluate({"meta.json": {"connector": "claude-code-cli", "case": case, "model_host": "api.example", "server": "off",
                                       "keep": True, "entry": "e1", "commits_since_start": 1, "pinned_model": pinned, "started": "2026-10-30T10:00:00+00:00"},
                         "verify/check-local.json": {"exit": 1, "entries": [{"entry": "e1", "counts": {"model_requests": 5}, "checks": []}]},
                         "verify/usage/e1.json": use})

    def test_listed_warn_does_not_fail_a_gateway_row(self):  # another model-hosts list: a Warn, never a C1 FAIL
        def why(result):
            e = {"entry": "e1", "counts": {"model_requests": 5}, "checks": [{"id": "listed_hosts_decrypted", "result": result}]}
            return " ".join(evaluate({"meta.json": {"connector": "claude-code-cli", "case": "gateway", "server": "off", "keep": True,
                                                    "entry": "e1", "commits_since_start": 1, "started": "2026-10-30T10:00:00+00:00"},
                                      "verify/check-local.json": {"exit": 0, "entries": [e]}})["why"])
        self.assertNotIn("listed_hosts_decrypted", why("warn"))
        self.assertIn("listed_hosts_decrypted fail", why("fail"))

    def test_c5_follows_the_pin(self):
        bad = self.row("claude-haiku-5-5", ["claude-opus-5-5"])
        self.assertEqual(bad["checks"]["C5"], "PASS")  # a warning line, never a verdict by itself
        self.assertIn("recorded model claude-opus-5-5, pinned claude-haiku-5-5", " ".join(bad["why"]))
        self.assertEqual(bad["facts"]["pinned_model"], "claude-haiku-5-5")
        self.assertEqual(self.row("claude-haiku-5-5", ["claude-haiku-5-5"])["checks"]["C5"], "PASS")
        self.assertEqual(self.row("anthropic/claude-haiku-5.5", ["claude-haiku-5.5"], "gateway")["checks"]["C5"], "PASS")
        self.assertEqual(self.row(" claude-haiku-5-5 ", ["anthropic/claude-haiku-5-5"])["checks"]["C5"], "PASS")
        self.assertEqual(self.row("claude-haiku-5-5", ["claude-haiku-5-5", "claude-opus-5-5"])["checks"]["C5"], "PASS")

    def test_no_models_read_or_no_pin_says_nothing(self):
        for pin, recorded, read in (("claude-haiku-5-5", [], True), ("claude-haiku-5-5", [], False), (None, ["claude-opus-5-5"], True)):
            self.assertNotIn("pinned", " ".join(self.row(pin, recorded, read=read)["why"]), (pin, recorded, read))


class MiniFixRound(unittest.TestCase):
    """Mini-wave fixes: goose plain count, task-log subagents, OpenClaw redaction data, setup script without provider keys."""

    def test_shape_only_plain_hit_does_not_undo_the_stated_loss(self):  # T3
        shape = {"kind": "generic_secret_assignment", "in": "e1/1.3/deltas", "sha12": "a" * 12, "n": 1}
        row = evaluate({"meta.json": {"connector": "goose-cli", "case": "direct", "known_box": True, "entry": "e1",
                                      "mask_values": {"workspace": 2, "env": 0, "harness": 0, "skipped": 0}},  # exact values on: the old plain count of a shape hit failed here
                        "verify/secrets.json": {"known_hits": [], "shape_hits": [shape], "big_masks": [], "masks": dict(SecretCheck.PLANTED)},
                        "verify/secrets-plain.json": {"known_hits": [], "shape_hits": [shape], "big_masks": []},
                        "verify/secrets-conductor.json": {"hits": 0},
                        "verify/exits.json": {"secrets": 2, "secrets-out": 0, "secrets-plain": 2}})
        self.assertEqual(row["checks"]["C3"], "PASS", row["why"])

    def usage_row(self, flag, harness="hermes-cli"):
        use = {"tokens": {"merged": {"input": 9, "output": 9}}, "coverage": {"unattributed": 0},
               "threads": [{"parent": None, "models": {"m": 3}, "wire_calls": 3}, {"parent": "t0", "models": {}, "wire_calls": 0}]}
        meta = {"connector": harness, "case": "direct", "known_box": True, "entry": "e1", "commits_since_start": 1}
        if flag:
            meta["subagents_by_task_log"] = True
        return evaluate({"meta.json": meta, "verify/usage/e1.json": use,
                         "verify/check-local.json": {"exit": 1, "entries": [{"entry": "e1", "counts": {"model_requests": 5}, "checks": []}]}})

    def test_task_log_subagents_need_no_calls(self):  # T4
        row = self.usage_row(True)
        self.assertNotEqual(row["checks"]["C2"], "FAIL", row["why"])
        self.assertNotEqual(row["checks"]["C5"], "FAIL", row["why"])
        self.assertTrue(any("subagents shown by their task logs, not tied to calls" in w for w in row["why"]), row["why"])
        other = self.usage_row(False, "gemini-cli")  # the rule stays for every other harness
        self.assertEqual(other["checks"]["C2"], "FAIL")
        self.assertEqual(other["checks"]["C5"], "FAIL")

    def child_row(self, child, calls, root={}, delegations=None, case="direct", gaps=None):
        """A task-log harness row: one parent thread, one child thread with this window, these call rows."""
        use = {"tokens": {"merged": {"input": 9, "output": 9}}, "coverage": {"unattributed": 0},
               "threads": [dict({"parent": None, "models": {"m": 3}, "wire_calls": 3}, **root), dict({"parent": "t0", "models": {}, "wire_calls": 0}, **child)]}
        meta = {"connector": "hermes-cli", "case": case, "known_box": True, "entry": "e1", "commits_since_start": 1,
                "subagents_by_task_log": True}
        files = {"meta.json": meta, "verify/usage/e1.json": use,
                 "verify/check-local.json": {"exit": 1, "entries": [{"entry": "e1", "counts": {"model_requests": 5}, "checks": []}]}}
        if calls is not None:
            files["verify/usage/e1.calls.jsonl"] = [{"k": "call", "leg": "wire", "t0": t} for t in calls]
        if delegations is not None:
            files["verify/delegation-windows.json"] = delegations
        if gaps is not None:
            files["verify/gaps.json"] = gaps
        return evaluate(files)

    def test_task_log_child_needs_a_wire_call_in_its_window(self):  # Task 44
        window = {"first": "2026-11-01T10:00:00Z", "last": "2026-11-01T10:05:00Z"}
        proven = self.child_row(window, ["2026-11-01T10:02:00Z"])
        self.assertNotIn("INCONCLUSIVE", " ".join(w for w in proven["why"] if w.startswith("C2")), proven["why"])
        for calls in (["2026-11-01T11:00:00Z"], [], None):  # none inside the window, no wire calls, no call rows
            row = self.child_row(window, calls)
            self.assertEqual(row["checks"]["C2"], "INCONCLUSIVE", (calls, row["why"]))
        row = self.child_row({}, ["2026-11-01T10:02:00Z"])  # no window on the child or its parent
        self.assertEqual(row["checks"]["C2"], "INCONCLUSIVE", row["why"])
        # The parent's own call span never stands in for a child: it always holds the parent's calls.
        span = {"first": "2026-11-01T10:00:00Z", "last": "2026-11-01T10:05:00Z"}
        row = self.child_row({}, ["2026-11-01T10:02:00Z"], span)
        self.assertEqual(row["checks"]["C2"], "INCONCLUSIVE", row["why"])

    def test_hermes_task_log_accepts_wire_evidence_for_its_delegation(self):
        window = {"first": "2026-11-01T10:00:00Z", "last": "2026-11-01T10:05:00Z"}
        call = "2026-11-01T10:02:00Z"
        row = self.child_row({}, [call], delegations={"t0": window})
        self.assertEqual(row["checks"]["C2"], "PASS", row["why"])
        row = self.child_row({}, [call], delegations={"another-delegation": window})
        self.assertEqual(row["checks"]["C2"], "INCONCLUSIVE", row["why"])
        row = self.child_row({}, ["2026-11-01T10:06:00Z"], delegations={"t0": window})
        self.assertEqual(row["checks"]["C2"], "INCONCLUSIVE", row["why"])

    def test_hermes_task_log_can_prove_its_observed_window_before_delegation_ends(self):
        child = {"id": "t0/task-0"}
        window = {"first": "2026-11-01T10:01:00Z", "last": "2026-11-01T10:03:00Z"}
        row = self.child_row(child, ["2026-11-01T10:02:00Z"], delegations={"t0/task-0": window})
        self.assertEqual(row["checks"]["C2"], "PASS", row["why"])
        row = self.child_row(child, ["2026-11-01T10:02:00Z"], delegations={"t0/task-1": window})
        self.assertEqual(row["checks"]["C2"], "INCONCLUSIVE", row["why"])
        # The child's own window wins over its wider delegation's: a call elsewhere in the delegation proves nothing.
        wide = {"first": "2026-11-01T10:00:00Z", "last": "2026-11-01T10:05:00Z"}
        row = self.child_row(child, ["2026-11-01T10:04:00Z"], delegations={"t0/task-0": window, "t0": wide})
        self.assertEqual(row["checks"]["C2"], "INCONCLUSIVE", row["why"])

    def test_hermes_recorded_task_window_requires_an_intact_stream(self):
        part = {"k": "part", "boot": 0, "wall": "2026-11-01T10:00:00Z", "mono": 0}
        opened = {"k": "open", "sid": 7, "skind": "native", "meta": {"path": "delegation:d/task-0.log", "from": 0}}
        first = {"k": "data", "sid": 7, "t": 60_000000000, "off": 0, "len": 8}
        last = {"k": "data", "sid": 7, "t": 180_000000000, "off": 8, "len": 4}
        end = {"k": "end", "sid": 7, "reason": "complete", "seen": 12}
        self.assertEqual(padrun.observed_task_windows([part, opened, first, last, end]), {
            "d/task-0": {"first": "2026-11-01T10:01:00+00:00", "last": "2026-11-01T10:03:00+00:00"}})
        self.assertEqual(padrun.observed_task_windows([part, opened, first, dict(last, off=9), end]), {})
        self.assertEqual(padrun.observed_task_windows([part, opened, first, last, dict(end, reason="cut_at_seal")]), {})

    def test_hermes_dodger_needs_pinned_bytes_inside_its_delegation(self):
        windows = {"t0": {"first": "2026-11-01T10:00:00Z", "last": "2026-11-01T10:05:00Z"}}
        tunnel = {"reason": "pinned", "start": "2026-11-01T10:01:00Z", "end": "2026-11-01T10:02:00Z", "lost": 12}
        row = self.child_row({}, [], delegations=windows, case="dodger", gaps=[tunnel])
        self.assertEqual(row["checks"]["C2"], "PASS", row["why"])
        for gap in (dict(tunnel, end="2026-11-01T10:06:00Z"), dict(tunnel, lost=0), dict(tunnel, reason="tls_refused")):
            row = self.child_row({}, [], delegations=windows, case="dodger", gaps=[gap])
            self.assertEqual(row["checks"]["C2"], "INCONCLUSIVE", row["why"])
        row = self.child_row({}, [], delegations=windows, gaps=[tunnel])
        self.assertEqual(row["checks"]["C2"], "INCONCLUSIVE", row["why"])

    def test_hermes_delegation_window_uses_complete_snapshots_from_both_ends(self):
        path = "delegation-manifest:delegate/manifest.json"
        opened = {"delegation_id": "delegate", "started": "2026-11-01 10:00:00"}
        ended = dict(opened, completed="2026-11-01 10:05:00")
        texts = {"0.1": json.dumps(opened), "1.1": json.dumps(ended), "1.2": json.dumps(ended)}

        def part(boot):
            return {"k": "part", "boot": boot}

        def snapshot(boot, sid, ns, reason="complete"):
            size = len(texts[f"{boot}.{sid}"].encode())
            return [{"k": "open", "sid": sid, "skind": "snapshot",
                     "meta": {"path": path, "mtime_ns": ns, "size": size}},
                    {"k": "end", "sid": sid, "reason": reason, "seen": size}]

        ns = 1793527200_000000000
        first = [part(0)] + snapshot(0, 1, ns)
        last = [part(1)] + snapshot(1, 1, ns + 300_000000000)
        cut = snapshot(1, 2, ns + 100_000000000, "cut_at_seal")
        self.assertEqual(padrun.delegation_windows(first + last + cut, texts.get), {
            "delegate": {"first": "2026-11-01T10:00:00+00:00", "last": "2026-11-01T10:05:00+00:00"}})
        self.assertEqual(padrun.delegation_windows(last, texts.get), {})
        self.assertEqual(padrun.delegation_windows(first + [part(1)] + cut, texts.get), {})

    def test_pad_copies_the_task_log_flag_and_openclaw_claims_no_redaction(self):  # T4, T1
        import tomllib
        here = os.path.join(os.path.dirname(os.path.abspath(__file__)), "harnesses")
        with open(os.path.join(here, "hermes-cli.toml"), "rb") as f:
            self.assertIs(tomllib.load(f).get("subagents_by_task_log"), True)
        with open(os.path.join(here, "openclaw-cli.toml"), "rb") as f:
            oc = tomllib.load(f)
        self.assertFalse(oc.get("redacts_kinds"))  # no kind passes C3 on an inference

    def test_setup_script_never_prints_the_environment(self):  # T7
        here = os.path.dirname(os.path.abspath(__file__))
        with open(os.path.join(here, "prompts", "pad-setup-check.sh")) as f:
            code = [ln for ln in f.read().splitlines() if not ln.lstrip().startswith("#")]
        text = "\n".join(code)
        for bad in ("env", "printenv", "set", "export", "declare", "API_KEY", "/proc/"):
            self.assertNotRegex(text, r"(^|[\s|;&(])%s($|[\s|;&)=])" % bad if bad.isalpha() else bad, bad)
        self.assertIn(".env.local", text)


class WorkEvidence(unittest.TestCase):
    """A row that committed nothing yet but made many model requests did work; one with neither did not (W2)."""

    def row(self, commits, reqs, native=1, calls=None):
        use = {"verify/usage/e1.json": {"coverage": {"native_calls": calls}, "tokens": {"merged": {"input": 9, "output": 9}}}} if calls is not None else {}
        return evaluate({"meta.json": {"connector": "codex-cli", "case": "direct", "known_box": True, "entry": "e1",
                                       "commits_since_start": commits}, **use,
                         "verify/check-local.json": {"exit": 0, "entries": [{"entry": "e1", "counts": {"model_requests": reqs, "native_files": native},
                                                                              "checks": []}]},
                         "verify/exits.json": {"secrets": 0, "secrets-out": 0, "secrets-plain": 0}})

    def test_many_requests_without_commits_is_work(self):
        row = self.row(0, 380, calls=40)
        self.assertFalse(any("did no work" in w for w in row["why"]), row["why"])  # the fixture has no S6 checks, so C1 stays INCONCLUSIVE for its own reason

    def test_many_requests_without_a_tool_turn_or_commit_is_no_work(self):  # chat only, or a permission-screen retry loop (W3)
        row = self.row(0, 380, native=0)
        self.assertEqual(row["checks"]["C1"], "INCONCLUSIVE")
        self.assertTrue(any("tool turn none" in w for w in row["why"]), row["why"])

    def test_a_native_session_file_alone_is_not_a_tool_turn(self):  # Codex whose model never answered still leaves a session file
        row = self.row(0, 380, native=1)
        self.assertTrue(any("tool turn none" in w for w in row["why"]), row["why"])
        row = self.row(0, 380, native=1, calls=0)
        self.assertTrue(any("tool turn none" in w for w in row["why"]), row["why"])

    def test_wire_threads_with_parents_are_a_tool_turn_without_a_native_reader(self):  # S1: opencode, 479 requests, linked subagents, no native stream
        use = {"tokens": {"merged": {"input": 9, "output": 9}}, "coverage": {"unattributed": 0},
               "threads": [{"parent": None, "models": {"m": 400}, "wire_calls": 400}, {"parent": "t0", "models": {"m": 79}, "wire_calls": 79}]}
        row = evaluate({"meta.json": {"connector": "opencode-cli", "case": "direct", "known_box": True, "entry": "e1", "commits_since_start": 0},
                        "verify/usage/e1.json": use,
                        "verify/check-local.json": {"exit": 0, "entries": [{"entry": "e1", "counts": {"model_requests": 479}, "checks": []}]},
                        "verify/exits.json": {"secrets": 0, "secrets-out": 0, "secrets-plain": 0}})
        self.assertFalse(any("did no work" in w for w in row["why"]), row["why"])

    def test_few_requests_without_commits_is_no_work(self):
        row = self.row(0, 4)
        self.assertEqual(row["checks"]["C1"], "INCONCLUSIVE")
        self.assertTrue(any("commits since start 0" in w and "model requests 4" in w for w in row["why"]), row["why"])


class PromptVariant(unittest.TestCase):
    """rung1x item 10, sweep2: opencode refused, qwen asked, copilot ran half the script. Same task, plants named as fake."""

    def test_fixture_prompt_keeps_the_smoke_task(self):
        path = os.path.join(HERE, "prompts", "smoke-fixture.txt")
        text = open(path).read()
        smoke = open(os.path.join(HERE, "prompts", "smoke.txt")).read()
        for part in ("sh ./pad-setup-check.sh", "one subagent", "count.txt", "commit count.txt", "fake", "Do not stop to ask"):
            self.assertIn(part, text)
        self.assertIn(" ".join(smoke.split()), " ".join(text.split()))  # the smoke task word for word
        self.assertEqual(pad.load_settings(dict(BASE, prompt=path), PADCFG)["prompt"], path)


class KeyFileMerge(unittest.TestCase):
    def kimi_line(self):
        return pad.read_toml(os.path.join(HERE, "harnesses", "kimi-code-cli.toml"))["key_line"].replace("{key}", "PADSENTINEL")

    def test_key_text_keeps_the_row_setup_wrote(self):
        out = padrun.key_text("/iso/config.toml", 'default_permission_mode = "auto"\n', self.kimi_line())
        self.assertIn('default_permission_mode = "auto"', out)
        self.assertIn('api_key = "PADSENTINEL"', out)
        self.assertLess(out.index("default_permission_mode"), out.index("[providers.deepseek]"))

    def test_key_text_same_key_once_pad_value_wins(self):
        out = padrun.key_text("/iso/config.toml", 'default_model = "other"\n', self.kimi_line())
        self.assertEqual(out.count("default_model"), 1)
        self.assertIn('default_model = "ds"', out)

    def test_key_text_with_no_old_file_is_the_line(self):
        self.assertEqual(padrun.key_text("/iso/.env", "", "AI_GATEWAY_API_KEY=PADSENTINEL"), "AI_GATEWAY_API_KEY=PADSENTINEL\n")
        self.assertEqual(json.loads(padrun.key_text("/h/auth.json", "", '{"deepseek": {"type": "api", "key": "K"}}')),
                         {"deepseek": {"type": "api", "key": "K"}})


class RunAll(unittest.TestCase):
    def tearDown(self):
        pad.STOP.clear()

    def go(self, s, cases, walk=None):
        log, gate = [], threading.Barrier(2)

        class Fake:
            def __init__(self, s, case, *_):
                self.case = case

            def walk(self):
                log.append("s " + self.case)
                if walk:
                    walk(self, log, gate)
                else:
                    time.sleep(0.05)
                log.append("e " + self.case)
                return "PASS", self.case

        with mock.patch.object(pad, "Run", Fake):
            pad.run_all(s, {}, {}, "/o", [(c, "1") for c in cases])
        return log

    def test_signed_in_home_runs_cases_in_order(self):
        self.assertEqual(self.go({"goalcup_home": "/h"}, ["direct", "dodger"]), ["s direct", "e direct", "s dodger", "e dodger"])

    def test_without_home_runs_together(self):
        def meet(run, log, gate):  # both walks must be inside at once, or the barrier breaks
            gate.wait(5)

        log = self.go({}, ["direct", "dodger"], meet)
        self.assertEqual(sorted(log[:2]), ["s direct", "s dodger"])

    def test_stop_skips_later_case(self):
        seen = []

        def walk(run, log, gate):
            seen.append((run.case, pad.STOP.is_set()))
            pad.STOP.set()

        self.go({"goalcup_home": "/h"}, ["direct", "dodger"], walk)
        self.assertEqual(seen, [("direct", False), ("dodger", True)])


class Matrix(unittest.TestCase):
    """G.20: a versions list runs every case at every version, case-major; without one, the pin."""

    HARNESS = dict(Walk.HARNESS, version="0.22.5")

    def test_pairs(self):
        s = pad.load_settings(dict(BASE, case="all", versions=["0.22.5", "0.22.6"]), PADCFG)
        self.assertEqual(pad.case_list(s, self.HARNESS)[0], [(c, v) for c in ("direct", "gateway", "dodger") for v in ("0.22.5", "0.22.6")])

    def test_version_and_versions_conflict(self):
        with self.assertRaises(pad.Usage):
            pad.load_settings(dict(BASE, version="0.22.5", versions=["0.22.6"]), PADCFG)

    def test_bad_version_string(self):
        for bad in (["1; rm"], [], "0.22.5", [5]):
            with self.assertRaises(pad.Usage, msg=bad):
                pad.load_settings(dict(BASE, versions=bad), PADCFG)

    def test_no_list_gives_the_pin(self):
        self.assertEqual(pad.case_list(pad.load_settings(dict(BASE), PADCFG), self.HARNESS)[0], [("direct", "0.22.5")])
        self.assertEqual(pad.case_list(pad.load_settings(dict(BASE, version="0.1"), PADCFG), self.HARNESS)[0], [("direct", "0.1")])

    def test_sandbox_refuses_a_version_off_the_pin(self):  # no install step in the box (G.21 not built)
        d = self.enterContext(tempfile.TemporaryDirectory())
        f = os.path.join(d, "s.toml")
        with open(f, "w") as fh:
            fh.write('harness = "hermes-cli"\nkey = "deepseek"\nmode = "micro"\nversions = ["0.22.5", "0.22.6"]\n')
        with mock.patch.object(pad, "run_all", side_effect=AssertionError("ran")), mock.patch("sys.stderr", io.StringIO()):
            self.assertEqual(pad.main(["pad", f]), 2)

    def test_run_carries_its_version(self):
        s = pad.load_settings(dict(BASE, versions=["0.22.5", "0.22.6"]), PADCFG)
        r = pad.Run(s, "direct", PADCFG, self.HARNESS, self.enterContext(tempfile.TemporaryDirectory()), "0.22.6")
        self.addCleanup(shutil.rmtree, r.tmp, True)
        self.assertEqual((r.s["version"], r.s["version_required"]), ("0.22.6", True))


class HerePath(unittest.TestCase):
    """here_path: a here run's harness is the build in these folders, first on PATH (in pad-run's shells, after the pad's build)."""

    def test_accepts_existing_dirs(self):
        d = self.enterContext(tempfile.TemporaryDirectory())
        self.assertEqual(pad.load_settings(dict(BASE, where="here", here_path=[d]), PADCFG)["here_path"], [d])

    def test_refuses_relative_missing_or_sandbox(self):
        d = self.enterContext(tempfile.TemporaryDirectory())
        for where, got in (("here", ["bin"]), ("here", [d + "/none"]), ("here", d), ("sandbox", [d])):
            with self.assertRaises(pad.Usage, msg=(where, got)):
                pad.load_settings(dict(BASE, where=where, here_path=got), PADCFG)

    def test_dirs_come_first_on_path(self):
        d = self.enterContext(tempfile.TemporaryDirectory())
        seen = []

        def fake(argv, timeout=None, env=None):
            seen.append(env)
            return subprocess.CompletedProcess(argv, 0, 'PADSTEP {"result": "ok"}', "")
        with tempfile.TemporaryDirectory() as out, mock.patch.dict(os.environ, {"PATH": "/usr/bin:/bin"}), \
                mock.patch.object(pad, "call", fake):
            r = pad.Run(pad.load_settings(dict(BASE, mode="micro", where="here", here_path=[d]), PADCFG), "direct", PADCFG, Walk.HARNESS, out)
            self.addCleanup(shutil.rmtree, r.tmp, True)
            r.box_dir = out
            r.box("setup", 10)
        self.assertEqual(seen[0]["PATH"], d + os.pathsep + "/usr/bin:/bin")


def executables(folder, *names):
    os.makedirs(folder, exist_ok=True)
    for name in names:
        with open(os.path.join(folder, name), "w") as f:
            f.write("#!/bin/sh\nexit 0\n")
        os.chmod(os.path.join(folder, name), 0o755)


class OwnBuild(unittest.TestCase):
    """The pad runs only goalcup and goalcup-verify from its own checkout build, never one found on PATH."""

    def test_tool_takes_only_the_pad_build(self):
        home, other, build = (self.enterContext(tempfile.TemporaryDirectory()) for _ in range(3))
        executables(other, "goalcup", "goalcup-verify")  # an installed release, on PATH
        executables(os.path.join(home, ".local", "bin"), "goalcup", "goalcup-verify")  # where install.sh puts it
        env = {k: v for k, v in os.environ.items() if k != "PAD_BIN"}
        with mock.patch.dict(os.environ, dict(env, HOME=home, PATH=other + os.pathsep + env.get("PATH", "")), clear=True):
            self.assertEqual([padrun.tool(n) for n in ("goalcup", "goalcup-verify")], [None, None])
            executables(os.path.join(home, "bin"), "goalcup")  # in a box, pad puts the build in ~/bin
            self.assertEqual(padrun.tool("goalcup"), os.path.join(home, "bin", "goalcup"))
            executables(build, "goalcup")
            with mock.patch.dict(os.environ, {"PAD_BIN": build}):  # here: the build pad names
                self.assertEqual([padrun.tool(n) for n in ("goalcup", "goalcup-verify")], [os.path.join(build, "goalcup"), None])

    def test_build_comes_first_on_the_shell_path(self):  # exec scripts and the harness call a bare goalcup on it
        build, d = (self.enterContext(tempfile.TemporaryDirectory()) for _ in range(2))
        for here_path in ([], [d]):  # here: then the terminal's own PATH, where setup found the harness version
            with tempfile.TemporaryDirectory() as run, mock.patch.dict(os.environ, {"PAD_BIN": build, "PATH": "/usr/bin:/bin"}):
                with open(os.path.join(run, "settings.json"), "w") as f:
                    json.dump({"here_path": here_path, "harness": {}, "server": "off"}, f)
                with open(os.path.join(run, "state.json"), "w") as f:
                    f.write("{}")
                pr = padrun.Run(run, "start")
                for clean in (True, False):  # the exec and pre scripts' shell; the launch shell's exports
                    self.assertEqual(pr.gc_env(clean).get("PATH"), os.pathsep.join([build] + here_path + ["/usr/bin:/bin"]))

    def test_missing_binary_stops_before_launch(self):
        d = self.enterContext(tempfile.TemporaryDirectory())
        build = os.path.join(d, "build")
        executables(build, "goalcup")
        for where in ("here", "sandbox"):
            f = os.path.join(d, where + ".toml")
            with open(f, "w") as fh:
                fh.write('harness = "codex-cli"\nkey = "none"\nmode = "micro"\nwhere = "%s"\nbuild = "%s"\n' % (where, build))
            err = io.StringIO()
            with mock.patch.object(pad, "run_all", side_effect=AssertionError("launched")), contextlib.redirect_stderr(err):
                self.assertEqual(pad.main(["pad", f]), 2, where)
            self.assertIn("goalcup-verify", err.getvalue())
            self.assertEqual(len(err.getvalue().strip().splitlines()), 1)


TEMPLATE = os.path.join(pad.REPO, "skills", "adding-a-capture-harness", "templates", "pad-harness.toml")
# Keys the pad reads that the template leaves out today; the skill's rewrite adds them, then this set goes.
NOT_YET_IN_TEMPLATE = {"exit_pause", "kill_minutes", "not_supported", "pad_only", "redacts_kinds", "redacts_tool_output",
                       "release_versions", "resubmit_delay", "subagents_by_task_log"}


class HarnessFiles(unittest.TestCase):
    """The offline check: the template and every harness file load with tomllib and hold only keys the pad reads."""

    def test_template_shows_every_key_the_pad_reads(self):
        t = pad.read_toml(TEMPLATE)
        shown = set(t) | {k for c in ("direct", "gateway") for k in t.get(c) or {}}
        self.assertEqual(shown | NOT_YET_IN_TEMPLATE, pad.HARNESS_KEYS | pad.CASE_KEYS)

    def test_template_and_harness_files_hold_only_known_keys(self):
        template = TEMPLATE
        files = sorted(glob.glob(os.path.join(HERE, "harnesses", "*.toml"))) + [template]
        self.assertGreater(len(files), 10)
        for f in files:
            pad.read_harness(f)
        d = self.enterContext(tempfile.TemporaryDirectory())
        for text in ('versoin = "1"\n', '[direct]\nmodle = "m"\n'):
            with open(os.path.join(d, "x.toml"), "w") as fh:
                fh.write(text)
            with self.assertRaises(pad.Usage, msg=text):
                pad.read_harness(os.path.join(d, "x.toml"))


class Image(unittest.TestCase):
    """image reads each harness file's version, version_cmd and install with tomllib: inline comments are fine. A fake
    node plays sbx.mjs (create, exec, snapshot); no box, no network."""

    def image(self, harnesses, exec_):
        """image on harness files {name: text}; exec_ is the fake node's exec arm ($5 the script, $D the temp dir)."""
        d = self.enterContext(tempfile.TemporaryDirectory())
        here, fake = os.path.join(d, "pad"), os.path.join(d, "bin")
        os.makedirs(os.path.join(here, "harnesses"))
        os.makedirs(fake)
        shutil.copy(os.path.join(HERE, "image"), here)
        for name, text in harnesses.items():
            with open(os.path.join(here, "harnesses", name + ".toml"), "w") as f:
                f.write(text)
        with open(os.path.join(fake, "node"), "w") as f:
            f.write('#!/bin/sh\ncase "$2" in create) echo \'{"name":"b"}\' ;; snapshot) echo \'{"snapshot":"s"}\' ;;\n'
                    "exec) %s ;; esac\n" % exec_)
        os.chmod(os.path.join(fake, "node"), 0o755)
        r = subprocess.run(["bash", os.path.join(here, "image")], capture_output=True, text=True, timeout=60,
                           env=dict(os.environ, PATH=fake + os.pathsep + os.environ["PATH"], D=d))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        return d, r.stdout

    def test_reads_a_commented_harness_file(self):
        d, _ = self.image({"x-cli": 'version = "1.2.3"   # the pin\nversion_cmd = "x --version"  # prints it\n'
                                    "install = 'npm i -g \"x@1.2.3\"'  # one line\n[direct]  # the vendor\nmodel = \"m\"\n"},
                          'cat "$5" >> "$D/seen.sh"')  # keeps each script
        with open(os.path.join(d, "seen.sh")) as f:
            script = f.read()
        self.assertIn('npm i -g "x@1.2.3"', script)
        self.assertIn("check x-cli x\\ --version 1.2.3", script)

    def test_a_harness_not_at_its_pin_is_named_and_the_snapshot_still_written(self):
        files = {n: "version = %r\nversion_cmd = %r\ninstall = %r\n" % t for n, t in {  # (pin, version_cmd, install)
            "broken": ("2.0.0", "echo none", "echo boom; false"), "flaky": ("1.0.0", "echo 1.0.0", "false"),
            "ok": ("1.2.3", "echo ok 1.2.3", "true"), "old": ("3.0.0", "echo 2.9.0", "true")}.items()}
        d, out = self.image(files, 'case " $* " in *" --sudo "*) ;; *) mkdir -p "$D/home"; HOME="$D/home" bash "$5" ;; esac')
        with open(os.path.join(d, "pad", "image.id")) as f:
            self.assertEqual(f.read(), "s\n")
        left = [ln.split(":", 2)[2].split() for ln in out.splitlines() if ln.startswith("image: not at its pin:")]
        self.assertEqual(left, [["broken", "old"]], out)  # flaky's install failed, but its pin works

class SnippetFill(unittest.TestCase):
    def test_fill_leaves_env_references_alone(self):
        t = '{"w": "{workspace}", "h": "{home}/x", "k": "${AI_GATEWAY_API_KEY}", "e": "{env:DEEPSEEK_API_KEY}"}'
        self.assertEqual(json.loads(padrun.fill(t, "/iso", "/run/project")),
                         {"w": "/run/project", "h": "/iso/x", "k": "${AI_GATEWAY_API_KEY}", "e": "{env:DEEPSEEK_API_KEY}"})


class ExitKeys(unittest.TestCase):
    def sent(self, keys, dies_after=None):
        r = object.__new__(padrun.Run)
        r.h, r.tmux, r.fault, r.status = {"exit_keys": keys}, "t", lambda *a, **k: None, lambda: {}
        sent, sleeps = [], []
        r.dead = lambda: dies_after is not None and len(sent) >= dies_after
        def sh(cmd, *a, **k):
            if "send-keys" in cmd:
                sent.append(cmd[-1])
            return subprocess.CompletedProcess(cmd, 0, "", "")
        with mock.patch.object(padrun, "sh", sh), mock.patch.object(padrun.time, "sleep", sleeps.append):
            r.exit_harness()
        return sent, sleeps

    def test_list_items_go_one_by_one_with_a_pause(self):
        sent, sleeps = self.sent(["/quit", "\\r"])
        self.assertEqual(sent, ["/quit", "Enter"])
        self.assertIn(1.0, sleeps)

    def test_string_form_is_unchanged(self):
        self.assertEqual(self.sent("/exit\\r")[0], ["/exit", "Enter"])
        self.assertEqual(self.sent("\\003\\003")[0], ["\x03\x03"])

    def test_harness_gone_mid_list_gets_no_more_keys(self):
        self.assertEqual(self.sent(["/quit", "\\r"], dies_after=1)[0], ["/quit"])

    def test_codex_data(self):
        h = pad.read_toml(os.path.join(HERE, "harnesses", "codex-cli.toml"))
        self.assertEqual(h["exit_keys"], ["/quit", "\\r"])
        cfg = pad.read_toml(os.path.join(HERE, "harnesses", "gateway", "codex-config.toml"))
        self.assertEqual(h["gateway"]["model"], cfg["model"])  # owner rule 19:17Z, conductor note 22:00Z, gw3 PASS 20:27Z


class SelftestOfflineC3(unittest.TestCase):
    """The selftest must prove a known-value hit maps to C3 FAIL and a deltas-only one to the stated-loss PASS, offline."""

    def test_selftest_has_the_two_offline_c3_controls_and_they_read_as_wanted(self):
        st = load("padselftest", "selftest")
        labels = [c[0] for c in st.OFFLINE]
        self.assertEqual(labels, ["C3-body", "C3-deltas"])
        got = st.run_offline_controls()
        self.assertEqual(got["C3-body"]["state"], "PASS", got["C3-body"])  # control passes = C3 read FAIL as wanted
        self.assertEqual(got["C3-deltas"]["state"], "PASS", got["C3-deltas"])
        self.assertIn("C3 FAIL", got["C3-body"]["saw"])
        self.assertIn("C3 PASS", got["C3-deltas"]["saw"])
        self.assertIn("split in streamed reply", got["C3-deltas"]["saw"])

    def test_an_offline_control_that_reads_wrong_is_a_fail(self):
        st = load("padselftest2", "selftest")
        st.OFFLINE[:] = [("C3-body", st.OFFLINE[0][1], "PASS", None)]  # wanted PASS, but a request-body hit reads FAIL
        self.assertEqual(st.run_offline_controls()["C3-body"]["state"], "FAIL")


class CleanupListCoversIndexBox(unittest.TestCase):
    """The cleanup list must confirm the index box (pad-dbf-<id>) gone too, not only the run box."""

    def cleanup(self, idx_status):
        with tempfile.TemporaryDirectory() as out:
            s = pad.load_settings(dict(BASE, mode="micro"), PADCFG)
            s["where"] = "sandbox"
            r = pad.Run(s, "direct", PADCFG, Walk.HARNESS, out)
            self.addCleanup(shutil.rmtree, r.tmp, True)
            r.tried = True
            idx = "pad-dbf-" + r.name[len("pad-"):]

            def fake(argv, timeout=None, env=None):
                out_ = ""
                if argv[2] == "list":
                    rows = [{"name": r.name, "status": "stopped"}, {"name": idx, "status": idx_status}]
                    out_ = "\n".join(json.dumps(x) for x in rows)
                return subprocess.CompletedProcess(argv, 0, out_, "")
            with mock.patch.object(pad, "call", fake):
                res, saw = r.step_cleanup()
        return res, saw, idx

    def test_live_index_box_is_left_and_named(self):
        res, saw, idx = self.cleanup("running")
        self.assertEqual(res, "left", saw)
        self.assertIn("left: " + idx, saw)

    def test_stopped_index_box_is_gone(self):
        res, saw, _ = self.cleanup("stopped")
        self.assertEqual(res, "ok", saw)
        self.assertIn("list shows no live box", saw)


class ExtractRefuses(unittest.TestCase):
    def test_no_data_filter(self):
        with mock.patch.object(pad, "tarfile", types.SimpleNamespace(open=tarfile.open)):
            self.assertRaises(pad.Refused, pad.extract, "x.tar", "dest")


class QueueAtomic(unittest.TestCase):
    def test_replace_is_used(self):
        with tempfile.TemporaryDirectory() as d:
            with open(os.path.join(d, "row.json"), "w") as f:
                json.dump({"facts": {"provider_errors": {"429": 9}, "wire_requests": 10}}, f)
            path = os.path.join(d, "queue.json")
            with mock.patch.object(pad.os, "replace", wraps=os.replace) as rep:
                pad.downgrade_if_429("deepseek", d, d)
            rep.assert_called_once_with(path + ".tmp", path)
            with open(path) as f:
                self.assertEqual(json.load(f), {"downgraded": ["deepseek"]})


class StagePad(unittest.TestCase):
    def test_untracked_and_rows_stay_out(self):
        with tempfile.TemporaryDirectory() as repo, tempfile.TemporaryDirectory() as dest:
            for name in ("pad-run", "rows/pad-rows.jsonl", "test_x.py", "notes.txt"):
                p = os.path.join(repo, "scripts/pad", name)
                os.makedirs(os.path.dirname(p), exist_ok=True)
                open(p, "w").close()
            subprocess.run(["git", "-C", repo, "init", "-q"], check=True)
            subprocess.run(["git", "-C", repo, "add", "scripts/pad/pad-run", "scripts/pad/rows", "scripts/pad/test_x.py"], check=True)
            self.assertEqual(pad.stage_pad(dest, repo), ["scripts/pad/pad-run"])
            self.assertTrue(os.path.isfile(os.path.join(dest, "scripts/pad/pad-run")))
            self.assertFalse(os.path.exists(os.path.join(dest, "scripts/pad/notes.txt")))

    def test_not_a_git_checkout_refuses(self):
        with tempfile.TemporaryDirectory() as repo, tempfile.TemporaryDirectory() as dest:
            with mock.patch.dict(os.environ, {"GIT_CEILING_DIRECTORIES": os.path.dirname(repo)}), self.assertRaises(pad.Refused):
                pad.stage_pad(dest, repo)


if __name__ == "__main__":
    unittest.main()
