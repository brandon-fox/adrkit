"""CI is a product feature: these tests fail when the pipeline drifts from its design.

Covers ADR-0010 (caching), ADR-0012 (workflow split) and ADR-0016 (path filter, gate, drafts and the slim docs path).
Run: python3 -m unittest discover tests/ci   (needs PyYAML)
"""

import json
import sys
import unittest
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOWS = ROOT / ".github" / "workflows"
sys.path.insert(0, str(ROOT / "scripts"))
import ci_changes

# Reusable workflows called by ci.yml; they must not trigger on their own.
REUSABLE = ("rust.yml", "coverage.yml", "wheel.yml", "supply-chain.yml", "links.yml")
# Jobs known to compile Rust; each must restore the cargo cache and save it from main only.
COMPILING = {
    "rust.yml": ("lint", "test", "docs-checks"),
    "coverage.yml": ("coverage",),
    "wheel.yml": ("smoke",),
    "docs.yml": ("build",),
    "autofix.yml": ("autofix",),
}


def load(name):
    doc = yaml.safe_load((WORKFLOWS / name).read_text())
    # PyYAML reads the bare key `on` as boolean True.
    doc["on"] = doc.pop(True, doc.get("on"))
    return doc


def steps(job):
    return job.get("steps", [])


def classify(*paths):
    return {group: str(on).lower() for group, on in ci_changes.classify(paths).items()}


class GateAndRuleset(unittest.TestCase):
    def test_gate_needs_every_other_job(self):
        jobs = load("ci.yml")["jobs"]
        needs = set(jobs["ci-gate"]["needs"])
        self.assertEqual(needs, set(jobs) - {"ci-gate"})

    def test_gate_tolerates_skips_but_not_failures(self):
        script = "\n".join(s.get("run", "") for s in steps(load("ci.yml")["jobs"]["ci-gate"]))
        self.assertIn('.result == "success" or .result == "skipped"', script)
        self.assertEqual(load("ci.yml")["jobs"]["ci-gate"]["if"], "${{ !cancelled() }}")

    def test_ci_workflow_has_no_path_filter(self):
        triggers = load("ci.yml")["on"]
        for event in ("push", "pull_request"):
            self.assertNotIn("paths", triggers.get(event) or {}, "a filtered required workflow blocks merges")

    def test_ruleset_requires_the_gate_and_no_matrix_names(self):
        ruleset = json.loads((ROOT / ".github" / "rulesets" / "main.json").read_text())
        rules = {r["type"]: r.get("parameters", {}) for r in ruleset["rules"]}
        contexts = [c["context"] for c in rules["required_status_checks"]["required_status_checks"]]
        self.assertIn(load("ci.yml")["jobs"]["ci-gate"]["name"], contexts)
        self.assertFalse([c for c in contexts if "${{" in c or "(" in c and "Analyze" not in c])
        self.assertNotIn("code_scanning", rules, "the code scanning rule stalls merges after green checks")
        self.assertTrue({"CodeQL", "zizmor"} <= set(contexts))

    def test_zizmor_always_runs(self):
        # The required zizmor check run must exist on every PR commit.
        jobs = load("supply-chain.yml")["jobs"]
        self.assertNotIn("if", jobs["zizmor"])
        self.assertNotIn("zizmor", load("ci.yml")["jobs"]["supply-chain"].get("if", ""))

    def test_required_pr_title_check_exists(self):
        jobs = load("pr-automation.yml")["jobs"]
        self.assertIn("Conventional PR title", [j["name"] for j in jobs.values()])


class NoNoise(unittest.TestCase):
    """Workflows cut as noise in #92 stay cut."""

    def test_removed_workflows_stay_removed(self):
        for name in ("ai-spec-review.yml", "ai-issue-triage.yml", "security.yml", "label-sync.yml"):
            self.assertFalse((WORKFLOWS / name).exists(), name)

    def test_pr_automation_only_labels_and_checks_the_title(self):
        uses = [s["uses"] for job in load("pr-automation.yml")["jobs"].values() for s in steps(job) if "uses" in s]
        self.assertFalse([u for u in uses if "size-labeler" in u or "auto-author-assign" in u])

    def test_scorecard_runs_weekly_not_on_every_push(self):
        self.assertNotIn("push", load("scorecard.yml")["on"])


