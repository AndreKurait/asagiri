#!/usr/bin/env python3
"""Regressions for trustworthy verifier execution and failure evidence."""
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

SPEC = importlib.util.spec_from_file_location("ipam_verifier", Path(__file__).with_name("verify-ipam.py"))
TOOLS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(TOOLS)
SPEC = importlib.util.spec_from_file_location("runtime_verifier", Path(__file__).with_name("verify-runtime.py"))
RUNNER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RUNNER)

ITEMS = """//! A demonstration state machine.

/// The largest count.
pub(super) const LIMIT: u32 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Step {
    Idle,
    Busy { count: u32 },
}

pub(super) fn step(state: Step) -> Step {
    match state {
        Step::Idle => Step::Busy { count: 1 },
        Step::Busy { count } => if count < LIMIT { Step::Busy { count: count + 1 } } else { Step::Idle },
    }
}
"""
PLAIN = """//! A second bound function.

pub(super) fn double(value: u32) -> Option<u32> {
    if value > u32::MAX / 2 { None } else { Some(value * 2) }
}
"""
TEMPLATE = """use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS:step */

fn step(state: Step) -> (next: Step)
    ensures
        state == Step::Idle ==> next == (Step::Busy { count: 1 }),
        state == (Step::Busy { count: 3 }) ==> next == Step::Idle,
        next != state,
{
/* EXECUTABLE_BODY:step */
}

fn double(value: u32) -> (result: Option<u32>)
    ensures result == if value <= u32::MAX / 2 { Some((value * 2) as u32) } else { None::<u32> },
{
/* EXECUTABLE_BODY:double */
}

fn main() {
    let next = step(Step::Idle);
    assert(next == (Step::Busy { count: 1 }));
    let twice = double(2);
    assert(twice == Some(4u32));
}

}
"""


def contract(**changes):
    raw = {
        "summary": "A demonstration contract.",
        "sources": [
            {"source": "crates/demo/src/step.rs", "signature": "pub(super) fn step(state: Step) -> Step {",
             "marker": "step"},
            {"source": "crates/demo/src/double.rs",
             "signature": "pub(super) fn double(value: u32) -> Option<u32> {", "marker": "double"},
        ],
        "minimum_verified": 3,
        "negative_diagnostics": ["postcondition not satisfied", "possible arithmetic underflow/overflow"],
        "mutants": [
            {"name": "skip-limit", "source": "crates/demo/src/step.rs", "before": "count < LIMIT", "after": "true"},
            {"name": "limit-too-high", "source": "crates/demo/src/step.rs",
             "before": "LIMIT: u32 = 3", "after": "LIMIT: u32 = 4"},
            {"name": "overflow", "source": "crates/demo/src/double.rs", "before": "value > u32::MAX / 2",
             "after": "false"},
        ],
        "retired_tests": [{"test": "demo::step::tests::steps_once", "covered_by": "ensures next != state"}],
    }
    raw.update(changes)
    return raw


class Repository:
    """A throwaway checkout with one demonstration contract."""

    def __init__(self, folder, raw=None, template=TEMPLATE, step=ITEMS):
        self.root = Path(folder)
        files = {
            "crates/demo/src/main.rs": "mod step;\nmod double;\nfn main() {}\n",
            "crates/demo/src/step.rs": step,
            "crates/demo/src/double.rs": PLAIN,
            "crates/demo/src/step/tests.rs": "",
            "proofs/demo.json": json.dumps(contract() if raw is None else raw),
            "proofs/demo.rs": template,
        }
        for path, text in files.items():
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            (self.root / path).write_text(text)

    def read(self, path):
        return (self.root / path).read_text()

    def load(self):
        return RUNNER.load_contracts(self.root)[0]["demo"]


