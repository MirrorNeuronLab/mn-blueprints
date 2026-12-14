#!/usr/bin/env python3
"""Replay pending public changes onto production without changing development."""

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path


class PromotionError(RuntimeError):
    pass


def git(repo, *args, data=None, binary=False):
    result = subprocess.run(
        ["git", "-C", str(repo), *args],
        input=data,
        capture_output=True,
        text=not binary,
        check=False,
    )
    if result.returncode:
        detail = result.stderr.decode(errors="replace") if binary else result.stderr
        raise PromotionError(f"git {args[0]} failed in {repo}: {detail.strip()}")
    return result.stdout if binary else result.stdout.strip()


def object_exists(repo, name):
    return (
        subprocess.run(
            ["git", "-C", str(repo), "cat-file", "-e", name],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        ).returncode
        == 0
    )


def ancestor(repo, older, newer):
    return (
        subprocess.run(
            ["git", "-C", str(repo), "merge-base", "--is-ancestor", older, newer],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        ).returncode
        == 0
    )


def promote(root, dry_run):
    if git(root, "rev-parse", "--show-toplevel") != str(root.resolve()):
        raise PromotionError("Run this script from the catalog checkout")
    if git(root, "symbolic-ref", "--short", "HEAD") != "development":
        raise PromotionError("Switch the catalog checkout to development first")
    if git(
        root,
        "status",
        "--porcelain",
        "--untracked-files=normal",
        "--ignore-submodules=all",
    ):
        raise PromotionError("Commit or stash catalog changes before promoting")
    for state in (
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-merge",
        "rebase-apply",
    ):
        if (root / git(root, "rev-parse", "--git-path", state)).exists():
            raise PromotionError("Finish the in-progress Git operation first")
    if git(root, "for-each-ref", "--format=%(worktreepath)", "refs/heads/main"):
        raise PromotionError("Switch the worktree using main to another branch first")
    source = git(root, "rev-parse", "development")
    remote = git(root, "remote", "get-url", "--push", "origin")

    with tempfile.TemporaryDirectory(prefix="mn-public-promotion-") as folder:
        candidate = Path(folder) / "catalog"
        git(
            root,
            "clone",
            "--quiet",
            "--shared",
            "--no-checkout",
            str(root),
            str(candidate),
        )
        # Fetch into a disposable repository. Even dry-run leaves the source
        # checkout, refs and initialized private submodules untouched.
        git(candidate, "remote", "set-url", "origin", remote)
        git(
            candidate,
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-recurse-submodules",
            "origin",
            "refs/heads/main:refs/promotion/production",
        )
        base = git(candidate, "rev-parse", "refs/promotion/production")
        if object_exists(root, "refs/heads/main") and not ancestor(
            candidate, git(root, "rev-parse", "main"), base
        ):
            raise PromotionError(
                "Local main has unpublished or divergent commits; reconcile main first"
            )
        git(candidate, "checkout", "--quiet", "--detach", base)
        git(candidate, "config", "core.hooksPath", "/dev/null")

        public = json.loads(git(candidate, "show", f"{base}:index.json"))
        if not isinstance(public, list) or not all(
            isinstance(p, str) and p and "/" not in p and not p.startswith(".")
            for p in public
        ):
            raise PromotionError(
                "Production index.json must list public package folders"
            )
        tree = git(candidate, "ls-tree", "-z", base, binary=True).split(b"\0")
        shared_files = set()
        shared_dirs = {"scripts", "tests", "docs"}
        for entry in filter(None, tree):
            metadata, path = entry.split(b"\t", 1)
            name = path.decode()
            if metadata.startswith(b"100") and "/" not in name:
                shared_files.add(name)
        protected = {"index.json", ".gitmodules", "README.md"}
        private = set()
        for entry in filter(
            None,
            git(candidate, "ls-tree", "-r", "-z", source, binary=True).split(b"\0"),
        ):
            metadata, path = entry.split(b"\t", 1)
            if metadata.startswith(b"160000"):
                private.add(path.decode().split("/", 1)[0])

        def allowed(path):
            top = path.split("/", 1)[0]
            return (
                path not in protected
                and top not in private
                and (path in shared_files or top in public or top in shared_dirs)
            )

        common = git(candidate, "merge-base", base, source)
        promoted = set()
        for line in git(
            candidate, "log", "--format=%B", f"{common}..{base}"
        ).splitlines():
            if line.startswith("Blueprint-Development-Commit: "):
                promoted.add(line.split(": ", 1)[1])
        pending = {
            line.split()[1]
            for line in git(candidate, "cherry", base, source).splitlines()
            if line.startswith("+ ")
        }
        order = git(
            candidate, "rev-list", "--reverse", "--topo-order", f"{common}..{source}"
        ).splitlines()
        count = 0
        skipped = set()
        for commit in order:
            if commit in promoted:
                continue
            parents = git(candidate, "show", "-s", "--format=%P", commit).split()
            if len(parents) != 1:
                raise PromotionError(
                    f"Development merge {commit[:12]} needs explicit production review; promote individual change commits"
                )
            if commit not in pending:
                continue
            paths = git(
                candidate,
                "diff",
                "--no-renames",
                "--name-only",
                "-z",
                parents[0],
                commit,
                binary=True,
            ).split(b"\0")
            paths = [path.decode() for path in paths if path]
            selected = [path for path in paths if allowed(path)]
            skipped.update(set(paths) - set(selected))
            if not selected:
                continue
            patch = git(
                candidate,
                "diff",
                "--binary",
                "--full-index",
                "--no-renames",
                parents[0],
                commit,
                "--",
                *(f":(literal){p}" for p in selected),
                binary=True,
            )
            git(
                candidate,
                "apply",
                "--index",
                "--3way",
                "--whitespace=nowarn",
                data=patch,
                binary=True,
            )
            if not git(candidate, "diff", "--cached", "--name-only"):
                continue
            author = git(candidate, "show", "-s", "--format=%an <%ae>", commit)
            date = git(candidate, "show", "-s", "--format=%aI", commit)
            message = git(candidate, "show", "-s", "--format=%B", commit)
            message += f"\n\nBlueprint-Development-Commit: {commit}\n"
            name = git(root, "config", "user.name")
            email = git(root, "config", "user.email")
            git(
                candidate,
                "-c",
                f"user.name={name}",
                "-c",
                f"user.email={email}",
                "commit",
                "--quiet",
                "--no-verify",
                "--no-gpg-sign",
                f"--author={author}",
                f"--date={date}",
                "--file=-",
                data=message,
            )
            count += 1
            print(f"Prepared public changes from {commit[:12]}", flush=True)

        if skipped:
            print("Kept production catalog policy; excluded development-only paths:")
            for path in sorted(skipped):
                print(f"  {path}")
        target = git(candidate, "rev-parse", "HEAD")
        if target == base:
            print(
                "Production main already contains all pending public changes. Nothing to publish."
            )
            return
        # Policy files must remain byte-for-byte identical to production.
        if git(
            candidate, "diff", "--name-only", base, target, "--", *sorted(protected)
        ):
            raise PromotionError("Promotion changed protected production policy files")
        git(
            candidate,
            "push",
            "--dry-run",
            "--no-verify",
            "--no-follow-tags",
            "--recurse-submodules=no",
            "origin",
            f"{target}:refs/heads/main",
        )
        if dry_run:
            print(
                f"Dry run passed: {count} public commit(s); no branches or remote repositories changed."
            )
            return
        # Recheck the source before publishing; another process may have edited it.
        if git(root, "rev-parse", "development") != source or git(
            root,
            "status",
            "--porcelain",
            "--untracked-files=normal",
            "--ignore-submodules=all",
        ):
            raise PromotionError("Development changed while preparing; rerun promotion")
        git(
            candidate,
            "push",
            "--no-follow-tags",
            "--recurse-submodules=no",
            "origin",
            f"{target}:refs/heads/main",
        )
        git(
            root,
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            str(candidate),
            f"{target}:refs/heads/main",
            f"{target}:refs/remotes/origin/main",
        )
        print(
            f"Published {count} public commit(s) to main. Development and private submodules are unchanged."
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    try:
        promote(Path(__file__).resolve().parents[1], args.dry_run)
    except (PromotionError, OSError, ValueError) as error:
        print(f"Error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
