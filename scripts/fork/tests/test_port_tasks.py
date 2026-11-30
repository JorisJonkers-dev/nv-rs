# SPDX-License-Identifier: GPL-3.0-only
"""Tests of the factory's task selector (scripts/fork/port_tasks.py).

Run: python3 -I scripts/fork/tests/test_port_tasks.py
A synthetic repository for the rules; one test reads this repository's own benchmark set and sources.
"""
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import port_tasks

FAMILIES = ("# look-alike families\n"
            "family\tlevel\tinsns\tmembers\topen\ttranslated\tunits\tnames\ttranslated_members\topen_members\t"
            "other_members\n"
            "s1\tstrict\t12\t3\t1\t2\tu\tn\t00a00010 00a00020\t00a00030 00a00080\t\n"
            "s2\tstrict\t400\t1\t1\t0\tu\tn\t\t00a00040\t\n"
            "s3\tstrict\tn/a\t1\t1\t0\tu\tn\t\t00a00070\t\n")
MAP = ("# map\naddress\tsize\tname\tname_tier\txbox\tunit\tsubsystem\tplaced\n"
       "00a00010\t40\tThing::Typed\t\t\t\t\t\n00a00020\t44\tThing::Small\t\t\t\t\t\nnot-a-row\n")


def body(address, name, lines):
    inner = "".join("    let _ = 1;\n" for _ in range(lines))
    return f"// Translated from {address} (decompiled, FalloutNV.exe 1.4.0.525)\n/// Doc.\npub fn {name}(e: &mut Engine) {{\n{inner}}}\n\n"


