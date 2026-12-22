//! Variant list and difference measure of the `optin_sweep` binary: one factory-bank pass that
//! renders every opt-in of `FirmwareOptions::from_args` against the default.

/// One switch to measure: its name and the CLI words `FirmwareOptions::from_args` parses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub name: String,
    pub args: Vec<String>,
}

/// Parses `name: --flag [value]` lines; blank lines and `#` comments are skipped.
pub fn parse_variants(text: &str) -> Result<Vec<Variant>, String> {
    let mut out: Vec<Variant> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, args) = line
            .split_once(':')
            .ok_or_else(|| format!("variant line without ':': {line:?}"))?;
        let v = Variant {
            name: name.trim().to_string(),
            args: args.split_whitespace().map(str::to_string).collect(),
        };
        if v.args.is_empty() || out.iter().any(|o| o.name == v.name) {
            return Err(format!("empty or repeated variant {:?}", v.name));
        }
        out.push(v);
    }
    Ok(out)
}

/// Energy of `variant - base` relative to the energy of `base` in dB over both channels; `None`
/// when the two renders are bit identical. A silent base reads as `+inf`.
pub fn residual_db(base: (&[f32], &[f32]), variant: (&[f32], &[f32])) -> Option<f64> {
    let (mut diff, mut reference, mut same) = (0f64, 0f64, true);
    for (a, b) in [(base.0, variant.0), (base.1, variant.1)] {
        same &= a.len() == b.len();
        for (&x, &y) in a.iter().zip(b) {
            same &= x.to_bits() == y.to_bits();
            diff += (f64::from(y) - f64::from(x)).powi(2);
            reference += f64::from(x).powi(2);
        }
    }
    (!same).then(|| 10.0 * (diff / reference).log10())
}

/// FNV-1a 64 of the sample bits of both channels, to compare renders of two builds.
pub fn audio_hash(left: &[f32], right: &[f32]) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for byte in left
        .iter()
        .chain(right)
        .flat_map(|x| x.to_bits().to_le_bytes())
    {
        h = (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_lines_parse_and_reject_duplicates() {
        let v = parse_variants("# c\n\na: --x\nb: --y on\n").unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[1].args, ["--y", "on"]);
        assert!(parse_variants("a: --x\na: --y").is_err());
        assert!(parse_variants("a:").is_err());
        assert!(parse_variants("--x").is_err());
    }

    #[test]
    fn audio_hash_sees_the_channel_contents() {
        assert_eq!(audio_hash(&[], &[]), "cbf29ce484222325");
        assert_ne!(audio_hash(&[0.0], &[]), audio_hash(&[-0.0], &[]));
    }

    #[test]
    fn residual_is_none_when_identical_and_minus_six_db_for_half_as_much_added() {
        let a = [1.0f32, -1.0];
        let b = [1.5f32, -1.5];
        assert_eq!(residual_db((&a, &a), (&a, &a)), None);
        let db = residual_db((&a, &a), (&b, &b)).unwrap();
        assert!((db + 6.0206).abs() < 1e-3, "{db}");
    }
}
