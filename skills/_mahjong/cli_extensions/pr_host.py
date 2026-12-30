#!/usr/bin/env python3
"""Single entrypoint for `pr` hosting operations: detect host from `origin` and invoke `gh`.

Supported hosts:
- `github.com` -> `gh`
- Any other host -> fail closed rather than guessing where to publish a PR.

Subcommands print a JSON object (`find` prints a JSON array):
  host                                          Detect hosting platform from origin
  find    --branch B                            List open PRs for branch B
  create  --branch B --base main --title T --body-file F   Create a Draft PR
  edit    --pr N --title T --body-file F        Update title and body without changing Draft status
  view    --pr N                                Read back title, body, head, state, base, isDraft, mergeCommit
  ready   --pr N                                Mark a Draft PR ready for review
  comment --pr N --body-file F                  Post a top-level PR comment
  request-review --pr N                         Request automated review (GitHub Copilot)
  metrics --pr N                                Fetch PR review metrics
  rerun   --run-id N                            Rerun failed GitHub Actions jobs
  merge   --pr N --head SHA [--admin]           Squash-merge matching head SHA and read back
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from pr_host_common import HostError, Remote  # noqa: E402

GITHUB_HOST = "github.com"

REMOTE_RE = re.compile(
    r"^(?:(?:https?|ssh)://(?:[^@/]+@)?(?P<h1>[^/:]+)(?::\d+)?/|[^@\s]+@(?P<h2>[^:/]+):)(?P<path>.+?)(?:\.git)?/?$"
)


def _strip_credentials(url: str) -> str:
    return re.sub(r"(?<=://)[^@/]+@", "", url)


def parse_remote(url: str) -> Remote:
    """Parse https, ssh, or scp-style Git remote URLs while stripping credentials."""
    match = REMOTE_RE.match(url.strip())
    if not match:
        raise HostError(f"cannot parse origin URL: {_strip_credentials(url)}")
    host = (match.group("h1") or match.group("h2")).lower()
    return Remote(
        host=host,
        path=match.group("path"),
        url=_strip_credentials(url.strip()),
    )


def origin_remote(repo: Path | None = None) -> Remote:
    cmd = ["git", "remote", "get-url", "origin"]
    if repo is not None:
        cmd[1:1] = ["-C", str(repo)]
    done = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if done.returncode != 0:
        raise HostError(f"failed to read origin remote: {done.stderr.strip()}")
    return parse_remote(done.stdout)


def _gh(*args: str) -> str:
    done = subprocess.run(["gh", *args], capture_output=True, text=True, check=False)
    if done.returncode != 0:
        raise HostError(f"gh {' '.join(args)} failed: {done.stderr.strip()}")
    return done.stdout


class GitHubHost:
    name = "github"

    def __init__(self, remote: Remote):
        self.remote = remote

    def find(self, branch: str) -> list[dict]:
        return json.loads(
            _gh(
                "pr",
                "list",
                "--head",
                branch,
                "--state",
                "open",
                "--json",
                "number,title,url,isDraft",
            )
        )

    def create(self, branch: str, base: str, title: str, body_file: str) -> dict:
        out = _gh(
            "pr",
            "create",
            "--draft",
            "--head",
            branch,
            "--base",
            base,
            "--title",
            title,
            "--body-file",
            body_file,
        )
        url = out.strip().splitlines()[-1].strip() if out.strip() else ""
        number = url.rstrip("/").rsplit("/", 1)[-1]
        if not number.isdigit():
            raise HostError(f"gh pr create did not return a PR URL: {out.strip()!r}")
        return {"number": int(number), "url": url, "isDraft": True}

    def edit(self, pr: str, title: str, body_file: str) -> dict:
        _gh("pr", "edit", pr, "--title", title, "--body-file", body_file)
        return {"number": int(pr)}

    def view(self, pr: str) -> dict:
        data = json.loads(
            _gh(
                "pr",
                "view",
                pr,
                "--json",
                "number,url,title,body,headRefName,headRefOid,state,baseRefName,isDraft,mergedAt,mergeCommit",
            )
        )
        merge_commit = data.get("mergeCommit") or {}
        data["mergeCommit"] = (
            merge_commit.get("oid") if isinstance(merge_commit, dict) else merge_commit
        )
        return data

    def ready(self, pr: str) -> dict:
        _gh("pr", "ready", pr)
        return {"number": int(pr), "isDraft": False}

    def comment(self, pr: str, body_file: str) -> dict:
        _gh("pr", "comment", pr, "--body-file", body_file)
        return {"number": int(pr)}

    def request_review(self, pr: str) -> dict:
        try:
            _gh("pr", "edit", pr, "--add-reviewer", "@copilot")
        except HostError:
            _gh("pr", "edit", pr, "--add-reviewer", "copilot-pull-request-reviewer")
        return {"number": int(pr), "reviewer": "copilot"}

    def merge(self, pr: str, head: str, admin: bool) -> dict:
        args = ["pr", "merge", pr, "--squash"]
        if admin:
            args.append("--admin")
        _gh(*args, "--delete-branch=false", "--match-head-commit", head)
        return self.view(pr)

    def rerun(self, run_id: str) -> dict:
        _gh("run", "rerun", run_id, "--failed")
        return {"runId": int(run_id)}

    def metrics(self, pr: str) -> dict:
        reviews = json.loads(
            _gh("api", f"repos/{{owner}}/{{repo}}/pulls/{pr}/reviews?per_page=100", "--paginate")
        )
        threads = json.loads(
            _gh("api", f"repos/{{owner}}/{{repo}}/pulls/{pr}/comments?per_page=100", "--paginate")
        )
        info = json.loads(
            _gh(
                "pr",
                "view",
                pr,
                "--json",
                "baseRefName,headRefOid,additions,deletions,changedFiles,mergedAt",
            )
        )
        return {"info": info, "reviews": reviews, "threads": threads}


def detect(repo: Path | None = None) -> GitHubHost:
    remote = origin_remote(repo)
    if remote.host == GITHUB_HOST:
        return GitHubHost(remote)
    raise HostError(
        f"unsupported hosting platform: {remote.host} (origin = {remote.url}); only {GITHUB_HOST} is supported"
    )


def run(args: argparse.Namespace, host: GitHubHost) -> object:
    command = args.command
    if command == "host":
        return {"host": host.name, "remote": host.remote.url, "path": host.remote.path}
    if command == "find":
        return host.find(args.branch)
    if command == "create":
        return host.create(args.branch, args.base, args.title, args.body_file)
    if command == "edit":
        return host.edit(args.pr, args.title, args.body_file)
    if command == "view":
        return host.view(args.pr)
    if command == "ready":
        return host.ready(args.pr)
    if command == "comment":
        return host.comment(args.pr, args.body_file)
    if command == "request-review":
        return host.request_review(args.pr)
    if command == "merge":
        return host.merge(args.pr, args.head, args.admin)
    if command == "metrics":
        return host.metrics(args.pr)
    if command == "rerun":
        return host.rerun(args.run_id)
    raise HostError(f"unknown subcommand: {command}")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("host")
    sub.add_parser("find").add_argument("--branch", required=True)

    create = sub.add_parser("create")
    create.add_argument("--branch", required=True)
    create.add_argument("--base", default="main")
    create.add_argument("--title", required=True)
    create.add_argument("--body-file", required=True)

    edit = sub.add_parser("edit")
    edit.add_argument("--pr", required=True)
    edit.add_argument("--title", required=True)
    edit.add_argument("--body-file", required=True)

    for name in ("view", "ready", "request-review", "metrics"):
        sub.add_parser(name).add_argument("--pr", required=True)

    rerun = sub.add_parser("rerun")
    rerun.add_argument("--run-id", required=True)

    comment = sub.add_parser("comment")
    comment.add_argument("--pr", required=True)
    comment.add_argument("--body-file", required=True)

    merge = sub.add_parser("merge")
    merge.add_argument("--pr", required=True)
    merge.add_argument("--head", required=True, help="full 40-character commit SHA")
    merge.add_argument("--admin", action="store_true", help="pass --admin to gh pr merge")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if getattr(args, "head", None) is not None and not re.fullmatch(
        r"[0-9a-f]{40}", args.head
    ):
        print("error: --head must be a full 40-character lowercase SHA", file=sys.stderr)
        return 2
    try:
        payload = run(args, detect())
    except HostError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    print(json.dumps(payload, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
