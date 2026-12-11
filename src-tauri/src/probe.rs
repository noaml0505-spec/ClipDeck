use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProbeInfo {
    pub duration: f64,
    pub audio_tracks: u32,
    /// False for audio-only .mp4 files (no frame to thumbnail).
    #[serde(default = "yes")]
    pub has_video: bool,
}

fn yes() -> bool {
    true
}

#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    streams: Vec<RawStream>,
    format: Option<RawFormat>,
}
#[derive(Deserialize)]
struct RawStream {
    codec_type: Option<String>,
}
#[derive(Deserialize)]
struct RawFormat {
    duration: Option<String>,
}

/// Duration and number of audio streams, via ffprobe.
pub fn probe(path: &Path) -> Result<ProbeInfo, String> {
    let out = crate::proc::command("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration:stream=codec_type", "-of", "json"])
        .arg(path)
        .output()
        .map_err(|e| format!("ffprobe failed to start: {e}"))?;
    if !out.status.success() {
        return Err(format!("ffprobe: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let raw: Raw = serde_json::from_slice(&out.stdout).map_err(|e| format!("ffprobe json: {e}"))?;
    let duration = raw
        .format
        .and_then(|f| f.duration)
        .and_then(|d| d.parse::<f64>().ok())
        .ok_or("no duration")?;
    let count = |kind: &str| raw.streams.iter().filter(|s| s.codec_type.as_deref() == Some(kind)).count();
    Ok(ProbeInfo { duration, audio_tracks: count("audio") as u32, has_video: count("video") > 0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::make_clip;

    #[test]
    fn probe_reads_four_tracks() {
        let dir = tempfile::tempdir().unwrap();
        let clip = make_clip(dir.path(), "קליפ test #1.mp4", 4, 2);
        let info = probe(&clip).unwrap();
        assert_eq!(info.audio_tracks, 4);
        assert!((info.duration - 2.0).abs() < 0.1, "duration {}", info.duration);
    }

    #[test]
    fn probe_reads_single_track() {
        let dir = tempfile::tempdir().unwrap();
        let clip = make_clip(dir.path(), "one.mp4", 1, 1);
        assert_eq!(probe(&clip).unwrap().audio_tracks, 1);
    }

    #[test]
    fn probe_reports_video_presence() {
        let dir = tempfile::tempdir().unwrap();
        assert!(probe(&make_clip(dir.path(), "v.mp4", 1, 1)).unwrap().has_video);
        let audio = crate::test_support::make_audio_only(dir.path(), "audio only.mp4", 1);
        let info = probe(&audio).unwrap();
        assert!(!info.has_video);
        assert_eq!(info.audio_tracks, 1);
    }

    #[test]
    fn probe_errors_on_missing_file() {
        assert!(probe(Path::new("Z:\\does\\not\\exist.mp4")).is_err());
    }
}
