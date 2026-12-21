"""Offline checks for the Wine export and the provider contract."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import wine_artifact as wa
from wine_cache_export import check_progress


class ArtifactTests(unittest.TestCase):
    def test_missing_manifest_never_creates_one(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(FileNotFoundError):
                wa.verify(Path(tmp))
            self.assertFalse((Path(tmp) / wa.MANIFEST).exists())

    def test_stale_or_partial_manifest_fails_closed(self) -> None:
        expected: dict[str, object] = {
            "schema": "prisma-wine-arm64/v3",
            "ready_for_x64_execution": False,
            "wine_sha256": "current",
            "no_preload_reserve_patch_sha256": "pinned",
        }
        wa.check_manifest(expected.copy(), expected)
        for change in [
            {"schema": "prisma-wine-arm64/v2"},
            {"ready_for_x64_execution": 0},
            {"ready_for_x64_execution": True},
            {"wine_sha256": "different"},
            {"no_preload_reserve_patch_sha256": "stale"},
        ]:
            with self.subTest(change=change), self.assertRaises(ValueError):
                wa.check_manifest({**expected, **change}, expected)
        with self.assertRaises(ValueError):
            wa.check_manifest({}, expected)

    def test_bootstrap_must_dispatch_in_order(self) -> None:
        ok = (
            "<RtlUserThreadStart>:\nadr x10, 0 <$iexit_thunk$cdecl$i8$i8>\n"
            "blr x16\nblr x11\nbl 0 <RtlExitUserThread>"
        )
        wa.validate_thunk(ok)
        for bad in [
            ok.replace("blr x16", "blr x1"),
            ok.replace("blr x11", "br x11"),
            ok.replace("bl 0", "blr 0"),
            ok + "\n<$iexit_thunk$cdecl$v$i8i8i8>",
            ok.replace("blr x11", "<RtlUserThreadStart>:\nblr x11"),
        ]:
            with self.assertRaises(ValueError):
                wa.validate_thunk(bad)

    def test_provider_arch_count_names_and_targets(self) -> None:
        spec = "".join(f"@ extern f{i}\n" for i in range(20))
        ok = "Machine: IMAGE_FILE_MACHINE_ARM64EC (0xA641)\n" + "".join(
            f"Export {{\n  Name: f{i}\n  RVA: 0x123\n}}\n" for i in range(20)
        )
        with patch.object(Path, "read_text", return_value=spec):
            self.assertEqual(wa.validate_exports(ok), "0xA641 ARM64EC")
            for bad in (
                ok.replace("ARM64EC", "AMD64"),
                ok.replace("f19", "f0"),
                ok.replace("0x123", "0x0", 1),
                ok + "Export {\n  Name: extra\n}\n",
                ok.replace("  Name: f0\n", ""),
            ):
                with self.assertRaises(ValueError):
                    wa.validate_exports(bad)

    def test_cached_run_is_required_for_replay(self) -> None:
        step = "[build 13/15] RUN make"
        cached: set[str] = set()
        check_progress({"vertexes": [{"name": step, "cached": True}]}, cached)
        self.assertEqual(cached, {step})
        with self.assertRaises(ValueError):
            check_progress({"vertexes": [{"name": step, "started": 1}]}, cached)


if __name__ == "__main__":
    unittest.main()
