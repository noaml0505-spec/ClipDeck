//! Test-only helpers: generate tiny real clips with ffmpeg.
use std::path::{Path, PathBuf};

/// A 320x180 60fps H.264 clip with `audio_tracks` AAC tracks (each a different sine).
pub fn make_clip(dir: &Path, name: &str, audio_tracks: u32, seconds: u32) -> PathBuf {
    let out = dir.join(name);
    let mut cmd = crate::proc::command("ffmpeg");
    cmd.args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc=size=320x180:rate=60:duration={seconds}"));
    for t in 0..audio_tracks {
        cmd.args(["-f", "lavfi", "-i"])
            .arg(format!("sine=frequency={}:duration={seconds}", 300 + 200 * t));
    }
    cmd.args(["-map", "0:v"]);
    for t in 0..audio_tracks {
        cmd.args(["-map", &format!("{}:a", t + 1)]);
    }
    cmd.args(["-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac", "-shortest"])
        .arg(&out);
    let status = cmd.status().expect("ffmpeg must be on PATH for tests");
    assert!(status.success(), "fixture generation failed");
    out
}

/// An .mp4 with a single AAC track and no video (like an exported audio clip).
pub fn make_audio_only(dir: &Path, name: &str, seconds: u32) -> PathBuf {
    let out = dir.join(name);
    let status = crate::proc::command("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("sine=frequency=440:duration={seconds}"))
        .args(["-c:a", "aac"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    out
}
