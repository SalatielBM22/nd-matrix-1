import io
import subprocess

import key_frames as kf
import numpy as np


def test_crop_filter_and_shape():
    assert (
        kf.crop_filter((0.07, 0.78, 0.93, 0.98)) == "crop=iw*0.8600:ih*0.2000:iw*0.0700:ih*0.7800"
    )
    assert kf.frame_shape((3840, 2160), (0.07, 0.78, 0.93, 0.98)) == (251, 1920)
    assert kf.frame_shape((1920, 1080), (0.0, 0.78, 1.0, 0.98)) == (216, 1920)


class _FakeProc:
    def __init__(self, payload: bytes):
        self.stdout = io.BytesIO(payload)

    def kill(self):
        pass

    def wait(self):
        pass


def test_iter_frames_splits_the_raw_stream(monkeypatch):
    h, w = kf.frame_shape((1920, 1080), (0.0, 0.5, 1.0, 1.0))
    frames = [np.full((h, w, 3), v, dtype=np.uint8) for v in (10, 20, 30)]
    payload = b"".join(f.tobytes() for f in frames) + b"\x00" * 7  # trailing partial frame
    seen = {}

    def fake_popen(cmd, **kw):
        seen["cmd"] = cmd
        return _FakeProc(payload)

    monkeypatch.setattr(subprocess, "Popen", fake_popen)
    monkeypatch.setattr(kf, "_binary", lambda name: name)
    out = list(kf.iter_frames("v.mp4", 5.0, 1.0, 2.0, (0.0, 0.5, 1.0, 1.0), size=(1920, 1080)))
    assert [round(t, 3) for t, _ in out] == [5.0, 5.5, 6.0]
    assert [int(f[0, 0, 0]) for _, f in out] == [10, 20, 30]
    assert "fps=2.0,crop=iw*1.0000:ih*0.5000:iw*0.0000:ih*0.5000,scale=1920:-1" in seen["cmd"]
