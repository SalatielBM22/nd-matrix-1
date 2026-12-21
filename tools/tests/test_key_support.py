import audio_notes as an
import key_support as ks


def test_frames_in_window_is_inclusive():
    times = [0.0, 0.1, 0.2, 0.3]
    assert ks.frames_in_window(times, 0.1, 0.2) == [1, 2]
    assert ks.frames_in_window(times, 0.5, 0.6) == []


def test_onset_support_counts_frames_near_the_note():
    times = [i / 10 for i in range(11)]  # 10 fps, 0..1 s
    cands = [set() for _ in times]
    for i in (4, 5, 6):
        cands[i] = {61}  # one semitone away counts at tolerance 1
    ev = [an.NoteEvent(60, 0.5, 0.9, 1.0)]
    (s1,) = ks.onset_support(ev, times, cands, pad_s=0.2, tolerance=1)  # frames 3..7
    assert s1 == 3 / 5
    (s0,) = ks.onset_support(ev, times, cands, pad_s=0.2, tolerance=0)
    assert s0 == 0.0


def test_onset_support_without_frames_is_zero_and_wanted_times_cover_windows():
    ev = [an.NoteEvent(60, 5.0, 5.2, 1.0), an.NoteEvent(60, 0.5, 0.6, 1.0)]
    times = [0.4, 0.5, 0.6]
    assert ks.onset_support(ev, times, [set()] * 3, pad_s=0.1) == [0.0, 0.0]
    assert ks.wanted_times(ev, times, 0.1) == {0, 1, 2}
