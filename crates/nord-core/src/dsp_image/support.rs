//! OS version support guard for firmware-derived DSP stages (Bass, Farfisa, Leslie).

use std::fmt;

/// Verified `fnv1a64` of the PNO DSP image (OS v1.60 to v1.68; identical across v1.66 and v1.68).
///
/// VERIFIED: `docs/research/os-version-agnostic-loading.md` s1 (`fnv1a64` of the 288,804 B PNO image).
pub const PNO_IMAGE_FNV: [u64; 1] = [0x93a9_0987_406b_56b3];

/// OS versions verified against the firmware-derived stages (`166` = v1.66, `168` = v1.68).
pub const VERIFIED_OS: &[u32] = &[166, 168];

/// Error returned when a firmware-derived stage is given an unsupported OS update image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FwSupport {
    pub stage: &'static str,
    pub os_version: Option<u32>,
    pub image_fnv: u64,
    pub supported: &'static [u32],
}

fn fmt_ver(v: u32) -> String {
    format!("v{}.{:02}", v / 100, v % 100)
}

impl fmt::Display for FwSupport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let os = match self.os_version {
            Some(v) => format!("OS {}", fmt_ver(v)),
            None => "OS unknown".to_string(),
        };
        let list: Vec<String> = self.supported.iter().map(|&v| fmt_ver(v)).collect();
        write!(
            f,
            "{} stage: {os} ({:016x}) is not supported; verified: {}",
            self.stage,
            self.image_fnv,
            list.join(", ")
        )
    }
}

impl std::error::Error for FwSupport {}

/// Guard `pno` (the extracted PNO DSP image) against [`PNO_IMAGE_FNV`] before row decoding.
pub fn check_pno_support(
    stage: &'static str,
    os_version: Option<u32>,
    pno: &[u8],
) -> Result<(), FwSupport> {
    let image_fnv = crate::firmware_setting::fnv1a64(pno);
    if PNO_IMAGE_FNV.contains(&image_fnv) {
        Ok(())
    } else {
        Err(FwSupport {
            stage,
            os_version,
            image_fnv,
            supported: VERIFIED_OS,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_formats_stage_version_fnv_and_verified_list() {
        for stage in ["Bass", "Farfisa", "Leslie"] {
            let err = FwSupport {
                stage,
                os_version: Some(170),
                image_fnv: 0x0123_4567_89ab_cdef,
                supported: VERIFIED_OS,
            };
            assert_eq!(
                err.to_string(),
                format!(
                    "{stage} stage: OS v1.70 (0123456789abcdef) is not supported; verified: v1.66, v1.68"
                )
            );
        }
        let unknown = FwSupport {
            stage: "Bass",
            os_version: None,
            image_fnv: 0x42,
            supported: VERIFIED_OS,
        };
        assert!(unknown.to_string().contains("OS unknown"));
    }

    #[test]
    fn check_pno_support_rejects_unknown_bytes_with_fw_support() {
        let err = check_pno_support("Farfisa", Some(170), b"wrong pno").unwrap_err();
        assert_eq!(err.stage, "Farfisa");
        assert_eq!(err.os_version, Some(170));
        assert_eq!(err.supported, VERIFIED_OS);
        assert!(err.to_string().contains("OS v1.70"));
    }
}