class DraftPolicy(unittest.TestCase):
    """Drafts get fast feedback; the slow jobs start on ready_for_review."""

    def test_promoting_a_draft_starts_a_fresh_run(self):
        for name in ("ci.yml", "docs.yml"):
            self.assertIn("ready_for_review", load(name)["on"]["pull_request"]["types"], name)

    def test_slow_jobs_wait_for_ready(self):
        wheel = load("ci.yml")["jobs"]["wheel"]
        self.assertIn("outputs.ready == 'true'", wheel["if"])
        rust = load("rust.yml")
        self.assertIn("outputs.ready", load("ci.yml")["jobs"]["coverage"]["if"])
        self.assertIn("inputs.ready", rust["jobs"]["test"]["strategy"]["matrix"]["os"])
        self.assertEqual(load("ci.yml")["jobs"]["rust"]["with"]["ready"], "${{ needs.changes.outputs.ready == 'true' }}")

    def test_sonarcloud_analysis_is_secretless_and_gated(self):
        # ADR-0017: coverage goes to Codacy and SonarCloud from one run; SonarCloud authenticates by OIDC.
        call = load("ci.yml")["jobs"]["coverage"]
        job = load("coverage.yml")["jobs"]["coverage"]
        self.assertEqual(call["permissions"].get("id-token"), "write")
        self.assertEqual(job["permissions"].get("id-token"), "write")
        text = (WORKFLOWS / "coverage.yml").read_text() + (WORKFLOWS / "ci.yml").read_text()
        self.assertNotIn("SONAR_TOKEN", text)
        auth = next(s for s in steps(job) if s.get("id") == "sonar-auth")
        self.assertIn("vars.SONAR_ENABLED == 'true'", auth["if"])
        self.assertIn("head.repo.fork != true", auth["if"])
        self.assertIn("dependabot[bot]", auth["if"])
        scan = next(s for s in steps(job) if "sonarqube-scan-action" in s.get("uses", ""))
        self.assertIn("steps.sonar-auth.outcome == 'success'", scan["if"])
        self.assertTrue(any("codacy-coverage-reporter-action" in s.get("uses", "") for s in steps(job)))

    def test_fast_jobs_still_run_on_drafts(self):
        rust = load("rust.yml")["jobs"]
        for job in ("specs", "lint", "test"):
            self.assertNotIn("inputs.ready", str(rust[job].get("if", "")), job)
        ci = load("ci.yml")["jobs"]
        for job in ("supply-chain", "links", "selftest"):
            self.assertNotIn("ready", str(ci[job].get("if", "")), job)

    def test_docs_build_skips_drafts(self):
        self.assertIn("draft", load("docs.yml")["jobs"]["build"]["if"])


class WorkflowSplit(unittest.TestCase):
    def test_reusable_workflows_are_called_and_not_self_triggered(self):
        called = [j["uses"] for j in load("ci.yml")["jobs"].values() if "uses" in j]
        for name in REUSABLE:
            self.assertIn(f"$/.github/workflows/{name}", called)
            triggers = load(name)["on"]
            self.assertIn("workflow_call", triggers)
            self.assertFalse({"push", "pull_request", "schedule"} & set(triggers), name)

    def test_every_job_has_a_timeout(self):
        for path in sorted(WORKFLOWS.glob("*.yml")):
            for key, job in load(path.name)["jobs"].items():
                if "uses" in job:
                    continue
                self.assertIn("timeout-minutes", job, f"{path.name}:{key}")

    def test_pr_runs_are_cancelled_when_superseded(self):
        for name in ("ci.yml", "docs.yml", "autofix.yml"):
            group = load(name)["concurrency"]
            self.assertIn("pull_request", str(group["cancel-in-progress"]), name)

    def test_no_workflow_exceeds_its_budget(self):
        for path in sorted(WORKFLOWS.glob("*.yml")):
            lines = len(path.read_text().splitlines())
            self.assertLessEqual(lines, 200, f"{path.name} has {lines} lines; split it (ADR-0012)")


