//! Tests for SFZ header levels, CC gating, `volume` / `offset`, and the optional real
//! Accurate Salamander banks (`NS4_SALAMANDER_SFZ`, skipped when unset or missing).

use super::sfz::parse_sfz_regions;
use super::NpnoSound;
use std::path::Path;

#[test]
fn master_level_is_inherited_and_curve_opcodes_do_not_leak() {
    let r = parse_sfz_regions(
        "<global> lovel=1\n\
         <master> hivel=100\n\
         <curve> curve_index=11\n v000=0 v127=1\n\
         <group> tune=3\n\
         <region> sample=a.wav key=60\n\
         <master> hivel=50\n\
         <region> sample=b.wav key=61",
    );
    assert_eq!(r.len(), 2);
    assert_eq!((r[0].vel_low, r[0].vel_high, r[0].tune_cents), (1, 100, 3));
    assert_eq!((r[1].vel_low, r[1].vel_high, r[1].tune_cents), (1, 50, 0));
}

#[test]
fn cc_gated_regions_follow_the_control_defaults() {
    let sfz = "<control> set_cc20=0 set_cc21=9\n\
         <master> locc20=1\n\
         <region> sample=off.wav key=60\n\
         <master> locc21=1\n\
         <region> sample=on.wav key=61\n\
         <master>\n\
         <region> sample=pedal.wav key=62 on_locc64=127 on_hicc64=127\n\
         <region> sample=plain.wav key=63";
    let names: Vec<_> = parse_sfz_regions(sfz)
        .into_iter()
        .filter_map(|r| r.sample)
        .collect();
    assert_eq!(names, ["on.wav", "plain.wav"]);
}