class Fixture(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.write("docs/fork/port-benchmark/set.json",
                   json.dumps({"entries": [{"address": "00a00030", "source": "x", "suites": []}]}))
        self.write("research/families/families.tsv", FAMILIES)
        self.write("research/engine-map/engine_map.tsv", MAP)
        translation = (body("00a00010", "typed_one", 3) + body("00a00020", "small_one", 5)
                       + body("00a00030", "benchmark_one", 2) + body("00a00040", "large_one", 4)
                       + body("00a00050", "long_one", 200) + body("00a00070", "uncounted", 2)
                       + "// Translated from 00a00060\nconst NOT_A_FN: u32 = 1;\n"
                       + "// Translated from 00a00080\npub fn one_line(e: &mut Engine) { e.x(); }\n"
                       + "// Translated from 00a00090\npub fn unclosed(e: &mut Engine) {\n    e.x();\n")
        self.write("crates/engine-gamebryo/src/units/thing.rs", translation)
        self.write("crates/engine-typed/src/thing.rs", "// Typed from 00a00010\npub fn typed_one() {}\n")
        self.write("crates/engine/tests/typed_things.rs", "fn t() { entry!(0x00a0_0010, x); }\n")
        self.write("crates/engine/tests/typed_other.rs", "fn t() { entry!(0x00ffffff, x); }\n")  # nothing typed
        self.write("crates/viewer/src/old.rs", "// Translated from 00b00000\npub fn elsewhere() {\n}\n")
        self.write("crates/engine-gamebryo/target/junk.rs", "// Translated from 00c00000\npub fn junk() {\n}\n")
        self.write("crates/engine-gamebryo/src/units/lonely.rs", body("00d00000", "lonely", 2))

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def go(self, *args):
        out = io.StringIO()
        code = port_tasks.main(list(args), root=self.root, out=out)
        return code, [json.loads(line) for line in out.getvalue().splitlines()]


class Selection(Fixture):
    def test_only_small_unported_functions_of_a_typed_family_are_listed_smallest_first(self):
        code, rows = self.go("list")
        self.assertEqual(code, 0)
        self.assertEqual([r["address"] for r in rows], ["00a00080", "00a00020"])
        small = rows[1]
        self.assertEqual((small["family"], small["insns"], small["bytes"], small["name"]),
                         ("things", 12, 44, "Thing::Small"))
        self.assertEqual((small["lines"], small["translation_line"]), (9, 9))
        self.assertEqual(rows[0]["lines"], 2)  # a one-line function

    def test_family_progress_counts_typed_and_remaining_functions_of_each_familys_files(self):
        # thing.rs belongs to `things` (its typed function is in that suite); lonely.rs and the viewer belong to none
        counts, typed = port_tasks.family_progress(self.root)
        self.assertEqual(counts, {"things": {"typed": 1, "remaining": 7}})
        self.assertEqual(typed, port_tasks.scan(self.root)[0])  # every typed address, to tell merged ports apart
        self.assertTrue(typed)

    def test_the_benchmark_set_is_always_refused_whatever_its_size(self):
        accepted, refused = port_tasks.candidates(self.root, max_lines=10_000, max_insns=10_000)
        self.assertNotIn("00a00030", [t["address"] for t in accepted])
        self.assertIn(("00a00030", "in the frozen benchmark set"), [(t["address"], t["refused"]) for t in refused])
        self.assertEqual(self.go("check", "0x00a0_0030")[0], 1)

    def test_size_limits_and_a_missing_instruction_count_refuse(self):
        _, refused = port_tasks.candidates(self.root)
        reasons = {t["address"]: t["refused"] for t in refused}
        self.assertEqual(reasons["00a00040"], "original has 400 instructions, above 150")
        self.assertEqual(reasons["00a00070"], "no instruction count for the original")
        self.assertIn("no instruction count", reasons["00a00050"])  # no count for it either
        accepted, _ = port_tasks.candidates(self.root, max_lines=4)
        self.assertEqual([t["address"] for t in accepted], ["00a00080"])

    def test_an_address_in_two_shape_families_takes_the_larger_count(self):
        with open(self.root / "research/families/families.tsv", "a", encoding="utf-8") as table:
            table.write("s4\tloose\t90\t1\t1\t0\tu\tn\t00a00020\t\t\n")
        self.assertEqual(port_tasks.instruction_counts(self.root)["00a00020"], 90)

    def test_check_gives_the_size_or_the_reason(self):
        code, rows = self.go("check", "00a00020")
        self.assertEqual((code, rows[0]["lines"]), (0, 9))
        code, rows = self.go("check", "00a00040")
        self.assertEqual((code, rows[0]["refused"]), (1, "original has 400 instructions, above 150"))
        code, rows = self.go("check", "00a00010")
        self.assertEqual((code, rows[0]["refused"]), (1, "not an unported function of a typed family"))

    def test_family_and_limit_filters(self):
        self.assertEqual(self.go("list", "--family", "nope")[1], [])
        self.assertEqual(len(self.go("list", "--limit", "1")[1]), 1)

    def test_a_missing_or_empty_benchmark_set_is_an_error_not_an_empty_exclusion(self):
        self.write("docs/fork/port-benchmark/set.json", json.dumps({"entries": []}))
        self.assertEqual(self.go("list")[0], 2)
        (self.root / "docs/fork/port-benchmark/set.json").unlink()
        self.assertEqual(self.go("list")[0], 2)

    def test_a_missing_engine_map_only_drops_the_names(self):
        (self.root / "research/engine-map/engine_map.tsv").unlink()
        rows = self.go("list")[1]
        self.assertEqual((rows[1]["bytes"], rows[1]["name"]), (None, ""))

    def test_a_marker_far_above_any_function_is_skipped(self):
        self.assertIsNone(port_tasks.function_extent(["// Translated from 00a00001"] + ["x"] * 50, 0))

    def test_the_script_runs_as_a_command(self):
        done = subprocess.run([sys.executable, "-I", str(HERE.parent / "port_tasks.py"), "check", "00000000"],
                              capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 1)


class Repository(unittest.TestCase):
    def test_no_address_of_the_frozen_benchmark_is_ever_a_task_here(self):
        root = HERE.parent.parent.parent
        excluded = port_tasks.benchmark_addresses(root)
        self.assertEqual(len(excluded), 25)
        accepted, _ = port_tasks.candidates(root, max_lines=10_000, max_insns=10_000)
        self.assertTrue(accepted)
        self.assertFalse(excluded & {t["address"] for t in accepted})
        address = min(excluded)
        out = io.StringIO()
        self.assertEqual(port_tasks.main(["check", address], root=root, out=out), 1)
        self.assertEqual(json.loads(out.getvalue())["refused"], "in the frozen benchmark set")


if __name__ == "__main__":
    unittest.main()
