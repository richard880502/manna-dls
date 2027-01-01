#!/usr/bin/env python3
"""Decides whether a push to main may reuse the checks its pull request already passed.

    python3 .github/scripts/reuse_pr_checks.py --needs '{"web":"true","api":"false",…}'

Prints `reuse=true` and `image=<name>@sha256:…` only when every condition below is proven, else
`reuse=false` and the reason (on stderr). Anything unknown, missing or failing means a full run, so
a mistake here costs time and never skips a check:

- the commit is the merge of one pull request into main, from this repository (not a fork);
- that pull request's last CI run succeeded, and tested exactly this commit's files (git tree).
  The tree includes .github/, so the workflow was the same one too;
- every check main needs ran there and succeeded. Main compares with the `deploy` branch, so it can
  need a check the pull request skipped;
- the push changes nothing that decides the build caches' keys or contents, and main has the caches
  those checks start from. Only a full run on main saves them where every pull request can read them.

Standard library and the preinstalled `gh` only, so the workflow needs no setup step.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

WORKFLOW = ".github/workflows/ci.yml"
# The docker job of a pull request uploads this: {"tree": …, "digest": "sha256:…"}.
ARTIFACT = "tested-image"
# Changing one of these can change a cache: main has to build, to save the one PRs read.
CACHE_INPUTS = [
    WORKFLOW,
    "Dockerfile",
    "rust-toolchain.toml",
    "api/Cargo.toml",
    "api/Cargo.lock",
    "web/package.json",
    "web/pnpm-lock.yaml",
    "memory-sidecar/requirements.txt",
]
WEB = "Web (lint, typecheck, build)"
LINT = "API (fmt, clippy)"
MEMORY = "Graphiti adapter (contract and real database)"
DOCKER = "Docker image builds"
# What the keys of the slow checks' caches on main start with. GitHub evicts caches (unused for a
# week, or over the repository's limit), and a main that only reuses would never save them again.
# The small pnpm and pip caches are left out: without them a run is only seconds slower.
RUST_CACHES = {LINT: "v0-rust-api-lint-Linux-x64-", "API tests": "v0-rust-optimized-api-Linux-x64-"}
DOCKER_CACHE = "index-manna-image-"
# Checks that run in parts: "API tests (2/5)".
PARTS = re.compile(r"(API tests|Web tests) \((\d+)/(\d+)\)")


class FullRun(Exception):
    """Why the checks have to run again."""


def required_jobs(needs):
    """The checks this push needs, by the same rules as the `if:` lines in ci.yml."""
    on = {name for name, value in needs.items() if value == "true"}
    jobs = set()
    if on & {"web", "ci"}:
        jobs |= {WEB, "Web tests"}
    if on & {"api", "ci"}:
        jobs |= {LINT, "API tests"}
    if on & {"memory", "ci"}:
        jobs.add(MEMORY)
    if on & {"app", "ci"}:
        jobs.add(DOCKER)
    return jobs


def check_jobs(required, jobs):
    """Every required check is there and succeeded; checks in parts must be complete."""
    passed = {j["name"] for j in jobs if j.get("conclusion") == "success"}
    for job in jobs:
        if job.get("conclusion") not in ("success", "skipped"):
            raise FullRun(f"{job['name']}: {job.get('conclusion')}")
    parts = [m.groups() for m in map(PARTS.fullmatch, passed) if m]
    for check in {check for check, _, _ in parts}:
        totals = {int(total) for name, _, total in parts if name == check}
        done = {int(part) for name, part, _ in parts if name == check}
        if len(totals) == 1 and done == set(range(1, totals.pop() + 1)):
            passed.add(check)
    missing = sorted(required - passed)
    if missing:
        raise FullRun(f"the pull request did not run: {', '.join(missing)}")


def find_pull(pulls, repo, sha):
    merged = [
        p
        for p in pulls
        if p.get("merged_at") and p.get("merge_commit_sha") == sha and p["base"]["ref"] == "main"
    ]
    if len(merged) != 1:
        raise FullRun("not the merge of one pull request")
    if ((merged[0]["head"].get("repo") or {}).get("full_name")) != repo:
        raise FullRun("the pull request came from a fork")
    return merged[0]


def find_run(runs, repo):
    runs = [
        r
        for r in runs
        if r.get("path", "").split("@")[0] == WORKFLOW
        and r.get("event") == "pull_request"
        and (r.get("head_repository") or {}).get("full_name") == repo
    ]
    if not runs:
        raise FullRun("no CI run for the pull request's last commit")
    run = max(runs, key=lambda r: r["id"])
    if run.get("status") != "completed" or run.get("conclusion") != "success":
        raise FullRun(f"the pull request's last CI run: {run.get('conclusion') or run.get('status')}")
    return run


def check_caches(api, required, pull):
    """Main has the caches the required checks start from."""
    if not api.caches("refs/heads/main", DOCKER_CACHE):
        raise FullRun(f"main has no {DOCKER_CACHE}* cache")
    for check in sorted(required & set(RUST_CACHES)):
        prefix = RUST_CACHES[check]
        main = api.caches("refs/heads/main", prefix)
        if not main:
            raise FullRun(f"main has no {prefix}* cache")
        # The pull request saves its own only when main's did not match exactly: main may still have
        # just an older one, when the run that should have saved the new one failed.
        if set(api.caches(f"refs/pull/{pull['number']}/merge", prefix)) - set(main):
            raise FullRun(f"main has only an older {prefix}* cache")


def decide(api, repo, sha, tree, needs, changed):
    """The digest of the image to reuse; raises FullRun otherwise. `api` reads GitHub."""
    required = required_jobs(needs)
    if DOCKER not in required:
        raise FullRun("no image needed, so nothing slow to reuse")
    inputs = sorted(set(changed) & set(CACHE_INPUTS))
    if inputs:
        raise FullRun(f"main has to save new build caches: {', '.join(inputs)} changed")
    pull = find_pull(api.pulls(sha), repo, sha)
    run = find_run(api.runs(pull["head"]["sha"]), repo)
    check_jobs(required, api.jobs(run["id"]))
    check_caches(api, required, pull)
    tested = api.tested_image(run["id"])
    if tested.get("tree") != tree:
        raise FullRun("the pull request was tested with different files (main moved since)")
    digest = tested.get("digest") or ""
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
        raise FullRun("the pull request published no image")
    return digest


class GitHub:
    def __init__(self, repo):
        self.repo = repo

    def _get(self, path):
        out = subprocess.run(
            ["gh", "api", f"repos/{self.repo}/{path}"],
            check=True, capture_output=True, text=True, timeout=30,
        ).stdout
        return json.loads(out)

    def pulls(self, sha):
        return self._get(f"commits/{sha}/pulls")

    def runs(self, head_sha):
        return self._get(f"actions/runs?head_sha={head_sha}&event=pull_request&per_page=100")["workflow_runs"]

    def jobs(self, run_id):
        page = self._get(f"actions/runs/{run_id}/jobs?filter=latest&per_page=100")
        if page["total_count"] != len(page["jobs"]):
            raise FullRun("too many jobs to check")
        return page["jobs"]

    def caches(self, ref, prefix):
        page = self._get(f"actions/caches?ref={ref}&key={prefix}&per_page=100")
        return [c["key"] for c in page["actions_caches"] if c["ref"] == ref and c["key"].startswith(prefix)]

    def tested_image(self, run_id):
        with tempfile.TemporaryDirectory() as folder:
            subprocess.run(
                ["gh", "run", "download", str(run_id), "-R", self.repo, "-n", ARTIFACT, "-D", folder],
                check=True, capture_output=True, text=True, timeout=60,
            )
            return json.loads((Path(folder) / "tested-image.json").read_text())


def git(*args):
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout.strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--needs", required=True, help="the path filters' outputs, as JSON")
    args = parser.parse_args()
    repo = os.environ["GITHUB_REPOSITORY"]
    try:
        digest = decide(
            GitHub(repo),
            repo,
            git("rev-parse", "HEAD"),
            git("rev-parse", "HEAD^{tree}"),
            json.loads(args.needs),
            git("diff", "--name-only", "HEAD^1", "HEAD").splitlines(),
        )
    except Exception as error:  # noqa: BLE001 - whatever went wrong, run everything
        reason = error if isinstance(error, FullRun) else f"{type(error).__name__}: {error}"
        print(f"Full run: {reason}", file=sys.stderr)
        print("reuse=false")
        return
    print(f"Reusing the pull request's checks and image {digest}", file=sys.stderr)
    print("reuse=true")
    print(f"image=ghcr.io/{repo.lower()}@{digest}")


if __name__ == "__main__":
    main()
