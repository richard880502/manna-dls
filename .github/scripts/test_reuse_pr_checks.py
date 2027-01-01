"""python3 -m unittest discover -s .github/scripts"""

import copy
import re
import unittest

import reuse_pr_checks as r

REPO, SHA, TREE = "o/r", "c" * 40, "t" * 40
DIGEST = "sha256:" + "a" * 64
ALL = {"web": "true", "api": "true", "app": "true", "ci": "false", "memory": "false", "sidecar": "false"}


def job(name, conclusion="success"):
    return {"name": name, "conclusion": conclusion}


class Api:
    """One pull request whose checks all passed; each test breaks one thing."""

    def __init__(self):
        self.pull = {
            "merged_at": "x", "merge_commit_sha": SHA, "base": {"ref": "main"},
            "head": {"sha": "h", "repo": {"full_name": REPO}},
        }
        self.run = {
            "id": 7, "path": r.WORKFLOW, "event": "pull_request", "status": "completed",
            "conclusion": "success", "head_repository": {"full_name": REPO},
        }
        self.run_list = [self.run]
        self.job_list = [job("Detect changed paths"), job(r.WEB), job(r.LINT), job(r.DOCKER)]
        self.job_list += [job(f"API tests ({n}/5)") for n in range(1, 6)]
        self.job_list += [job("Web tests (1/2)"), job("Web tests (2/2)"), job(r.MEMORY, "skipped")]
        self.tested = {"tree": TREE, "digest": DIGEST}

    def pulls(self, sha):
        return [self.pull]

    def runs(self, head_sha):
        return self.run_list

    def jobs(self, run_id):
        return self.job_list

    def tested_image(self, run_id):
        return self.tested

    def set_job(self, name, conclusion):
        next(j for j in self.job_list if j["name"] == name)["conclusion"] = conclusion


class Decide(unittest.TestCase):
    def setUp(self):
        self.api = Api()

    def decide(self, needs=ALL, changed=("api/src/lib.rs",)):
        return r.decide(self.api, REPO, SHA, TREE, needs, changed)

    def full_run(self, reason, **kwargs):
        with self.assertRaisesRegex(r.FullRun, reason):
            self.decide(**kwargs)

    def test_same_files_all_passed(self):
        self.assertEqual(self.decide(), DIGEST)

    def test_different_files(self):
        self.api.tested["tree"] = "u" * 40
        self.full_run("different files")

    def test_no_image(self):
        self.api.tested["digest"] = ""
        self.full_run("no image")

    def test_digest_is_not_a_digest(self):
        self.api.tested["digest"] = DIGEST + "\nreuse=true"
        self.full_run("no image")

    def test_direct_push(self):
        self.api.pulls = lambda sha: []
        self.full_run("not the merge")

    def test_commit_only_mentioned_by_a_pull_request(self):
        self.api.pull["merge_commit_sha"] = "d" * 40
        self.full_run("not the merge")

    def test_fork(self):
        self.api.pull["head"]["repo"]["full_name"] = "x/r"
        self.full_run("fork")

    def test_deleted_fork(self):
        self.api.pull["head"]["repo"] = None
        self.full_run("fork")

    def test_no_run(self):
        self.api.run_list = []
        self.full_run("no CI run")

    def test_other_workflow_does_not_count(self):
        self.api.run["path"] = ".github/workflows/coolify-check.yml"
        self.full_run("no CI run")

    def test_last_run_failed_after_an_earlier_success(self):
        later = {**copy.deepcopy(self.api.run), "id": 8, "conclusion": "failure"}
        self.api.run_list = [later, self.api.run]
        self.full_run("failure")

    def test_still_running(self):
        self.api.run.update(status="in_progress", conclusion=None)
        self.full_run("in_progress")

    def test_failed_and_cancelled_checks(self):
        for conclusion in ("failure", "cancelled", "timed_out", None):
            self.api.set_job(r.WEB, conclusion)
            self.full_run("Web")

    def test_main_needs_a_check_the_pull_request_skipped(self):
        self.full_run("Graphiti", needs={**ALL, "memory": "true"})
        self.api.set_job(r.WEB, "skipped")
        self.full_run("Web")

    def test_workflow_change_needs_every_check(self):
        self.full_run("Graphiti", needs={**ALL, "ci": "true"})
        self.api.set_job(r.MEMORY, "success")
        self.assertEqual(self.decide(needs={**ALL, "ci": "true"}), DIGEST)

    def test_a_part_of_the_tests_is_missing(self):
        every = self.api.job_list
        for part, check in (("API tests (2/5)", "API tests"), ("Web tests (2/2)", "Web tests")):
            self.api.job_list = [j for j in every if j["name"] != part]
            self.full_run(f"did not run: {check}$")

    def test_renamed_check(self):
        self.api.job_list[1]["name"] = "Web"
        self.full_run("Web")

    def test_cache_inputs(self):
        for path in r.CACHE_INPUTS:
            self.full_run("caches", changed=[path])

    def test_docs_only(self):
        self.full_run("nothing slow", needs=dict.fromkeys(ALL, "false"))

    def test_api_error_is_not_a_reuse(self):
        def broken(_):
            raise OSError("rate limit")

        self.api.runs = broken
        with self.assertRaises(OSError):  # main() turns any exception into reuse=false
            self.decide()


class Workflow(unittest.TestCase):
    text = (r.Path(__file__).parents[1] / "workflows/ci.yml").read_text()

    def test_deploy_waits_for_every_check(self):
        jobs = set(re.findall(r"^  ([\w-]+):\n    name:", self.text, re.M))
        waits = re.search(r"^  deploy:\n(?:.*\n)*?    needs: \[(.+)\]", self.text, re.M)[1]
        # `stats` only reports the size of the change.
        self.assertEqual(jobs - {"deploy", "stats"}, set(waits.split(", ")))

    def test_names_match_the_script(self):
        # A renamed job would only ever cause full runs; notice it here instead.
        for name in (r.WEB, r.LINT, r.MEMORY, r.DOCKER, "API tests (${{ matrix.part }}/5)", "Web tests (${{ matrix.part }}/2)"):
            self.assertTrue(f"    name: {name}\n" in self.text, name)


if __name__ == "__main__":
    unittest.main()