class Caching(unittest.TestCase):
    def test_compiling_jobs_cache_and_save_from_main_only(self):
        for name, job_ids in COMPILING.items():
            jobs = load(name)["jobs"]
            for job_id in job_ids:
                cache = [s for s in steps(jobs[job_id]) if "Swatinem/rust-cache@" in s.get("uses", "")]
                self.assertEqual(len(cache), 1, f"{name}:{job_id} needs rust-cache")
                self.assertEqual(
                    cache[0]["with"]["save-if"], "${{ github.ref == 'refs/heads/main' }}", f"{name}:{job_id}"
                )

    def test_pip_installs_use_the_pip_cache(self):
        for name in ("rust.yml", "wheel.yml", "docs.yml"):
            for job_id, job in load(name)["jobs"].items():
                for s in steps(job):
                    if "actions/setup-python@" in s.get("uses", ""):
                        self.assertEqual(s["with"].get("cache"), "pip", f"{name}:{job_id}")


class PathFilter(unittest.TestCase):
    def on(self, *paths):
        return sorted(group for group, flag in classify(*paths).items() if flag == "true")

    def test_adr_only_pr_runs_the_slim_docs_path(self):
        # Links, docs build and the audit: no cargo tests, no Rust lint, no wheels, no spec validation.
        self.assertEqual(self.on("docs/adr/0015-x.md", "docs/adr/index.md"), ["docs"])

    def test_docs_pages_also_run_the_tests_that_read_docs(self):
        self.assertEqual(self.on("docs/guides/x.md"), ["docs", "doctests"])

    def test_openspec_changes_validate_specs(self):
        self.assertEqual(self.on("openspec/specs/adr-audit/spec.md"), ["docs", "doctests", "specs"])

    def test_docs_only_never_runs_rust_lint_matrix_or_wheel(self):
        for path in ("docs/adr/0015-x.md", "docs/guides/x.md", "openspec/specs/a/spec.md", "AGENTS.md"):
            flags = classify(path)
            for group in ("code", "linux", "wheel", "deny"):
                self.assertEqual(flags[group], "false", f"{path} must not run {group}")

    def test_rust_sources_run_everything(self):
        self.assertEqual(set(classify("crates/adrkeep-core/src/lib.rs").values()), {"true"})

    def test_mixed_adr_and_code_pr_runs_the_full_suite(self):
        self.assertEqual(set(classify("docs/adr/0015-x.md", "crates/adrkeep-core/src/lib.rs").values()), {"true"})

    def test_unknown_paths_run_everything(self):
        self.assertEqual(set(classify("brand-new-file.txt").values()), {"true"})

    def test_ci_definition_changes_run_everything(self):
        self.assertEqual(set(classify(".github/workflows/rust.yml").values()), {"true"})

    def test_every_reusable_workflow_runs_everything_when_edited(self):
        # A job whose definition changes must run on the PR that changes it (coverage.yml was missed once).
        for name in ("ci.yml", "docs.yml", *REUSABLE):
            self.assertEqual(set(classify(f".github/workflows/{name}").values()), {"true"}, name)

    def test_metadata_only_runs_nothing(self):
        self.assertEqual(set(classify(".github/CODEOWNERS", ".github/labels.yml").values()), {"false"})

    def test_wheel_inputs_trigger_the_wheel(self):
        for path in ("pyproject.toml", "schemas/cli-envelope.schema.json", "LICENSE", "tests/wheel_smoke.py"):
            self.assertEqual(classify(path)["wheel"], "true", path)

    def test_dependency_files_trigger_deny(self):
        for path in ("Cargo.lock", "deny.toml"):
            self.assertEqual(classify(path)["deny"], "true", path)

    def test_every_output_group_is_consumed_by_ci(self):
        text = (WORKFLOWS / "ci.yml").read_text()
        for group in ci_changes.GROUPS:
            self.assertIn(f"steps.classify.outputs.{group}", text)


if __name__ == "__main__":
    unittest.main()
