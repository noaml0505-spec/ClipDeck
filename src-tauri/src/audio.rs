use std::path::Path;

/// One audio track (1-based) as raw ADTS AAC bytes, copied without re-encoding.
pub fn read_track(path: &Path, track: u32) -> Result<Vec<u8>, String> {
    if track == 0 {
        return Err("audio tracks are 1-based".into());
    }
    let out = crate::proc::command("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-map", &format!("0:a:{}", track - 1), "-c", "copy", "-f", "adts", "pipe:1"])
        .output()
        .map_err(|e| format!("ffmpeg failed to start: {e}"))?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err(format!("ffmpeg: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::make_clip;

    #[test]
    fn audio_track_bytes_decode() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "קליפ 4.mp4", 4, 2);
        let bytes = read_track(&clip, 3).unwrap();
        let out = d.path().join("t3.aac");
        std::fs::write(&out, bytes).unwrap();
        let o = crate::proc::command("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_type,codec_name", "-of", "csv=p=0"])
            .arg(&out)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "aac,audio");
        // Raw ADTS has no duration header (ffprobe only estimates it), so decode fully and
        // count samples: 48 kHz stereo s16 → 192000 bytes per second.
        let pcm = crate::proc::command("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&out)
            .args(["-f", "s16le", "-ac", "2", "-ar", "48000", "pipe:1"])
            .output()
            .unwrap();
        let seconds = pcm.stdout.len() as f64 / 192_000.0;
        assert!((seconds - 2.0).abs() < 0.1, "decoded {seconds}s");
    }

    #[test]
    fn audio_track_out_of_range_errors() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "a.mp4", 4, 1);
        assert!(read_track(&clip, 5).is_err());
        assert!(read_track(&clip, 0).is_err());
    }
}
