"""VST3 stays an optional, default-on feature of `nord-plugin` (D233, Linux aarch64 build)."""

from __future__ import annotations

import tomllib
from pathlib import Path

MANIFEST = Path(__file__).resolve().parents[2] / "crates" / "nord-plugin" / "Cargo.toml"


def test_vst3_is_a_default_feature_that_can_be_switched_off() -> None:
    manifest = tomllib.loads(MANIFEST.read_text(encoding="utf-8"))

    assert manifest["features"]["default"] == ["vst3"]
    assert manifest["features"]["vst3"] == ["nih_plug/vst3"]
    nih_plug = manifest["dependencies"]["nih_plug"]
    # nih-plug's own default features include `vst3`, so they must stay off.
    assert nih_plug["default-features"] is False
    assert nih_plug["features"] == ["standalone"]
