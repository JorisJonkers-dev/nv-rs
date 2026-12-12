"""Tests of the one-family typed test lab (scripts/fork/family_lab.py).

Run: python3 -I -m unittest discover -s scripts/fork/tests -v
No cargo, no network, no files outside a temporary directory.
"""
import io
import json
import os
import re
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
FORK = HERE.parent
REPO = FORK.parent.parent
sys.path.insert(0, str(FORK))

import family_lab  # noqa: E402

TESTS = REPO / "crates" / "engine" / "tests"
CASES = re.compile(
    r"entry!\s*\(\s*0x([0-9a-fA-F_]+)|Diff::new\(\s*\(\s*0x([0-9a-fA-F_]+)"
)


def cases(text):
    """Every registered differential case, in source order, as its exe address."""
    return re.findall(r"entry!\s*\(\s*0x([0-9a-fA-F_]+)", text)


def without_shim(text):
    """Case addresses, leaving out the two entries the lights guard hook adds."""
    out = cases(text)
    if "pub mod dead_lights" in text:
        out = [a for a in out if a.replace("_", "").lower() not in ("00bb4740", "00c058f0")]
    return out



def lexical(path):
    """`path` with `..` taken off by its text, as cargo reads a manifest's `path`: `resolve()` would follow a link in
    the temporary folder first (`/var` is `/private/var` on macOS) and land elsewhere."""
    return Path(os.path.normpath(path))

