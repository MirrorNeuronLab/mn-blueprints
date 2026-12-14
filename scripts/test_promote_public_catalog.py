"""Offline integration tests using real Git repositories and local bare remotes."""

import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent


def git(repo, *args):
    return subprocess.check_output(
        ["git", "-C", str(repo), *args], text=True, stderr=subprocess.DEVNULL
    ).strip()


class PromotionTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.folder = Path(self.temporary.name)
        self.root = self.folder / "source"
        self.root.mkdir()
        git(self.root, "init", "-q", "-b", "development")
        git(self.root, "config", "user.name", "Promotion Test")
        git(self.root, "config", "user.email", "promotion@example.test")
        (self.root / "scripts").mkdir()
        for name in ("promote_public_catalog.py", "sync-development-to-main.sh"):
            shutil.copyfile(SCRIPTS / name, self.root / "scripts" / name)
        self.write("index.json", '["vc_assistant"]\n')
        self.write("README.md", "Shared documentation\n")
        self.write("vc_assistant/value.txt", "original\n")
        self.commit("Shared base")
        git(self.root, "branch", "main")
        # Production intentionally differs from development before a release.
        git(self.root, "switch", "-q", "main")
        self.write("README.md", "Public production documentation\n")
        self.commit("Production policy")
        git(self.root, "switch", "-q", "development")
        self.remote = self.folder / "remote.git"
        git(self.root, "init", "-q", "--bare", str(self.remote))
        git(self.root, "remote", "add", "origin", str(self.remote))
        git(self.root, "push", "-q", "origin", "main", "development")

    def write(self, relative, data):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(data)

    def commit(self, message):
        git(self.root, "add", ".")
        git(self.root, "commit", "-qm", message)
        return git(self.root, "rev-parse", "HEAD")

    def run_script(self, *args):
        return subprocess.run(
            ["bash", str(self.root / "scripts/sync-development-to-main.sh"), *args],
            cwd=self.folder,
            text=True,
            capture_output=True,
            check=False,
        )

    def refs(self, repo):
        return git(repo, "show-ref")

    def test_divergent_public_promotion_dry_run_and_repeat(self):
        self.write("vc_assistant/value.txt", "updated\n")
        self.write("index.json", '["vc_assistant", "private_product"]\n')
        self.write("README.md", "Private development documentation\n")
        self.write("private_product/secret.txt", "must never ship\n")
        self.write(
            ".gitmodules",
            '[submodule "private_product"]\n path = private_product\n url = /nonexistent/private.git\n',
        )
        self.commit("Update public and private files")
        source_refs, remote_refs = self.refs(self.root), self.refs(self.remote)
        result = self.run_script("--dry-run")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Dry run passed", result.stdout)
        self.assertEqual(self.refs(self.root), source_refs)
        self.assertEqual(self.refs(self.remote), remote_refs)
        result = self.run_script()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(
            git(self.remote, "show", "main:vc_assistant/value.txt"), "updated"
        )
        self.assertEqual(
            git(self.remote, "show", "main:index.json"), '["vc_assistant"]'
        )
        self.assertEqual(
            git(self.remote, "show", "main:README.md"),
            "Public production documentation",
        )
        self.assertNotIn(
            "private_product", git(self.remote, "ls-tree", "-r", "--name-only", "main")
        )
        self.assertEqual(git(self.root, "branch", "--show-current"), "development")
        self.assertEqual(
            git(self.root, "rev-parse", "development"),
            source_refs.split(" refs/heads/development")[0].splitlines()[-1],
        )
        published = git(self.remote, "rev-parse", "main")
        result = self.run_script()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Nothing to publish", result.stdout)
        self.assertEqual(git(self.remote, "rev-parse", "main"), published)

    def test_already_cherry_picked_commit_is_a_successful_noop(self):
        self.write("vc_assistant/value.txt", "already published\n")
        commit = self.commit("VC Assistant fix")
        git(self.root, "switch", "-q", "main")
        git(self.root, "cherry-pick", commit)
        git(self.root, "push", "-q", "origin", "main")
        git(self.root, "switch", "-q", "development")
        before = self.refs(self.root), self.refs(self.remote)
        for args in (("--dry-run",), ()):
            result = self.run_script(*args)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("Nothing to publish", result.stdout)
        self.assertEqual((self.refs(self.root), self.refs(self.remote)), before)

    def test_fresh_remote_commits_are_preserved_even_when_local_main_is_stale(self):
        other = self.folder / "other"
        git(self.root, "clone", "-q", "--branch", "main", str(self.remote), str(other))
        git(other, "config", "user.name", "Other Publisher")
        git(other, "config", "user.email", "other@example.test")
        (other / "vc_assistant/production.txt").write_text("keep this\n")
        git(other, "add", ".")
        git(other, "commit", "-qm", "Concurrent production change")
        git(other, "push", "-q", "origin", "main")
        self.write("vc_assistant/value.txt", "new development change\n")
        self.commit("Development update")
        result = self.run_script()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(
            git(self.remote, "show", "main:vc_assistant/production.txt"), "keep this"
        )

    def test_conflicting_changes_leave_source_and_remote_untouched(self):
        git(self.root, "switch", "-q", "main")
        self.write("vc_assistant/value.txt", "production edit\n")
        self.commit("Production edit")
        git(self.root, "push", "-q", "origin", "main")
        git(self.root, "switch", "-q", "development")
        self.write("vc_assistant/value.txt", "conflicting development edit\n")
        self.commit("Development edit")
        before = self.refs(self.root), self.refs(self.remote)
        result = self.run_script()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("apply failed", result.stderr)
        self.assertEqual((self.refs(self.root), self.refs(self.remote)), before)
        self.assertEqual(git(self.root, "status", "--porcelain"), "")

    def test_dirty_catalog_fails_without_publishing(self):
        self.write("vc_assistant/value.txt", "uncommitted\n")
        before = self.refs(self.remote)
        result = self.run_script()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Commit or stash", result.stderr)
        self.assertEqual(self.refs(self.remote), before)

    def test_private_submodule_does_not_need_a_checkout_or_a_reachable_remote(self):
        old = git(self.root, "rev-parse", "HEAD")
        self.write("index.json", '["vc_assistant", "private_product"]\n')
        self.write(
            ".gitmodules",
            '[submodule "private_product"]\n path = private_product\n url = /nonexistent/private.git\n',
        )
        self.write("vc_assistant/value.txt", "public change\n")
        git(self.root, "add", ".")
        git(
            self.root,
            "update-index",
            "--add",
            "--cacheinfo",
            f"160000,{old},private_product",
        )
        git(self.root, "commit", "-qm", "Update private submodule and public skill")
        result = self.run_script()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotIn(
            "private_product", git(self.remote, "ls-tree", "-r", "--name-only", "main")
        )
        self.assertEqual(
            git(self.remote, "show", "main:vc_assistant/value.txt"), "public change"
        )


if __name__ == "__main__":
    unittest.main()