class ProofRunnerTests(unittest.TestCase):
    def result(self, diagnostics):
        return {
            "success": False, "errors": 1, "encountered-vir-error": False,
            "error_diagnostics": diagnostics,
        }

    def test_only_expected_proof_failures_count(self):
        expected = ("postcondition not satisfied", "possible arithmetic underflow/overflow")
        for diagnostic in expected:
            self.assertTrue(TOOLS.rejected_by_proof(1, self.result([diagnostic]), expected))
        for diagnostics in (
            [], ["resource limit exceeded"], ["solver timed out"],
            ["postcondition not satisfied", "resource limit exceeded"],
            ["mismatched types"], ["invariant not satisfied before loop"],
        ):
            with self.subTest(diagnostics=diagnostics):
                self.assertFalse(TOOLS.rejected_by_proof(1, self.result(diagnostics), expected))
        valid = self.result(["postcondition not satisfied"])
        self.assertFalse(TOOLS.rejected_by_proof(0, valid, expected))
        for key, value in (("success", True), ("errors", 0), ("encountered-vir-error", True)):
            self.assertFalse(TOOLS.rejected_by_proof(1, dict(valid, **{key: value}), expected))
        # A reply without one of the keys is not a rejection either.
        for key in ("success", "errors", "encountered-vir-error"):
            with self.subTest(missing=key):
                partial = {k: v for k, v in valid.items() if k != key}
                self.assertFalse(TOOLS.rejected_by_proof(1, partial, expected))

    def test_library_and_solver_overrides_cannot_escape_archive_pin(self):
        overrides = {name: "/another/installation" for name in (
            "VERUS_ROOT", "VARGO_TARGET_DIR", "VERUS_Z3_PATH", "VERUS_CVC5_PATH",
        )}
        pin = {"rust": "pinned-rust", "version": "pinned-verus", "commit": "pinned-commit"}
        reply = {
            "verus": {"version": pin["version"], "commit": pin["commit"]},
            "verification-results": self.result([]),
        }
        completed = subprocess.CompletedProcess(
            [], 1, json.dumps(reply),
            "error: postcondition not satisfied\nerror: aborting due to 1 previous error\n",
        )
        with tempfile.TemporaryDirectory() as folder, mock.patch.dict(os.environ, overrides):
            with mock.patch.object(TOOLS.subprocess, "run", return_value=completed) as run:
                _, result = TOOLS.verify(Path("/pinned/verus"), Path("source.rs"), Path(folder) / "proof", pin)
            env = run.call_args.kwargs["env"]
            self.assertEqual(env["RUSTUP_TOOLCHAIN"], pin["rust"])
            for name in overrides:
                self.assertNotIn(name, env)
            self.assertEqual(result["error_diagnostics"], ["postcondition not satisfied"])

    def test_proof_failure_survives_cleanup_failure(self):
        with tempfile.TemporaryDirectory() as folder:
            record = {"status": "failed", "error": "ValueError: original proof failure"}
            with mock.patch.object(TOOLS.shutil, "rmtree", side_effect=OSError("cleanup failed")):
                TOOLS.finish_record(record, Path(folder), Path("/owned/cache"))
            saved = json.loads((Path(folder) / "verification.json").read_text())
            self.assertEqual(saved["status"], "failed")
            self.assertEqual(saved["error"], "ValueError: original proof failure")
            self.assertEqual(saved["cleanup_error"], "OSError: cleanup failed")

    def test_cleanup_failure_after_success_is_reported_and_fails(self):
        with tempfile.TemporaryDirectory() as folder:
            record = {"status": "passed"}
            with mock.patch.object(TOOLS.shutil, "rmtree", side_effect=OSError("cleanup failed")):
                with self.assertRaisesRegex(OSError, "cleanup failed"):
                    TOOLS.finish_record(record, Path(folder), Path("/owned/cache"))
            saved = json.loads((Path(folder) / "verification.json").read_text())
            self.assertEqual(saved["status"], "failed")
            self.assertIn("cleanup_error", saved)