class FamilyLab(unittest.TestCase):
    def test_a_family_assembles_only_its_translation_crates(self):
        all_parts = [p.name for p in (REPO / "crates").glob("engine-*") if p.is_dir()]
        expected = {
            "anim_keys": ["engine-fallout-cell", "engine-fallout-unplaced-a", "engine-fallout-unplaced-b", "engine-gamebryo"],
            "crt": ["engine-fallout-magic", "engine-fallout-unplaced-b"],
            "fade": [
                "engine-bs",
                "engine-fallout-cell",
                "engine-fallout-forms",
                "engine-fallout-magic",
                "engine-gamebryo",
            ],
            # The light-walk and ShadowSceneLight cases (slaterain/nv-rs#1079, #1082, #1088) also call the
            # environment, magic, interface, misc and script crates.
            "lights": [
                "engine-bs",
                "engine-fallout-cell",
                "engine-fallout-env",
                "engine-fallout-facegen",
                "engine-fallout-forms",
                "engine-fallout-interface",
                "engine-fallout-magic",
                "engine-fallout-misc",
                "engine-fallout-script",
                "engine-fallout-unplaced-b",
                "engine-gamebryo",
            ],
        }
        for name, wanted in expected.items():
            parts = family_lab.assembly_for(TESTS / f"typed_{name}.rs")
            self.assertEqual(parts, wanted, name)
            self.assertTrue(parts)
            self.assertLess(len(parts), len(all_parts), name)
            self.assertNotIn("engine", parts)
            for part in parts:
                self.assertIn(part, all_parts)
        # Crates the earlier whole-file hex sweep pulled in, but these cases never call.
        fade = family_lab.assembly_for(TESTS / "typed_fade.rs")
        for unrelated in ("engine-havok", "engine-fallout-pathfinding", "engine-fallout-script"):
            self.assertNotIn(unrelated, fade)

    def test_a_part_the_suite_names_in_a_path_is_assembled_though_no_entry_reaches_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            suite = Path(tmp) / "typed_x.rs"
            suite.write_text("use engine as _;\nfn f() { engine_platform::d3dx::matrix(); }\n", encoding="utf-8")
            self.assertEqual(family_lab.assembly_for(suite), ["engine-platform"])
            suite.write_text("use engine as _;\nuse engine_core::x;\nuse engine_typed::y;\nengine_nothing::z();\n"
                             "engine::units::q();\n", encoding="utf-8")
            self.assertEqual(family_lab.assembly_for(suite), [])

    def test_the_draw_and_shader_suites_assemble_the_platform_part_they_call(self):
        for name in ("draw", "shader"):
            self.assertIn("engine-platform", family_lab.assembly_for(TESTS / f"typed_{name}.rs"), name)

    def test_the_draw_suite_assembles_the_part_its_vtable_cases_reach(self):
        self.assertIn("engine-fallout-interface", family_lab.assembly_for(TESTS / "typed_draw.rs"))
        self.assertNotIn("engine-fallout-interface", family_lab.assembly_for(TESTS / "typed_fade.rs"))

    def test_the_labs_manifest_patches_the_crates_the_workspace_patches(self):
        root = '[workspace]\nmembers = []\n\n[patch.crates-io]\nwgpu-hal = { path = "vendor/wgpu-hal" }  # vendored\nnot-a-path = "1"\n\n[profile.dev]\nx = { path = "no" }\n'
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "lab"
            lines = family_lab.patch_lines(root, out)
            self.assertEqual(lines[:2], ["", "[patch.crates-io]"])
            self.assertEqual(len(lines), 3)  # only the path entry of the patch table
            path = (re.search(r'path = "([^"]+)"', lines[2]) or self.fail(lines[2])).group(1)
            self.assertEqual(lexical(out / path), lexical(REPO / "vendor" / "wgpu-hal"))
            self.assertEqual(family_lab.patch_lines("[workspace]\n", out), [])

    def test_a_patch_entry_in_any_toml_form_keeps_its_keys_and_is_re_pointed(self):
        root = ('[patch.crates-io]\n"wgpu-hal" = { path = "vendor/wgpu-hal", default-features = false }\n'
                'gpu = { git = "https://example.invalid/gpu", rev = "abc" }\n'
                '[patch.crates-io.naga]\npath = "vendor/naga"\nfeatures = ["wgsl-in"]\n')
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "lab"
            lines = family_lab.patch_lines(root, out)
            self.assertEqual(len(lines), 5, lines)
            hal, gpu, naga = lines[2:]
            self.assertTrue(hal.startswith('wgpu-hal = { path = "') and hal.endswith('", default-features = false }'), hal)
            self.assertTrue(naga.endswith('", features = ["wgsl-in"] }'), naga)
            self.assertEqual(gpu, 'gpu = { git = "https://example.invalid/gpu", rev = "abc" }')
            path = (re.search(r'path = "([^"]+)"', naga) or self.fail(naga)).group(1)
            self.assertEqual(lexical(out / path), lexical(REPO / "vendor" / "naga"))

    def test_the_draw_lab_is_patched_and_locked_like_the_workspace(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "lab"
            family_lab.generate(TESTS / "typed_draw.rs", out)
            self.assertIn('wgpu-hal = { path = "', (out / "Cargo.toml").read_text(encoding="utf-8"))
            self.assertEqual((out / "Cargo.lock").read_text(encoding="utf-8"), (REPO / "Cargo.lock").read_text(encoding="utf-8"))
            self.assertIn("engine-platform =", (out / "Cargo.toml").read_text(encoding="utf-8"))

    def test_a_generated_target_keeps_every_diff_case_and_links_no_facade(self):
        source = TESTS / "typed_fade.rs"
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "lab"
            family_lab.generate(source, out)
            manifest = (out / "Cargo.toml").read_text(encoding="utf-8")
            target = (out / "tests" / "typed_fade.rs").read_text(encoding="utf-8")
            self.assertEqual(cases(source.read_text(encoding="utf-8")), cases(target))
            self.assertNotIn("use engine as _;", target)
            parts = family_lab.assembly_for(source)
            assembled = ", ".join(
                ["engine_typed::units::funcs"]
                + [f"{p.replace('-', '_')}::units::funcs" for p in parts]
            )
            self.assertTrue(target.startswith("//!"))
            self.assertIn(f"engine_core::assemble!({assembled});", target)
            self.assertNotIn("\nengine =", manifest)
            self.assertIn("engine-core =", manifest)
            self.assertIn("engine-typed =", manifest)
            self.assertIn('features = ["test-support"]', manifest)
            self.assertIn('name = "typed_fade"', manifest)

    def test_every_typed_suite_gets_one_target_with_its_own_cases(self):
        suites = sorted(TESTS.glob("typed_*.rs"))
        self.assertGreater(len(suites), 30)
        total = 0
        for source in suites:
            with tempfile.TemporaryDirectory() as tmp:
                out = Path(tmp) / "lab"
                family_lab.generate(source, out)
                target = out / "tests" / f"{source.stem}.rs"
                text = target.read_text(encoding="utf-8")
                manifest = (out / "Cargo.toml").read_text(encoding="utf-8")
                self.assertNotIn("use engine as _;", text)
                self.assertEqual(
                    cases(source.read_text(encoding="utf-8")), without_shim(text)
                )
                self.assertEqual(manifest.count("[[test]]"), 1)
                self.assertIn(f'name = "{source.stem}"', manifest)
                self.assertIn(f'path = "tests/{source.stem}.rs"', manifest)
                total += len(without_shim(text))
        self.assertGreater(total, 900)
        self.assertEqual(total, sum(len(cases(p.read_text(encoding="utf-8"))) for p in suites))

    def test_the_lights_target_keeps_its_guard_helper_without_the_facade(self):
        source = TESTS / "typed_lights.rs"
        self.assertIn("engine::dead_lights::install", source.read_text(encoding="utf-8"))
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "lab"
            family_lab.generate(source, out)
            target = (out / "tests" / "typed_lights.rs").read_text(encoding="utf-8")
            self.assertTrue(target.startswith("//!"))
            self.assertIn("mod engine", target)
            self.assertIn("pub fn install", target)
            self.assertIn("engine_bs::units::bsshader::run_00bb4520::fn_00bb4740", target)
            self.assertIn(
                "engine_fallout_unplaced_b::units::unplaced::run_00c048b0::fn_00c058f0",
                target,
            )
            self.assertNotIn("crate::units::", target)
            self.assertIn("crate::engine::dead_lights::install", target)
            self.assertIn("engine_typed::units::funcs", target)
            manifest = (out / "Cargo.toml").read_text(encoding="utf-8")
            self.assertNotIn("\nengine =", manifest)
            self.assertIn("engine-fallout-unplaced-b =", manifest)

    def test_the_hygiene_rule_survives_the_copy(self):
        """Every `// Typed from` has a registered Diff case, and the copy keeps its cases.

        The repository's nvinspect test is the authority on the full rule (it also
        checks registration and the assertion chain); this is the address-level part
        the lab depends on, plus a check that generation does not drop a case.
        """
        marked = set()
        registered = set()
        for source in REPO.glob("crates/**/*.rs"):
            text = source.read_text(encoding="utf-8", errors="replace")
            # A marker is a comment line of its own, not one quoted in a test fixture
            # (nvinspect/src/native_batches.rs).
            marked.update(
                a.lower() for a in re.findall(r"(?m)^\s*// Typed from ([0-9a-fA-F]{8})", text)
            )
            for match in CASES.finditer(text):
                address = match.group(1) or match.group(2)
                registered.add(address.replace("_", "").lower())
        self.assertTrue(marked)
        self.assertEqual(marked - registered, set())
        for source in TESTS.glob("typed_*.rs"):
            with tempfile.TemporaryDirectory() as tmp:
                out = Path(tmp) / "lab"
                family_lab.generate(source, out)
                before = source.read_text(encoding="utf-8")
                after = (out / "tests" / f"{source.stem}.rs").read_text(encoding="utf-8")
                self.assertEqual(before.count("Diff::new("), after.count("Diff::new("))
                self.assertEqual(before.count(".assert_same()"), after.count(".assert_same()"))

    def test_included_tables_reach_the_generated_crate(self):
        source = TESTS / "typed_shader.rs"
        names = family_lab.INCLUDE.findall(source.read_text(encoding="utf-8"))
        self.assertTrue(names)
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "lab"
            family_lab.generate(source, out)
            for name in names:
                self.assertEqual(
                    (source.parent / name).read_text(encoding="utf-8"),
                    (out / "tests" / name).read_text(encoding="utf-8"),
                )

    def test_a_table_read_with_include_str_from_another_crate_reaches_the_generated_crate(self):
        # Regression: typed_interface reads ../../engine-core/data/overridable.tsv with include_str!, which the
        # lab crate never copied, so every build of the family failed with "couldn't read".
        source = TESTS / "typed_interface.rs"
        name = "../../engine-core/data/overridable.tsv"
        self.assertIn(name, family_lab.INCLUDE.findall(source.read_text(encoding="utf-8")))
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "lab"
            family_lab.generate(source, out)
            suite = (out / "tests" / source.name).read_text(encoding="utf-8")
            self.assertNotIn(f'"{name}"', suite)
            self.assertIn('include_str!("included/crates/engine-core/data/overridable.tsv")', suite)
            copied = out / "tests" / "included" / "crates" / "engine-core" / "data" / "overridable.tsv"
            self.assertEqual((source.parent / name).read_bytes(), copied.read_bytes())
            self.assertFalse((Path(tmp) / "engine-core").exists())  # nothing lands outside the lab crate

    def test_an_absolute_include_is_copied_inside_the_lab_crate_and_only_the_macro_literal_moves(self):
        with tempfile.TemporaryDirectory() as tmp:
            table = REPO / "crates" / "engine-core" / "data" / "overridable.tsv"
            suite = TESTS / "typed_interface.rs"
            text = suite.read_text(encoding="utf-8").replace("../../engine-core/data/overridable.tsv", str(table))
            text += f'\n// the path "{table}" in a comment stays\n'
            fake = Path(tmp) / "a" / "b" / "typed_interface.rs"
            fake.parent.mkdir(parents=True)
            fake.write_text(text, encoding="utf-8")
            shutil.copytree(TESTS / "typed_interface", fake.parent / "typed_interface")  # its helper modules
            out = Path(tmp) / "lab"
            family_lab.generate(fake, out)
            written = (out / "tests" / fake.name).read_text(encoding="utf-8")
            self.assertIn('include_str!("included/crates/engine-core/data/overridable.tsv")', written)
            self.assertIn(f'// the path "{table}" in a comment stays', written)
            copied = out / "tests" / "included" / "crates" / "engine-core" / "data" / "overridable.tsv"
            self.assertEqual(table.read_bytes(), copied.read_bytes())

    def test_an_include_outside_the_repository_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            outside = Path(tmp) / "t.tsv"
            outside.write_text("x", encoding="utf-8")
            suite = TESTS / "typed_interface.rs"
            fake = Path(tmp) / "a" / "b" / "typed_interface.rs"
            fake.parent.mkdir(parents=True)
            fake.write_text(suite.read_text(encoding="utf-8").replace(
                "../../engine-core/data/overridable.tsv", "../../t.tsv"), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "outside the repository"):
                family_lab.generate(fake, Path(tmp) / "lab")

    def test_a_helper_module_beside_the_suite_reaches_the_generated_crate(self):
        source = TESTS / "typed_lights.rs"
        names = family_lab.MODULE_PATH.findall(source.read_text(encoding="utf-8"))
        self.assertTrue(names)
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "lab"
            family_lab.generate(source, out)
            for name in names:
                self.assertEqual(
                    (source.parent / name).read_text(encoding="utf-8"),
                    (out / "tests" / name).read_text(encoding="utf-8"),
                )

    def test_the_go_task_separator_is_removed_before_the_family_name(self):
        self.assertEqual(
            family_lab.parse_run_args(["--", "fade", "culling_fade_on_visible"]),
            ("fade", ["culling_fade_on_visible"]),
        )
        self.assertEqual(
            family_lab.parse_run_args(["fade", "--", "--exact", "a"]),
            ("fade", ["--exact", "a"]),
        )
        self.assertEqual(family_lab.parse_run_args(["fade"]), ("fade", []))
        with self.assertRaises(ValueError):
            family_lab.parse_run_args([])

    def test_the_cargo_wrapper_is_an_environment_override(self):
        with mock.patch.dict("os.environ", {}, clear=True):
            self.assertEqual(family_lab.cargo_command(), ["cargo"])
        wrapped = "flock ~/.cache/nv-workers/cargo.lock ~/.local/bin/capped 10G cargo"
        with mock.patch.dict("os.environ", {"NV_FAMILY_LAB_CARGO": wrapped}):
            command = family_lab.cargo_command()
        self.assertEqual(
            command,
            [
                "flock",
                str(Path.home() / ".cache/nv-workers/cargo.lock"),
                str(Path.home() / ".local/bin/capped"),
                "10G",
                "cargo",
            ],
        )

    def test_a_run_goes_through_the_daemon_client(self):
        with mock.patch.object(family_lab, "daemon_command", return_value=["client"]), \
                mock.patch.object(family_lab, "suite", return_value=Path("typed_fade.rs")), \
                mock.patch.object(family_lab, "generate", return_value=Path("out/Cargo.toml")), \
                mock.patch.object(family_lab, "call", return_value=7) as call:
            self.assertEqual(family_lab.run(["fade", "--", "--exact", "x"]), 7)
        call.assert_called_once_with([
            "client", "test", "--manifest-path", "out/Cargo.toml", "--test", "typed_fade",
            "--", "--exact", "x",
        ], None, [])

    def run_parts(self, fake_call):
        with mock.patch.object(family_lab, "daemon_command", return_value=["client"]), \
                mock.patch.object(family_lab, "suite", return_value=Path("typed_fx.rs")), \
                mock.patch.object(family_lab, "generate", return_value=Path("out/Cargo.toml")), \
                mock.patch.object(family_lab, "call", side_effect=fake_call) as call, \
                mock.patch("sys.stdout", io.StringIO()) as out:
            status = family_lab.run(["fx"])
        return status, call, out.getvalue()

    def test_a_case_that_stops_at_an_open_function_gets_its_part_and_runs_again(self):
        # #1130: the lab builds the parts a suite names; a case reaching another one at run time stopped there
        outputs = iter([(101, "open function 00a00010: not translated yet (FalloutNV.exe)\n"),
                        (101, "open function 00b00020: not translated yet\nopen function 00c00030: not translated yet\n"),
                        (0, "test result: ok\n")])
        crates = {"00a00010": ("engine-fallout-misc", Path("m.rs")), "00b00020": ("engine-fallout-script", Path("s.rs"))}
        seen_parts = []

        def fake_call(argv, timeout, output):
            seen_parts.append(family_lab.os.environ.get("NV_FAMILY_LAB_PARTS", ""))
            code, text = next(outputs)
            output.append(text)
            return code

        with mock.patch.dict(family_lab.os.environ, {"NV_FAMILY_LAB_PARTS": ""}), \
                mock.patch.object(family_lab, "translation_crates", return_value=crates), \
                mock.patch.object(family_lab, "assembly_for", return_value=["engine-fallout-forms"]):
            status, _, out = self.run_parts(fake_call)
        self.assertEqual(status, 0)
        self.assertEqual(seen_parts, ["", "engine-fallout-misc", "engine-fallout-misc,engine-fallout-script"])
        self.assertIn("# family lab: added the part engine-fallout-misc (open function 00a00010 at run time)", out)
        self.assertNotIn("00c00030", out.split("added the part engine-fallout-script")[1])  # translated nowhere

    def test_an_open_function_translated_nowhere_or_already_built_ends_the_run(self):
        def fake_call(argv, timeout, output):
            output.append("open function 00fdf1c4: not translated yet\nopen function 00a00010: not translated yet\n")
            return 101

        with mock.patch.object(family_lab, "translation_crates",
                               return_value={"00a00010": ("engine-fallout-forms", Path("f.rs"))}), \
                mock.patch.object(family_lab, "assembly_for", return_value=["engine-fallout-forms"]):
            status, call, _ = self.run_parts(fake_call)
        self.assertEqual((status, call.call_count), (101, 1))

    def test_a_failure_with_no_open_function_ends_the_run(self):
        def fake_call(argv, timeout, output):
            output.append("error[E0425]: cannot find value\n")
            return 101

        status, call, _ = self.run_parts(fake_call)
        self.assertEqual((status, call.call_count), (101, 1))

    def test_the_part_rounds_are_bounded(self):
        def fake_call(argv, timeout, output):
            output.append(f"open function {fake_call.n:08x}: not translated yet\n")
            fake_call.n += 1
            return 101
        fake_call.n = 0x00a00000
        many = {f"{0x00a00000 + i:08x}": (f"engine-part-{i}", Path("p.rs")) for i in range(10)}
        with mock.patch.dict(family_lab.os.environ, {"NV_FAMILY_LAB_PARTS": ""}), \
                mock.patch.object(family_lab, "translation_crates", return_value=many), \
                mock.patch.object(family_lab, "assembly_for", return_value=[]):
            status, call, _ = self.run_parts(fake_call)
        self.assertEqual((status, call.call_count), (101, family_lab.PART_ROUNDS + 1))

    def test_a_direct_run_holds_the_lock_and_keeps_the_output_too(self):
        def fake_call(argv, timeout, output):
            output.append("ok\n")
            return 0

        with mock.patch.dict(family_lab.os.environ, {"NV_FAMILY_LAB_DIRECT": "1"}), \
                mock.patch.object(family_lab, "cargo_command", return_value=["cargo"]), \
                mock.patch.object(family_lab, "cargo_lock") as lock:
            status, call, _ = self.run_parts(fake_call)
        self.assertEqual((status, call.call_args.args[0][0]), (0, "cargo"))
        lock.assert_called_once_with()

    def test_call_hands_the_output_back_and_still_prints_it(self):
        out, seen = io.StringIO(), []
        with mock.patch("sys.stdout", out):
            self.assertEqual(family_lab.call([sys.executable, "-c", "print('open function x'); raise SystemExit(3)"],
                                             output=seen), 3)
        self.assertEqual("".join(seen), "open function x\n")
        self.assertIn("open function x", out.getvalue())

    def test_the_client_command_is_the_real_build_daemon_entry_point(self):
        command = family_lab.daemon_command()
        self.assertEqual(command[-2:], ["run", "--"])
        self.assertEqual(Path(command[1]).name, "build_daemon.py")
        self.assertTrue(Path(command[1]).is_file())


SELECT_SUITE = """use engine as _;
use engine_core::typed::diff::Diff;

const TARGET: u32 = 0x0012_3450;

fn helper() -> u32 {
    1
}

#[test]
fn first_other_case() {
    Diff::new(entry!(0x0099_0000, 0)).run();
}

#[test]
fn target_by_literal() {
    Diff::new(entry!(0x0012_3450, 0)).run();
}

#[test]
fn second_other_case() {
    let _ = helper();
}

#[test]
fn target_by_name() {
    let _ = engine_typed::fx::port_me(1);
}

#[test]
fn third_other_case() {}
"""


class CaseSelection(unittest.TestCase):
    """The per-attempt selection: the target function's cases and a fixed smoke subset, never the whole suite."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        patch = mock.patch.dict(family_lab.os.environ, {"NV_FAMILY_LAB_TIMINGS": folder.name})  # never the real cache
        patch.start()
        self.addCleanup(patch.stop)

    def test_the_target_cases_name_the_address_or_call_the_function_and_two_others_are_the_smoke(self):
        found = family_lab.select_cases(SELECT_SUITE, ["00123450"], {"00123450": "port_me"})
        self.assertEqual(found["targets"], ["target_by_literal", "target_by_name"])
        self.assertEqual(found["smoke"], ["third_other_case", "first_other_case"])  # the shortest, with no timings
        self.assertEqual(family_lab.case_filter(found),
                         ["--exact", "target_by_literal", "target_by_name", "third_other_case", "first_other_case"])

    def test_the_smoke_cases_are_the_fastest_a_full_run_saw_and_never_a_slow_one(self):
        # a facegen smoke case ran for over 60 s on every attempt: the first two in file order are not the cheap ones
        timings = {"order": ["second_other_case", "first_other_case", "third_other_case"], "slow": ["second_other_case"]}
        found = family_lab.select_cases(SELECT_SUITE, ["00123450"], {"00123450": "port_me"}, timings)
        self.assertEqual(found["smoke"], ["first_other_case", "third_other_case"])

    def test_a_timings_cache_that_cannot_be_written_leaves_the_run_alone(self):
        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.dict(family_lab.os.environ, {"NV_FAMILY_LAB_TIMINGS": tmp}), \
                mock.patch.object(family_lab.os, "replace", side_effect=OSError(28, "No space left on device")), \
                mock.patch("sys.stdout", io.StringIO()) as out:
            family_lab.record_timings("fx", "test b ... ok\n")
        self.assertIn("timings not kept", out.getvalue())

    def test_a_full_run_records_the_order_its_cases_finished_in_and_the_slow_ones(self):
        output = ("test b ... ok\ntest a has been running for over 60 seconds\ntest c ... FAILED\n"
                  "test a ... ok\ntest result: FAILED.\n")
        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.dict(family_lab.os.environ, {"NV_FAMILY_LAB_TIMINGS": tmp}):
            self.assertEqual(family_lab.load_timings("fx"), {"order": [], "slow": []})
            family_lab.record_timings("fx", output)
            self.assertEqual(family_lab.load_timings("fx"), {"order": ["b", "c", "a"], "slow": ["a"]})
            family_lab.record_timings("fx", "no tests ran\n")  # nothing seen: the last record stays
            self.assertEqual(family_lab.load_timings("fx")["order"], ["b", "c", "a"])
            (Path(tmp) / "fx.json").write_text("{broken", encoding="utf-8")
            self.assertEqual(family_lab.load_timings("fx"), {"order": [], "slow": []})

    def test_only_a_full_run_writes_the_timings(self):
        def fake_call(argv, timeout, output=None):
            output.append("test first_other_case ... ok\n")
            return 0

        with tempfile.TemporaryDirectory() as tmp, \
                mock.patch.dict(family_lab.os.environ, {"NV_FAMILY_LAB_TIMINGS": tmp}):
            self.run_with(["fx", "--address", "00123450"], call_side_effect=fake_call)
            self.assertFalse((Path(tmp) / "fx.json").exists())
            self.run_with(["fx"], call_side_effect=fake_call)
            self.assertEqual(family_lab.load_timings("fx")["order"], ["first_other_case"])

    def test_an_address_with_separators_or_capitals_selects_the_same_cases(self):
        found = family_lab.select_cases(SELECT_SUITE, ["0x0012_3450"], {})
        self.assertEqual(found["targets"], ["target_by_literal"])
        self.assertEqual(found["addresses"], ["00123450"])

    def test_a_constant_naming_the_address_outside_a_test_selects_nothing(self):
        found = family_lab.select_cases("const A: u32 = 0x0012_3450;\n#[test]\nfn other() {}\n", ["00123450"], {})
        self.assertEqual((found["targets"], found["smoke"]), ([], ["other"]))

    def test_a_test_attribute_with_no_function_selects_no_name(self):
        found = family_lab.select_cases("#[test]\nconst X: u32 = 0x0012_3450;\n", ["00123450"], {})
        self.assertEqual((found["targets"], found["smoke"]), ([], []))

    def test_a_suite_the_splitter_cannot_read_is_not_selected_from(self):
        self.assertIsNone(family_lab.select_cases('#[test]\nfn a() { let _ = r"x"; }\n', ["00123450"], {}))

    def test_the_typed_name_is_the_function_after_the_marker(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "fx.rs"
            source.write_text("// Typed from 00123450\n/// Doc.\n#[inline]\npub fn port_me(x: u32) -> u32 {\n    x\n}\n",
                              encoding="utf-8")
            with mock.patch.object(family_lab, "typed_files", return_value={"00123450": source}):
                self.assertEqual(family_lab.typed_names(["0x0012_3450", "00999999"]), {"00123450": "port_me"})

    def test_a_marker_with_no_function_after_it_has_no_name(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "fx.rs"
            source.write_text("// Typed from 00123450\n", encoding="utf-8")
            with mock.patch.object(family_lab, "typed_files", return_value={"00123450": source}):
                self.assertEqual(family_lab.typed_names(["00123450"]), {})

    def test_the_cases_command_prints_the_selection_without_cargo(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "typed_fx.rs"
            path.write_text(SELECT_SUITE, encoding="utf-8")
            out = io.StringIO()
            with mock.patch.object(family_lab, "suite", return_value=path), \
                    mock.patch.object(family_lab, "typed_names", return_value={}), \
                    mock.patch.object(family_lab.subprocess, "call") as call, \
                    mock.patch("sys.stdout", out):
                self.assertEqual(family_lab.main(["family_lab.py", "cases", "fx", "--address", "00123450"]), 0)
            call.assert_not_called()
            shown = json.loads(out.getvalue())
            self.assertEqual((shown["family"], shown["targets"]), ("fx", ["target_by_literal"]))
            with mock.patch.object(family_lab, "suite", return_value=path), mock.patch("sys.stderr", io.StringIO()):
                self.assertEqual(family_lab.main(["family_lab.py", "cases", "fx"]), 2)

    def run_with(self, argv, text=SELECT_SUITE, code=0, call_side_effect=None):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "typed_fx.rs"
            path.write_text(text, encoding="utf-8")
            with mock.patch.object(family_lab, "daemon_command", return_value=["client"]), \
                    mock.patch.object(family_lab, "suite", return_value=path), \
                    mock.patch.object(family_lab, "generate", return_value=Path("out/Cargo.toml")), \
                    mock.patch.object(family_lab, "typed_names", return_value={}), \
                    mock.patch.object(family_lab, "call", return_value=code, side_effect=call_side_effect) as call, \
                    mock.patch("sys.stdout", io.StringIO()) as out:
                status = family_lab.run(argv)
        return status, call, out.getvalue()

    def test_a_run_for_an_address_runs_only_the_selection_with_exact_names(self):
        status, call, _ = self.run_with(["fx", "--address", "00123450"])
        self.assertEqual(status, 0)
        call.assert_called_once_with([
            "client", "test", "--manifest-path", "out/Cargo.toml", "--test", "typed_fx",
            "--", "--exact", "target_by_literal", "third_other_case", "first_other_case"], None, [])

    def test_a_direct_run_takes_the_time_limit_too(self):
        with mock.patch.dict("os.environ", {"NV_FAMILY_LAB_DIRECT": "1"}), \
                mock.patch.object(family_lab, "cargo_command", return_value=["cargo"]):
            _, call, _ = self.run_with(["fx", "--timeout", "7"])
        call.assert_called_once_with(["cargo", "test", "--manifest-path", "out/Cargo.toml", "--test", "typed_fx"], 7.0, [])

    def test_the_cases_command_says_when_the_suite_runs_whole_and_needs_a_family(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "typed_fx.rs"
            path.write_text('#[test]\nfn a() { let _ = r"x"; }\n', encoding="utf-8")
            out = io.StringIO()
            with mock.patch.object(family_lab, "suite", return_value=path), \
                    mock.patch.object(family_lab, "typed_names", return_value={}), mock.patch("sys.stdout", out):
                self.assertEqual(family_lab.main(["family_lab.py", "cases", "fx", "--address", "00123450"]), 0)
            shown = json.loads(out.getvalue())
            self.assertEqual((shown["selection"], shown["targets"]), ("whole-suite", []))
            self.assertNotIn("filter", shown)
        with mock.patch("sys.stderr", io.StringIO()):
            self.assertEqual(family_lab.main(["family_lab.py", "cases"]), 2)

    def test_a_run_without_an_address_runs_the_whole_suite_as_before(self):
        _, call, _ = self.run_with(["fx"])
        call.assert_called_once_with(["client", "test", "--manifest-path", "out/Cargo.toml", "--test", "typed_fx"], None, [])

    def test_a_function_without_a_case_fails_the_run_and_says_what_to_add(self):
        status, call, out = self.run_with(["fx", "--address", "00777770"])
        self.assertEqual(status, family_lab.NO_CASES)
        call.assert_not_called()
        self.assertIn("no case of 00777770", out)
        self.assertIn("add a #[test]", out)

    def test_an_unreadable_suite_runs_whole_and_says_so(self):
        text = '#[test]\nfn a() { let _ = r"0x0012_3450"; }\n'
        status, call, out = self.run_with(["fx", "--address", "00123450", "--timeout", "30"], text=text)
        self.assertEqual(status, 0)
        call.assert_called_once_with(["client", "test", "--manifest-path", "out/Cargo.toml", "--test", "typed_fx"], 30.0, [])
        self.assertIn("runs the whole suite", out)

    def test_the_run_options_are_taken_out_of_the_libtest_arguments(self):
        self.assertEqual(family_lab.run_options(["--address", "a", "x", "--timeout", "5", "--address", "b"]),
                         (["a", "b"], 5.0, ["x"]))
        for bad in (["--address"], ["--timeout"], ["--timeout", "soon"], ["--timeout", "0"]):
            with self.assertRaises(ValueError):
                family_lab.run_options(bad)

    def test_a_run_past_its_time_limit_is_killed_and_exits_124(self):
        out = io.StringIO()
        cases = "import time; time.sleep(1); print('running 3 tests', flush=True); time.sleep(30)"
        with mock.patch("sys.stdout", out):
            code = family_lab.call([sys.executable, "-c", cases], 0.6, build=10)
        self.assertEqual(code, family_lab.TIMED_OUT)  # the 1 s before the cases started was the build's, not theirs
        self.assertIn("family lab: timed out after 0.6s", out.getvalue())
        self.assertEqual(family_lab.call([sys.executable, "-c", "raise SystemExit(3)"], None), 3)
        self.assertEqual(family_lab.call([sys.executable, "-c", "pass"], 10), 0)

    def test_a_build_past_its_own_limit_exits_125_and_never_counts_as_the_cases(self):
        out = io.StringIO()
        with mock.patch("sys.stdout", out):
            code = family_lab.call([sys.executable, "-c", "import time; print('Compiling engine'); time.sleep(30)"],
                                   60, build=0.5)
        self.assertEqual(code, family_lab.BUILD_TIMED_OUT)
        self.assertIn("the build passed its own limit of 0.5s; no case ran", out.getvalue())
        for line in ("     Running tests/typed_fx.rs (target/debug/deps/typed_fx-1)", "running 12 tests",
                     "     Running unittests src/lib.rs (target/x)"):
            self.assertTrue(family_lab.CASES_START.match(line), line)
        self.assertIsNone(family_lab.CASES_START.match("   Compiling engine v0.1.0"))

    def test_the_build_is_bounded_even_without_a_case_limit(self):
        out = io.StringIO()
        with mock.patch("sys.stdout", out):
            code = family_lab.call([sys.executable, "-c", "import time; time.sleep(30)"], None, build=0.5)
            self.assertEqual(code, family_lab.BUILD_TIMED_OUT)
            started = family_lab.call([sys.executable, "-c", "import time; print('running 1 test', flush=True); "
                                       "time.sleep(1)"], None, build=0.5)
        self.assertEqual(started, 0)  # the cases started in time and have no limit of their own

    def test_the_build_limit_comes_from_the_environment_or_the_default(self):
        for value, limit in (("120", 120.0), ("", float(family_lab.BUILD_TIMEOUT)), ("soon", float(family_lab.BUILD_TIMEOUT)),
                             ("-5", float(family_lab.BUILD_TIMEOUT))):
            with mock.patch.dict(family_lab.os.environ, {"NV_FAMILY_LAB_BUILD_TIMEOUT": value}):
                self.assertEqual(family_lab.build_timeout(), limit, value)

    def test_the_kill_falls_back_to_the_process_where_there_are_no_groups(self):
        proc = mock.Mock(stdout=iter([]))
        proc.poll.return_value = None
        proc.wait.return_value = 0

        class FiringTimer:
            def __init__(self, seconds, action, args=()):
                self.action, self.args = action, args

            def start(self):
                self.action(*self.args)

            def cancel(self):
                pass

        with mock.patch.object(family_lab.subprocess, "Popen", return_value=proc), \
                mock.patch.object(family_lab.threading, "Timer", FiringTimer), \
                mock.patch.object(family_lab.os, "killpg", side_effect=ProcessLookupError), \
                mock.patch("sys.stdout", io.StringIO()):
            self.assertEqual(family_lab.call(["x"], 1), family_lab.BUILD_TIMED_OUT)  # it fired before any case ran
        proc.kill.assert_called_once_with()

    def test_a_limit_reached_after_the_process_ended_keeps_its_own_status(self):
        proc = mock.Mock(stdout=iter([]))
        proc.poll.return_value = 3  # it has already ended when the timer fires
        proc.wait.return_value = 3

        class FiringTimer:
            def __init__(self, seconds, action, args=()):
                self.action, self.args = action, args

            def start(self):
                self.action(*self.args)

            def cancel(self):
                pass

        with mock.patch.object(family_lab.subprocess, "Popen", return_value=proc), \
                mock.patch.object(family_lab.threading, "Timer", FiringTimer), \
                mock.patch.object(family_lab.os, "killpg") as killpg, \
                mock.patch("sys.stdout", io.StringIO()):
            self.assertEqual(family_lab.call(["x"], 1), 3)
        killpg.assert_not_called()
        proc.kill.assert_not_called()

    def test_the_timer_never_signals_a_process_already_being_reaped(self):
        proc = mock.Mock(stdout=iter([]))
        proc.poll.return_value = None
        timers = []

        class LateTimer:
            def __init__(self, seconds, action, args=()):
                timers.append(lambda: action(*args))

            def start(self):
                pass

            def cancel(self):
                timers[0]()  # fires after the output ended, as the process is reaped

        proc.wait.return_value = 0
        with mock.patch.object(family_lab.subprocess, "Popen", return_value=proc), \
                mock.patch.object(family_lab.threading, "Timer", LateTimer), \
                mock.patch.object(family_lab.os, "killpg") as killpg, \
                mock.patch("sys.stdout", io.StringIO()):
            self.assertEqual(family_lab.call(["x"], 1), 0)
        killpg.assert_not_called()

    def test_call_without_an_output_list_still_prints_every_line(self):
        out = io.StringIO()
        with mock.patch("sys.stdout", out):
            self.assertEqual(family_lab.call([sys.executable, "-c", "print('a'); print('b')"]), 0)
        self.assertEqual(out.getvalue(), "a\nb\n")

    def test_a_timed_out_run_does_not_go_round_for_more_parts(self):
        def fake_call(argv, timeout, output):
            output.append("open function 00a00010: not translated yet\n")
            return family_lab.TIMED_OUT

        with mock.patch.object(family_lab, "translation_crates",
                               return_value={"00a00010": ("engine-fallout-misc", Path("m.rs"))}), \
                mock.patch.object(family_lab, "assembly_for", return_value=[]):
            status, call, _ = FamilyLab.run_parts(self, fake_call)  # type: ignore[arg-type]
        self.assertEqual((status, call.call_count), (family_lab.TIMED_OUT, 1))

    def test_the_real_draw_suite_selects_a_function_and_a_smoke_pair(self):
        text = (TESTS / "typed_draw.rs").read_text(encoding="utf-8")
        address = family_lab.normal(family_lab.ENTRY.search(text).group(1))
        found = family_lab.select_cases(text, [address], family_lab.typed_names([address]))
        self.assertTrue(found["targets"])
        self.assertEqual(len(found["smoke"]), 2)
        self.assertLess(len(found["targets"]) + 2, text.count("#[test]"))


if __name__ == "__main__":
    unittest.main()
