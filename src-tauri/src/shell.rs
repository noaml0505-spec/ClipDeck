//! What Windows itself knows about a cloud-only clip, without downloading it: the thumbnail
//! Explorer shows and the length.
use crate::probe::ProbeInfo;
use std::path::Path;

/// Length from Windows' fast properties; 0 when Windows doesn't know it without downloading.
pub fn cloud_probe(_path: &Path) -> ProbeInfo {
    ProbeInfo { duration: 0.0, audio_tracks: 0, has_video: true }
}

/// The thumbnail Explorer shows for `src`, as a 480-wide WebP at `out`.
pub fn thumbnail_webp(_src: &Path, _out: &Path) -> Result<(), String> {
    Err("no shell thumbnail".into())
}