fn wav16(samples: &[i16]) -> Vec<u8> {
    let mut w = b"RIFF".to_vec();
    w.extend((36 + 2 * samples.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([1, 0, 1, 0]);
    w.extend(48_000u32.to_le_bytes());
    w.extend(96_000u32.to_le_bytes());
    w.extend([2, 0, 16, 0]);
    w.extend(b"data");
    w.extend((2 * samples.len() as u32).to_le_bytes());
    samples.iter().for_each(|s| w.extend(s.to_le_bytes()));
    w
}

/// 24-bit mono `WAVE_FORMAT_EXTENSIBLE` file (tag 0xFFFE, PCM sub-format) of the given samples.
fn wav24_extensible(samples: &[i32]) -> Vec<u8> {
    let mut w = b"RIFF".to_vec();
    w.extend((60 + 3 * samples.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(40u32.to_le_bytes());
    w.extend(0xFFFEu16.to_le_bytes());
    w.extend([1, 0]);
    w.extend(48_000u32.to_le_bytes());
    w.extend((48_000u32 * 3).to_le_bytes());
    w.extend([3, 0, 24, 0]);
    w.extend([22, 0, 24, 0, 4, 0, 0, 0]); // cbSize, valid bits, channel mask
    w.extend([
        1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71,
    ]); // PCM GUID
    w.extend(b"data");
    w.extend((3 * samples.len() as u32).to_le_bytes());
    samples.iter().for_each(|s| w.extend(&s.to_le_bytes()[..3]));
    w
}

#[test]
fn extensible_24_bit_wav_decodes_like_plain_pcm() {
    let (rate, pcm) =
        super::parse_wav_mono(&wav24_extensible(&[0, 4_194_304, -4_194_304])).unwrap();
    assert_eq!(rate, 48_000.0);
    assert_eq!(pcm, vec![0.0, 0.5, -0.5]);
}

#[test]
fn volume_and_offset_become_per_stroke_fields_over_one_shared_decode() {
    let sfz = "<region> sample=a.wav key=60 volume=-6.0206 offset=2\n\
               <region> sample=a.wav key=61 pitch_keycenter=60 offset=99\n\
               <region> sample=a.wav key=62 pitch_keycenter=60";
    let mut loads = 0;
    let wav = wav16(&[16384; 10]);
    let snd = NpnoSound::from_sfz_str("T", sfz, |_| {
        loads += 1;
        Ok(wav.clone())
    })
    .unwrap();
    assert_eq!(loads, 1, "the file is read and decoded once");
    assert_eq!(snd.strokes.len(), 3);
    assert!(std::sync::Arc::ptr_eq(
        &snd.strokes[0].pcm,
        &snd.strokes[2].pcm
    ));
    assert_eq!(snd.strokes[0].start_frame, 2);
    assert!((snd.strokes[0].gain - 0.5).abs() < 1e-4, "-6.02 dB halves");
    assert_eq!(
        snd.strokes[1].start_frame, 9,
        "offset past the end keeps the last frame"
    );
    assert_eq!((snd.strokes[2].start_frame, snd.strokes[2].gain), (0, 1.0));
}

#[test]
fn an_ignored_header_keeps_the_group_as_the_ancestor_of_the_next_region() {
    let r = parse_sfz_regions(
        "<group> key=60 tune=5\n<curve> curve_index=1\nv000=0\n<region> sample=a.wav",
    );
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].key_low, r[0].key_high, r[0].tune_cents), (60, 60, 5));
}

#[test]
fn a_nan_volume_is_ignored_and_infinity_clamps_to_a_finite_gain() {
    let r = parse_sfz_regions(
        "<group> volume=-3\n<region> sample=a.wav volume=NaN\n<region> sample=b.wav volume=inf",
    );
    assert_eq!(r[0].volume_db, -3.0, "NaN keeps the inherited volume");
    assert_eq!(r[1].volume_db, 24.0, "inf clamps to the +24 dB ceiling");
    assert!(r.iter().all(|r| r.gain().is_finite()));
}

/// Voice amplitudes `(attack, key-up)` of a note-on then note-off on a bank with `opcodes` on both regions.
fn attack_and_release_amps(opcodes: &str) -> (f32, f32) {
    use super::PianoLayer;
    let sfz = format!(
        "<region> sample=a.wav lokey=60 hikey=60 {opcodes}\n\
         <region> sample=a.wav lokey=60 hikey=60 trigger=release {opcodes}"
    );
    let wav = wav16(&[16384; 4096]);
    let snd = NpnoSound::from_sfz_str("T", &sfz, |_| Ok(wav.clone())).unwrap();
    let mut piano = PianoLayer::new(48_000.0);
    piano.set_sound(Some(std::sync::Arc::new(snd)));
    piano.note_on(60, 110);
    let attack = piano.voices.iter().find(|v| v.active).unwrap().amp;
    piano.note_off(60);
    let rel = piano
        .voices
        .iter()
        .find(|v| v.active && v.is_release_sample)
        .unwrap();
    (attack, rel.amp)
}

/// `volume` scales each stroke once, at playback: the excitation the key-up voice inherits from
/// the attack stays the note's own, so the release is not trimmed twice.
#[test]
fn volume_does_not_leak_into_the_voice_amplitude_that_feeds_the_release() {
    let plain = attack_and_release_amps("");
    let trimmed = attack_and_release_amps("volume=-6.0206");
    assert!(plain.1 > 0.0, "a key-up voice was spawned");
    assert_eq!(plain, trimmed);
}

#[test]
fn a_sample_that_is_not_a_regular_file_is_rejected_before_it_is_read() {
    let dir = std::env::temp_dir().join(format!("ns4-sfz-dir-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("p.sfz"), "<region> sample=sub key=60\n").unwrap();
    let err = NpnoSound::from_sfz_path(&dir.join("p.sfz")).err().unwrap();
    assert!(err.contains("not a regular file"), "{err}");
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn absolute_drive_and_unc_sample_paths_are_rejected_but_dotdot_is_kept() {
    let dir = std::env::temp_dir().join(format!("ns4-sfz-abs-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("bank")).unwrap();
    std::fs::write(dir.join("a.wav"), wav16(&[0, 1000, -1000, 0])).unwrap();
    for bad in [
        "/etc/hostname",
        "\\\\host\\share\\x.wav",
        "C:\\x.wav",
        "C:x.wav",
    ] {
        std::fs::write(
            dir.join("bank/p.sfz"),
            format!("<region> sample={bad} key=60\n"),
        )
        .unwrap();
        let err = NpnoSound::from_sfz_path(&dir.join("bank/p.sfz"))
            .err()
            .unwrap();
        assert!(err.contains("must be relative"), "{bad}: {err}");
    }
    std::fs::write(dir.join("bank/p.sfz"), "<region> sample=..\\a.wav key=60\n").unwrap();
    assert!(NpnoSound::from_sfz_path(&dir.join("bank/p.sfz")).is_ok());
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn a_nan_sample_in_a_float_wav_decodes_to_silence() {
    let mut w = b"RIFF".to_vec();
    w.extend(48u32.to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([3, 0, 1, 0]);
    w.extend(48_000u32.to_le_bytes());
    w.extend(192_000u32.to_le_bytes());
    w.extend([4, 0, 32, 0]);
    w.extend(b"data");
    w.extend(8u32.to_le_bytes());
    w.extend(f32::NAN.to_le_bytes());
    w.extend(0.5f32.to_le_bytes());
    let (_, pcm) = super::parse_wav_mono(&w).unwrap();
    assert_eq!(pcm, [0.0, 0.5]);
}

#[test]
fn a_wav_over_the_decoded_frame_cap_is_rejected_before_allocating() {
    let mut w = wav16(&[0; 4]);
    let big = (super::audio_decode::MAX_FILE_FRAMES as u32 + 1) * 2;
    // The `data` size field claims more than the file holds; the cap reads the real payload, so
    // build a payload one frame over the cap instead.
    let _ = big;
    w.truncate(44);
    w.extend(vec![0u8; 2 * super::audio_decode::MAX_FILE_FRAMES]);
    let n = (w.len() - 44) as u32;
    w[40..44].copy_from_slice(&n.to_le_bytes());
    assert!(
        super::parse_wav_mono(&w).is_ok(),
        "exactly the cap is allowed"
    );
    w.extend([0, 0]);
    let n = (w.len() - 44) as u32;
    w[40..44].copy_from_slice(&n.to_le_bytes());
    let err = super::parse_wav_mono(&w).err().unwrap();
    assert!(err.contains("decoded size cap"), "{err}");
}

fn salamander_sfz() -> Option<std::path::PathBuf> {
    let dir = std::env::var("NS4_SALAMANDER_SFZ").ok()?;
    Path::new(&dir).is_file().then(|| dir.into())
}

/// Loads a real Accurate Salamander SFZ (`NS4_SALAMANDER_SFZ=<file.sfz>`), WAV or FLAC.
#[test]
fn real_accurate_salamander_loads_and_plays_every_key() {
    let Some(path) = salamander_sfz() else { return };
    let snd = NpnoSound::from_sfz_path(&path).expect("Salamander SFZ loads");
    for note in 21..=108u8 {
        assert!(
            snd.select_stroke(note, 100, false).is_some(),
            "note {note} unmapped"
        );
    }
    assert!(snd.zones.iter().all(|z| z.vel_low <= z.vel_high));
    // Sampled release is gated on CC20 (default 0), so no release zone loads at the defaults.
    assert!(snd.zones.iter().all(|z| !z.trigger_release));
    let mut seen = std::collections::HashSet::new();
    let mib = snd
        .strokes
        .iter()
        .filter(|s| seen.insert(s.pcm.as_ptr()))
        .map(|s| s.pcm.len() * 4)
        .sum::<usize>()
        >> 20;
    eprintln!(
        "{} zones, {} strokes, {mib} MiB of f32 PCM",
        snd.zones.len(),
        snd.strokes.len()
    );
}
