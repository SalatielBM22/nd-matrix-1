//! Sample decoding for SFZ pianos: FLAC (`fLaC`) or RIFF/WAVE, picked by the file's magic bytes
//! (the `sample=` extension is not trusted: Salamander-style banks name `.wav` in the SFZ and ship `.flac`).

use super::parse_wav_mono;
use std::io::Cursor;

/// Most frames reserved before decoding (16 Mi frames, 64 MiB of f32): about 6 minutes at 48 kHz.
const MAX_RESERVE_FRAMES: usize = MAX_FILE_FRAMES;

/// Most frames one decoded sample file may hold (16 Mi, about 6 minutes at 48 kHz; the longest
/// Accurate Salamander note is about 30 s). ASSUMED: far above any piano note, below memory-bomb
/// size; a compressed file can expand thousands of times (constant FLAC subframes), so the cap is on
/// the decoded size, not the file size.
pub const MAX_FILE_FRAMES: usize = 1 << 24;

/// Most decoded frames one SFZ bank may hold in total (512 Mi frames, 2 GiB of f32).
/// ASSUMED: Accurate Salamander measures 316 Mi frames (1209 MiB), so this leaves about 1.7x room.
pub const MAX_BANK_FRAMES: usize = 1 << 29;

/// Decodes a sample file into `(sample_rate_hz, mono f32 in [-1, 1])`.
///
/// `fLaC` goes to [`parse_flac_mono`], anything else to [`parse_wav_mono`].
pub fn parse_audio_mono(bytes: &[u8]) -> Result<(f32, Vec<f32>), String> {
    if bytes.starts_with(b"fLaC") {
        parse_flac_mono(bytes)
    } else {
        parse_wav_mono(bytes)
    }
}