class ContractTests(unittest.TestCase):
    def test_contracts_are_discovered_in_sorted_order_without_a_central_list(self):
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / "proofs").mkdir()
            for name in ("zeta", "alpha", "mid"):
                (Path(folder) / "proofs" / (name + ".json")).write_text("{}")
            (Path(folder) / "proofs" / "alpha.rs").write_text("")
            self.assertEqual([name for name, _ in RUNNER.discover(Path(folder))], ["alpha", "mid", "zeta"])

    def test_repository_contracts_keep_their_form(self):
        contracts, _ = RUNNER.load_contracts()
        self.assertGreaterEqual(len(contracts), 5)
        for name, item in contracts.items():
            with self.subTest(name=name):
                self.assertGreaterEqual(len(item["mutants"]), 2)
                self.assertGreaterEqual(item["minimum_verified"], len(item["sources"]) + 1)

    def test_multi_source_render_binds_each_body_and_its_items(self):
        with tempfile.TemporaryDirectory() as folder:
            repository = Repository(folder)
            prepared = RUNNER.prepare(repository.load(), repository.read)
            generated = prepared["generated"]
            self.assertNotIn("EXECUTABLE_", generated)
            self.assertIn("/// The largest count.\nconst LIMIT: u32 = 3;", generated)
            self.assertIn("#[derive(Clone, Copy, PartialEq, Eq, Debug)]\nenum Step {", generated)
            self.assertIn("{\n    if value > u32::MAX / 2 { None } else { Some(value * 2) }\n}", generated)
            self.assertNotIn("pub(super)", generated)
            self.assertEqual([name for name, _ in prepared["mutants"]], ["skip-limit", "limit-too-high", "overflow"])
            self.assertIn("LIMIT: u32 = 4", dict(prepared["mutants"])["limit-too-high"])

    def test_single_source_form_still_renders_the_plain_marker(self):
        raw = contract(source="crates/demo/src/double.rs",
                       signature="pub(super) fn double(value: u32) -> Option<u32> {",
                       minimum_verified=2, mutants=contract()["mutants"][2:] + [
                           {"name": "halve", "before": "value * 2", "after": "value / 2"}])
        del raw["sources"]
        template = TEMPLATE.replace("/* EXECUTABLE_BODY:double */", "/* EXECUTABLE_BODY */")
        template = template[:template.index("/* EXECUTABLE_ITEMS:step */")] + template[template.index("fn double"):]
        template = template.replace("    let next = step(Step::Idle);\n    assert(next == (Step::Busy { count: 1 }));\n", "")
        with tempfile.TemporaryDirectory() as folder:
            repository = Repository(folder, raw, template)
            generated = RUNNER.prepare(repository.load(), repository.read)["generated"]
            self.assertIn("{\n    if value > u32::MAX / 2", generated)

    def test_items_must_match_the_compiled_source_and_nothing_else_may_hide(self):
        for step, message in (
            (ITEMS.replace("/// The largest count.\n", "static HIDDEN: u32 = 1;\n"), "plain const"),
            (ITEMS.replace("pub(super) const LIMIT", "pub(super) const fn hidden() {}\npub(super) const LIMIT"),
             "plain const"),
            (ITEMS.replace("#[derive(Clone, Copy, PartialEq, Eq, Debug)]", "#[repr(u8)]"), "plain const"),
            (ITEMS.replace("    Idle,", "    #[cfg(test)]\n    Idle,"), "compile differently|Attributes"),
            (ITEMS.replace("count + 1", "count + line!()"), "compile differently"),
            (ITEMS + "\nfn helper() {}\n", "occupy"),
            (ITEMS + "\nfn helper() {\n    let _ = b'}';\n}\n", "occupy"),
        ):
            with self.subTest(message=message), tempfile.TemporaryDirectory() as folder:
                repository = Repository(folder, step=step)
                with self.assertRaisesRegex(ValueError, message):
                    RUNNER.prepare(repository.load(), repository.read)
        with tempfile.TemporaryDirectory() as folder:
            repository = Repository(folder, template=TEMPLATE.replace("/* EXECUTABLE_ITEMS:step */", "const LIMIT: u32 = 3;"))
            with self.assertRaisesRegex(ValueError, "bound items need"):
                RUNNER.prepare(repository.load(), repository.read)

    def test_a_clippy_lint_level_may_precede_the_function_and_is_not_rendered(self):
        text = "/// The largest count.\npub(super) const LIMIT: u32 = 3;\n\n#[allow(clippy::manual_clamp)]"
        self.assertEqual(RUNNER.items(text), text)
        self.assertEqual(RUNNER.rendered_items(text), "/// The largest count.\nconst LIMIT: u32 = 3;\n")
        for hidden in ("#[allow(unsafe_code)]", "#[allow(clippy::manual_clamp)] static HIDDEN: u32 = 1;", "#[cfg(test)]"):
            with self.subTest(hidden=hidden), self.assertRaisesRegex(ValueError, "plain const"):
                RUNNER.items(text.replace("#[allow(clippy::manual_clamp)]", hidden + "\nconst X: u32 = 1;"))
        # Alone before the function it binds nothing, so the template needs no items marker.
        source = "//! Doc.\n\n#[allow(clippy::manual_clamp)]\n#[allow(clippy::byte_char_slices)]\nfn f() -> u8 {\n    1\n}\n"
        self.assertEqual(RUNNER.executable(source, "fn f() -> u8 {"), ("", "    1"))
        with self.assertRaisesRegex(ValueError, "plain const"):
            RUNNER.executable(source.replace("#[allow(clippy::manual_clamp)]", "#[inline]"), "fn f() -> u8 {")

    def test_literals_and_comments_do_not_count_as_braces(self):
        text = "{ let a = b'{'; let b = \"}}\"; let c = '\\''; // }\n /* { /* } */ */ let d: &'static str = r#\"{\"#; }"
        self.assertTrue(RUNNER.closes_once(text))
        self.assertFalse(RUNNER.closes_once("} {"))

    def test_the_body_marker_is_the_whole_body_of_a_matching_signature(self):
        for template, message in (
            (TEMPLATE.replace("fn double(value: u32)", "fn double(value: u64)"), "differs from production"),
            (TEMPLATE.replace("{\n/* EXECUTABLE_BODY:double */\n}", "{\n    if false {\n/* EXECUTABLE_BODY:double */\n}\n    None\n}"),
             "entire body"),
            (TEMPLATE.replace("/* EXECUTABLE_BODY:double */", "/* EXECUTABLE_BODY */"), "one production body"),
            (TEMPLATE.replace("    assert(twice == Some(4u32));\n", "").replace("    assert(next == (Step::Busy { count: 1 }));\n", ""),
             "assert a concrete result"),
            (TEMPLATE.replace("    let twice = double(2);\n", ""), "must call double"),
        ):
            with self.subTest(message=message), tempfile.TemporaryDirectory() as folder:
                repository = Repository(folder, template=template)
                with self.assertRaisesRegex(ValueError, message):
                    RUNNER.prepare(repository.load(), repository.read)

    def test_a_named_return_is_read_after_the_parameter_list(self):
        for header, plain in (
            ("fn pick(value: u32) -> (result: Option<u32>)", "fn pick(value: u32) -> Option<u32>"),
            ("fn fold(step: impl Fn(u8) -> u8, seed: u8) -> (result: u8)", "fn fold(step: impl Fn(u8) -> u8, seed: u8) -> u8"),
            ("fn fold<F: Fn(u8) -> u8>(step: F) -> (result: (u8, u8))", "fn fold<F: Fn(u8) -> u8>(step: F) -> (u8, u8)"),
            ("fn pair(value: u8) -> (u8, u8)", "fn pair(value: u8) -> (u8, u8)"),
            ("fn visit(step: impl Fn(u8) -> u8)", "fn visit(step: impl Fn(u8) -> u8)"),
        ):
            with self.subTest(header=header):
                self.assertEqual(RUNNER._ghost_return(header), plain)

    def test_declarations_require_negative_controls_and_witnesses(self):
        for change, message in (
            ({"mutants": contract()["mutants"][:1]}, "two mutants"),
            ({"minimum_verified": 2}, "minimum_verified"),
            ({"negative_diagnostics": ["resource limit exceeded"]}, "not a prover diagnostic"),
            ({"unexpected": 1}, "unknown contract keys"),
            ({"summary": "two\nlines"}, "one sentence"),
        ):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                RUNNER.normalize("demo", contract(**change))
        unbound = contract()
        del unbound["mutants"][0]["source"]
        with self.assertRaisesRegex(ValueError, "must name its source"):
            RUNNER.normalize("demo", unbound)

    def test_trust_holes_are_refused_unless_listed_with_a_reason(self):
        for hole, pattern in (
            ("assume(value < 4);", "assume("), ("admit();", "admit("),
            ("#[verifier::external_body]", "external_body|#[verifier::external"),
            ("#[verifier::external]", "#[verifier::external"),
            ("#[verifier(external)]", "#[verifier::external"), ("#[verifier::truncate]", "#[verifier::truncate]"),
            ("#[verifier::exec_allows_no_decreases_clause]", "#[verifier::exec_allows_no_decreases_clause]"),
            ("assume_specification", "assume_specification"), ("external_fn_specification", "external_fn_specification"),
            ("Tracked::assume_new()", "assume_new"),
        ):
            template = TEMPLATE.replace("fn main() {", "// " + hole + "\nfn main() {")
            with self.subTest(hole=hole), tempfile.TemporaryDirectory() as folder:
                repository = Repository(folder, template=template)
                with self.assertRaisesRegex(ValueError, "trust hole"):
                    RUNNER.prepare(repository.load(), repository.read)
                patterns = sorted(pattern.split("|"))
                trusted = [{"pattern": name, "file": "proofs/demo.rs", "reason": "demonstration"} for name in patterns]
                repository = Repository(folder, contract(trusted=trusted), template)
                prepared = RUNNER.prepare(repository.load(), repository.read)
                self.assertEqual([hole[:2] for hole in prepared["holes"]], [(name, "proofs/demo.rs") for name in patterns])
        with tempfile.TemporaryDirectory() as folder:
            trusted = [{"pattern": "assume(", "file": "proofs/demo.rs", "reason": "no longer used"}]
            repository = Repository(folder, contract(trusted=trusted))
            with self.assertRaisesRegex(ValueError, "stale trusted"):
                RUNNER.prepare(repository.load(), repository.read)

    def test_only_is_refused_in_ci(self):
        contracts = {"alpha": {}, "beta": {}}
        self.assertEqual(RUNNER.selection("beta", contracts, {}), ["beta"])
        self.assertEqual(RUNNER.selection(None, contracts, {"CI": "true"}), ["alpha", "beta"])
        for environ in ({"CI": "true"}, {"CI": "1"}, {"GITHUB_ACTIONS": "true"}):
            with self.subTest(environ=environ), self.assertRaisesRegex(ValueError, "CI runs every contract"):
                RUNNER.selection("beta", contracts, environ)
        with self.assertRaisesRegex(ValueError, "Unknown contract"):
            RUNNER.selection("gamma", contracts, {})
        with self.assertRaisesRegex(ValueError, "CI runs every contract"):
            RUNNER.main(["--cache", "/unused", "--output", "/unused", "--only", "http-number"], {"CI": "true"})

    def test_shards_run_each_contract_exactly_once(self):
        contracts = {name: {} for name in "abcdefg"}
        for count in (1, 2, 3, 4, 7, 9):
            with self.subTest(count=count):
                shards = [RUNNER.selection(None, contracts, {"CI": "true"}, "%d/%d" % (k, count))
                          for k in range(1, count + 1)]
                self.assertEqual(sorted(name for shard in shards for name in shard), list(contracts))
                self.assertLessEqual(max(map(len, shards)) - min(map(len, shards)), 1)
        self.assertEqual(RUNNER.selection(None, contracts, {}, "2/3"), ["b", "e"])
        for bad in ("0/4", "5/4", "1/0", "1", "a/b", "1/4 ", "-1/4", "1/4/2", ""):
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "K/N"):
                RUNNER.selection(None, contracts, {}, bad)
        with self.assertRaisesRegex(ValueError, "do not combine"):
            RUNNER.selection("a", contracts, {}, "1/2")

    def test_retired_tests_must_be_gone_from_an_existing_module(self):
        with tempfile.TemporaryDirectory() as folder:
            repository = Repository(folder)
            item = repository.load()
            self.assertEqual(RUNNER.resolve_test("demo::step::tests::steps_once", repository.root),
                             ("crates/demo/src/step/tests.rs", []))
            RUNNER.check_retired(item, repository.read, repository.root)
            (repository.root / "crates/demo/src/step/tests.rs").write_text("#[test]\nfn steps_once() {}\n")
            with self.assertRaisesRegex(ValueError, "still exists"):
                RUNNER.check_retired(item, repository.read, repository.root)
            (repository.root / "crates/demo/src/step/tests.rs").unlink()
            (repository.root / "crates/demo/src/step.rs").write_text(ITEMS + "#[cfg(test)]\nmod tests {\n}\n")
            self.assertEqual(RUNNER.resolve_test("demo::step::tests::steps_once", repository.root),
                             ("crates/demo/src/step.rs", ["tests"]))
            RUNNER.check_retired(item, repository.read, repository.root)
            item["retired_tests"] = [{"test": "demo::step::spelling::steps_once", "covered_by": "x"}]
            with self.assertRaisesRegex(ValueError, "module spelling is not in"):
                RUNNER.check_retired(item, repository.read, repository.root)
            item["retired_tests"] = [{"test": "missing::step::tests::steps_once", "covered_by": "x"}]
            with self.assertRaisesRegex(ValueError, "unknown crate"):
                RUNNER.check_retired(item, repository.read, repository.root)

    def test_mutants_count_only_when_the_prover_rejects_them(self):
        item = {"name": "demo", "minimum_verified": 2, "negative_diagnostics": ("postcondition not satisfied",)}
        prepared = {"mutants": [("weak", ""), ("slow", ""), ("rejected", "")]}
        proved = {"success": True, "errors": 0, "is-verifying-entire-crate": True, "verified": 2}
        rejected = {"success": False, "errors": 1, "encountered-vir-error": False,
                    "error_diagnostics": ["postcondition not satisfied"]}
        outcomes = {"production": (0, proved), "weak": (0, proved),
                    "slow": subprocess.TimeoutExpired("verus", 120), "rejected": (1, rejected)}
        result = RUNNER.judge(TOOLS, item, prepared, outcomes)
        self.assertEqual(result["error"], "Broken production variant was not rejected by the prover: weak")
        self.assertIn("TimeoutExpired", result["negative_controls"]["slow"]["exception"])
        outcomes["weak"] = (1, rejected)
        result = RUNNER.judge(TOOLS, item, prepared, outcomes)
        self.assertEqual(result["error"], "Broken production variant was not rejected by the prover: slow")
        outcomes["slow"] = (1, rejected)
        self.assertNotIn("error", RUNNER.judge(TOOLS, item, prepared, outcomes))
        outcomes["production"] = (0, dict(proved, verified=1))
        self.assertIn("non-vacuity", RUNNER.judge(TOOLS, item, prepared, outcomes)["error"])
        for key in proved:
            with self.subTest(missing=key):
                outcomes["production"] = (0, {k: v for k, v in proved.items() if k != key})
                self.assertIn("error", RUNNER.judge(TOOLS, item, prepared, outcomes))
        outcomes["production"] = (0, proved)
        outcomes["rejected"] = (1, {"error_diagnostics": ["postcondition not satisfied"]})
        self.assertEqual(RUNNER.judge(TOOLS, item, prepared, outcomes)["error"],
                         "Broken production variant was not rejected by the prover: rejected")

    def test_index_counts_properties_mutants_and_retired_tests(self):
        with tempfile.TemporaryDirectory() as folder:
            repository = Repository(folder)
            text = RUNNER.index_text({"demo": repository.load()}, repository.read)
            self.assertIn("| `demo` | `crates/demo/src/step.rs`<br>`crates/demo/src/double.rs` | "
                          "A demonstration contract. | 4 | 3 | 1 |", text)

    def test_repository_index_is_current(self):
        contracts, _ = RUNNER.load_contracts()
        read = lambda path: (RUNNER.ROOT / path).read_text()
        self.assertEqual(read(RUNNER.INDEX), RUNNER.index_text(contracts, read),
                         "Run verify-runtime.py --write-index")


if __name__ == "__main__":
    unittest.main()
