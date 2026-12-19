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