/// FLAC decoder (via `claxon`, pure Rust) averaging all channels to mono, like [`parse_wav_mono`].
///
/// Samples scale by `2^(bits - 1)`, so 16/24-bit integer files give the same `f32` as the matching WAV.
/// ASSUMED: channel average (not a pan law) for stereo, inherited from the WAV path; what would
/// confirm it is a listening comparison against the stereo source.
pub fn parse_flac_mono(bytes: &[u8]) -> Result<(f32, Vec<f32>), String> {
    let mut reader =
        claxon::FlacReader::new(Cursor::new(bytes)).map_err(|e| format!("invalid FLAC: {e}"))?;
    let info = reader.streaminfo();
    let channels = info.channels as usize;
    let bits = info.bits_per_sample;
    if channels == 0 || info.sample_rate == 0 || !(1..=32).contains(&bits) {
        return Err("FLAC STREAMINFO has no valid channels, rate or bit depth".to_string());
    }
    let scale = 1.0 / (1u64 << (bits - 1)) as f32;
    // STREAMINFO is untrusted: its sample count (up to 2^36) must not size the allocation. Reserve
    // at most `MAX_RESERVE_FRAMES` up front (fallibly) and let real data grow the vector.
    let cap = info
        .samples
        .map_or(0, |n| usize::try_from(n).unwrap_or(usize::MAX))
        .min(MAX_RESERVE_FRAMES);
    let mut out = Vec::new();
    out.try_reserve(cap)
        .map_err(|_| "FLAC too large to decode".to_string())?;
    let mut acc = 0.0f32;
    let mut ch = 0usize;
    for s in reader.samples() {
        acc += s.map_err(|e| format!("FLAC decode error: {e}"))? as f32 * scale;
        ch += 1;
        if ch == channels {
            if out.len() >= MAX_FILE_FRAMES {
                return Err(format!(
                    "FLAC longer than {MAX_FILE_FRAMES} frames (decoded size cap)"
                ));
            }
            out.push((acc / channels as f32).clamp(-1.0, 1.0));
            acc = 0.0;
            ch = 0;
        }
    }
    if out.is_empty() {
        return Err("FLAC holds no audio frames".to_string());
    }
    Ok((info.sample_rate as f32, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crc8(data: &[u8]) -> u8 {
        let mut c = 0u8;
        for &b in data {
            c ^= b;
            for _ in 0..8 {
                c = if c & 0x80 != 0 {
                    (c << 1) ^ 0x07
                } else {
                    c << 1
                };
            }
        }
        c
    }

    fn crc16(data: &[u8]) -> u16 {
        let mut c = 0u16;
        for &b in data {
            c ^= u16::from(b) << 8;
            for _ in 0..8 {
                c = if c & 0x8000 != 0 {
                    (c << 1) ^ 0x8005
                } else {
                    c << 1
                };
            }
        }
        c
    }

    /// Minimal FLAC encoder for tests: one frame, VERBATIM subframes, 48 kHz.
    /// `cols[ch][i]` are the signed samples; `bits` is 16 or 24.
    /// Samples are zero-padded to 16 frames, the smallest block size FLAC allows.
    fn encode_verbatim(cols: &[Vec<i32>], bits: u32) -> Vec<u8> {
        let padded: Vec<Vec<i32>> = cols
            .iter()
            .map(|c| {
                let mut c = c.clone();
                c.resize(16, 0);
                c
            })
            .collect();
        let cols = &padded[..];
        let ch = cols.len() as u8;
        let n = cols[0].len() as u32;
        let rate = 48_000u32;
        let mut f = b"fLaC".to_vec();
        // STREAMINFO (last metadata block, 34 bytes).
        f.extend([0x80, 0, 0, 34]);
        f.extend((n as u16).to_be_bytes()); // min block size (n < 65536 in tests)
        f.extend((n as u16).to_be_bytes()); // max block size
        f.extend([0; 6]); // min/max frame size unknown
        let packed: u64 = (u64::from(rate) << 44)
            | (u64::from(ch - 1) << 41)
            | (u64::from(bits - 1) << 36)
            | u64::from(n);
        f.extend(packed.to_be_bytes());
        f.extend([0; 16]); // MD5 unknown
                           // Frame header: sync, fixed block size, block size in 16 bits, rate from STREAMINFO.
        let size_code: u8 = if bits == 16 { 0b100 } else { 0b110 };
        // Sync, fixed block size; block size code 0111 (16-bit value follows) + rate code 0000 (STREAMINFO).
        let mut h = vec![0xFF, 0xF8, 0x70, ((ch - 1) << 4) | (size_code << 1)];
        h.push(0x00); // frame number 0 (UTF-8)
        h.extend(((n - 1) as u16).to_be_bytes());
        h.push(crc8(&h));
        let mut body = h;
        let mut bitbuf: Vec<u8> = Vec::new();
        for col in cols {
            bitbuf.push(0b0000_0010); // VERBATIM subframe, no wasted bits
            for &s in col {
                if bits == 16 {
                    bitbuf.extend((s as i16).to_be_bytes());
                } else {
                    bitbuf.extend(&s.to_be_bytes()[1..]);
                }
            }
        }
        body.extend(bitbuf);
        body.extend(crc16(&body).to_be_bytes());
        f.extend(body);
        f
    }

    #[test]
    fn flac_16_bit_mono_decodes_to_scaled_f32() {
        let flac = encode_verbatim(&[vec![0, 16384, -16384, 32767]], 16);
        let (rate, pcm) = parse_flac_mono(&flac).unwrap();
        assert_eq!(rate, 48_000.0);
        assert_eq!(pcm.len(), 16);
        assert_eq!(pcm[..4], [0.0, 0.5, -0.5, 32767.0 / 32768.0]);
        assert!(pcm[4..].iter().all(|&v| v == 0.0));
    }

    #[test]
    fn flac_24_bit_stereo_averages_channels() {
        let flac = encode_verbatim(&[vec![4_194_304, 0], vec![-4_194_304, 8_388_607]], 24);
        let (_, pcm) = parse_flac_mono(&flac).unwrap();
        assert_eq!(pcm.len(), 16);
        assert!(pcm[0].abs() < 1e-7, "0.5 and -0.5 average to 0: {}", pcm[0]);
        assert!(
            (pcm[1] - 0.5).abs() < 1e-6,
            "0 and ~1.0 average to ~0.5: {}",
            pcm[1]
        );
    }

    #[test]
    fn dispatch_picks_flac_by_magic_and_wav_otherwise() {
        let flac = encode_verbatim(&[vec![1000, -1000]], 16);
        assert_eq!(parse_audio_mono(&flac).unwrap().1.len(), 16);
        assert!(parse_audio_mono(b"not audio at all").is_err());
        let mut wav = b"RIFF".to_vec();
        wav.extend(36u32.to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(44_100u32.to_le_bytes());
        wav.extend(88_200u32.to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend(2u32.to_le_bytes());
        wav.extend(16384i16.to_le_bytes());
        let (rate, pcm) = parse_audio_mono(&wav).unwrap();
        assert_eq!((rate, pcm), (44_100.0, vec![0.5]));
    }

    #[test]
    fn a_huge_declared_sample_count_does_not_size_the_allocation() {
        let mut flac = encode_verbatim(&[vec![1, 2, 3, 4]], 16);
        // STREAMINFO packs rate, channels, bits and a 36-bit sample count at bytes 18..26.
        let packed = u64::from_be_bytes(flac[18..26].try_into().unwrap()) | ((1 << 36) - 1);
        flac[18..26].copy_from_slice(&packed.to_be_bytes());
        // Before the bound this asked for 256 GiB and aborted the process.
        let (_, pcm) = parse_flac_mono(&flac).expect("decodes the frames actually present");
        assert_eq!(pcm.len(), 16);
    }

    #[test]
    fn corrupt_flac_is_an_error_not_a_panic() {
        let mut flac = encode_verbatim(&[vec![1, 2, 3, 4]], 16);
        let last = flac.len() - 1;
        flac[last] ^= 0xFF; // break the frame CRC
        assert!(parse_flac_mono(&flac).is_err());
        assert!(parse_flac_mono(b"fLaC").is_err());
    }

    #[test]
    fn truncated_flac_is_an_error_at_every_cut_point() {
        let flac = encode_verbatim(&[vec![1, 2, 3, 4]], 16);
        for cut in 0..flac.len() {
            // Must never panic; a cut inside the audio frame or header is an error.
            let r = parse_flac_mono(&flac[..cut]);
            assert!(r.is_err(), "cut at {cut} of {} decoded", flac.len());
        }
    }
}
