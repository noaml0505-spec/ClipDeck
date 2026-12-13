//! Frame-accurate trim, audio-stem removal and audio-only export, all via ffmpeg.
use serde::Deserialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditSpec {
    /// Parts of the clip to keep, in order; they are joined back to back.
    pub segments: Vec<Segment>,
    /// One flag per stem, in `stems_for` order. Ignored for clips with a single stem.
    pub keep: Vec<bool>,
}

/// Mirror of the UI's `layoutFor`: which (1-based) tracks are the playable stems.
pub fn stems_for(audio_tracks: u32) -> Vec<u32> {
    match audio_tracks {
        0 => vec![],
        1 | 2 => vec![1],
        3 => vec![2, 3],
        _ => vec![2, 3, 4],
    }
}

const ENCODERS: [&str; 4] = ["h264_nvenc", "h264_qsv", "h264_amf", "libx264"];

/// First hardware encoder that actually works on this PC, else libx264. Cached.
pub fn detect_encoder() -> &'static str {
    static ENCODER: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    ENCODER.get_or_init(|| {
        ENCODERS
            .into_iter()
            .find(|enc| {
                crate::proc::command("ffmpeg")
                    .args(["-v", "error", "-f", "lavfi", "-i", "testsrc=size=256x144:rate=30:duration=0.1", "-c:v", enc, "-f", "null", "-"])
                    .output()
                    .is_ok_and(|o| o.status.success())
            })
            .unwrap_or("libx264")
    })
}

fn quality_args(encoder: &str) -> &'static [&'static str] {
    match encoder {
        "h264_nvenc" => &["-preset", "p4", "-rc", "vbr", "-cq", "19", "-b:v", "0"],
        "h264_qsv" => &["-global_quality", "19"],
        "h264_amf" => &["-quality", "quality", "-rc", "cqp", "-qp_i", "19", "-qp_p", "19"],
        _ => &["-crf", "18", "-preset", "veryfast"],
    }
}

fn os(v: &[&str]) -> Vec<OsString> {
    v.iter().map(OsString::from).collect()
}

impl EditSpec {
    pub fn duration(&self) -> f64 {
        self.segments.iter().map(|s| s.end - s.start).sum()
    }

    fn validate(&self) -> Result<(), String> {
        if self.segments.is_empty() {
            return Err("Nothing left to keep. Make the kept part longer.".into());
        }
        let mut prev_end = 0.0;
        for s in &self.segments {
            if !(s.start >= prev_end - 1e-6 && s.end > s.start + 0.05) {
                return Err("The kept parts overlap or are too short.".into());
            }
            prev_end = s.end;
        }
        Ok(())
    }
}

/// What one output audio track is made of.
enum AudioOut {
    /// Track 1 rebuilt as the mix of these kept stems (silence if none).
    Mix(Vec<u32>),
    /// A source track, passed through or silenced.
    Track(u32, bool),
}

/// Trim every kept segment from each stream, then concat them. With one segment this is a plain
/// frame-accurate trim. The input is seeked to the first segment and read only to the last.
pub fn edit_args(input: &Path, out: &Path, spec: &EditSpec, audio_tracks: u32, has_video: bool, encoder: &str) -> Vec<OsString> {
    let base = spec.segments[0].start;
    let span = spec.segments.last().unwrap().end - base;
    let mut a = os(&["-v", "error", "-y", "-ss"]);
    a.push(format!("{base:.3}").into());
    a.push("-t".into());
    a.push(format!("{span:.3}").into());
    a.push("-i".into());
    a.push(input.into());

    let stems = stems_for(audio_tracks);
    let outs: Vec<AudioOut> = match stems.len() {
        0 => vec![],
        1 => vec![AudioOut::Track(stems[0], true)],
        _ => {
            let kept = stems.iter().zip(&spec.keep).filter(|(_, k)| **k).map(|(t, _)| *t).collect();
            std::iter::once(AudioOut::Mix(kept))
                .chain(stems.iter().zip(&spec.keep).map(|(t, k)| AudioOut::Track(*t, *k)))
                .collect()
        }
    };

    // Input streams may be referenced more than once in a filtergraph.
    let mut graph = Vec::new();
    let mut concat_in = String::new();
    for (i, seg) in spec.segments.iter().enumerate() {
        let (s, e) = (seg.start - base, seg.end - base);
        if has_video {
            graph.push(format!("[0:v:0]trim=start={s:.3}:end={e:.3},setpts=PTS-STARTPTS[v{i}]"));
            concat_in.push_str(&format!("[v{i}]"));
        }
        let at = format!("atrim=start={s:.3}:end={e:.3},asetpts=PTS-STARTPTS");
        for (j, o) in outs.iter().enumerate() {
            let label = format!("[a{i}_{j}]");
            let chain = match o {
                AudioOut::Track(t, keep) => format!("[0:a:{}]{at}{}{label}", t - 1, if *keep { "" } else { ",volume=0" }),
                AudioOut::Mix(kept) => match kept.as_slice() {
                    [] => format!("[0:a:{}]{at},volume=0{label}", stems[0] - 1),
                    [t] => format!("[0:a:{}]{at}{label}", t - 1),
                    many => {
                        for t in many {
                            graph.push(format!("[0:a:{}]{at}[m{i}_{t}]", t - 1));
                        }
                        let ins: String = many.iter().map(|t| format!("[m{i}_{t}]")).collect();
                        format!("{ins}amix=inputs={}:normalize=0:duration=longest{label}", many.len())
                    }
                },
            };
            graph.push(chain);
            concat_in.push_str(&label);
        }
    }
    let mut concat_out = String::new();
    if has_video {
        concat_out.push_str("[v]");
    }
    for j in 0..outs.len() {
        concat_out.push_str(&format!("[a{j}]"));
    }
    graph.push(format!("{concat_in}concat=n={}:v={}:a={}{concat_out}", spec.segments.len(), has_video as u8, outs.len()));
    a.push("-filter_complex".into());
    a.push(graph.join(";").into());

    if has_video {
        a.extend(os(&["-map", "[v]", "-c:v", encoder]));
        a.extend(os(quality_args(encoder)));
        a.extend(os(&["-pix_fmt", "yuv420p"]));
    }
    for j in 0..outs.len() {
        a.push("-map".into());
        a.push(format!("[a{j}]").into());
    }
    if !outs.is_empty() {
        a.extend(os(&["-c:a", "aac", "-b:a", "192k"]));
    }
    a.extend(os(&["-movflags", "+faststart", "-f", "mp4"]));
    a.push(out.into());
    a
}

pub fn export_audio_args(input: &Path, out: &Path, tracks: &[u32]) -> Vec<OsString> {
    let mut a = os(&["-v", "error", "-y", "-i"]);
    a.push(input.into());
    if let [t] = tracks {
        a.push("-map".into());
        a.push(format!("0:a:{}", t - 1).into());
    } else {
        let inputs: String = tracks.iter().map(|t| format!("[0:a:{}]", t - 1)).collect();
        a.push("-filter_complex".into());
        a.push(format!("{inputs}amix=inputs={}:normalize=0:duration=longest[out]", tracks.len()).into());
        a.extend(os(&["-map", "[out]"]));
    }
    a.extend(os(&["-vn", "-c:a", "libmp3lame", "-b:a", "192k", "-f", "mp3"]));
    a.push(out.into());
    a
}

/// Run ffmpeg with `args` (which must not include -progress), reporting 0..1 progress.
pub fn run(args: Vec<OsString>, duration: f64, on_progress: &dyn Fn(f64)) -> Result<(), String> {
    use std::io::{BufRead, Read};
    use std::process::Stdio;
    let mut child = crate::proc::command("ffmpeg")
        .args(["-progress", "pipe:1", "-nostats"])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ffmpeg failed to start: {e}"))?;
    // Drain stderr on its own thread so a chatty ffmpeg can't block on a full pipe.
    let mut stderr = child.stderr.take().unwrap();
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    for line in std::io::BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()) {
            if duration > 0.0 {
                on_progress((us / 1e6 / duration).clamp(0.0, 1.0));
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let err = err_reader.join().unwrap_or_default();
    if !status.success() {
        let msg = err.lines().last().unwrap_or("unknown error").trim().to_string();
        return Err(format!("ffmpeg: {msg}"));
    }
    on_progress(1.0);
    Ok(())
}

fn split_name(clip: &Path) -> Result<(PathBuf, String), String> {
    let dir = clip.parent().ok_or("clip has no folder")?.to_path_buf();
    let stem = clip.file_stem().ok_or("clip has no name")?.to_string_lossy().to_string();
    Ok((dir, stem))
}

/// Run into `<dir>/<stem>.clipdeck-tmp` (ignored by the watcher); remove it on failure.
fn run_to_tmp(dir: &Path, stem: &str, args_for: impl Fn(&Path) -> Vec<OsString>, duration: f64, on_progress: &dyn Fn(f64)) -> Result<PathBuf, String> {
    let tmp = dir.join(format!("{stem}.clipdeck-tmp"));
    let _ = std::fs::remove_file(&tmp);
    run(args_for(&tmp), duration, on_progress).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(tmp)
}

/// `make(n)` gives the file name for attempt n (1, 2, 3…); returns the first free path.
pub fn unique_path(dir: &Path, make: impl Fn(u32) -> String) -> PathBuf {
    (1..).map(|n| dir.join(make(n))).find(|p| !p.exists()).unwrap()
}

/// Where "save as new" puts the edit of `clip` right now: `<stem>_edit.<ext>` (`_edit2`…).
pub fn save_as_path(clip: &Path) -> Result<PathBuf, String> {
    let (dir, stem) = split_name(clip)?;
    let ext = clip.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_else(|| "mp4".into());
    Ok(unique_path(&dir, |n| if n == 1 { format!("{stem}_edit.{ext}") } else { format!("{stem}_edit{n}.{ext}") }))
}

pub struct ClipMeta {
    pub audio_tracks: u32,
    pub has_video: bool,
}

/// Edit `clip` and either save as `<stem>_edit.mp4` (`_edit2`…) or replace the original
/// (original goes through `trash`). On any failure the original is untouched and no tmp is left.
pub fn apply_with(
    clip: &Path,
    spec: &EditSpec,
    meta: &ClipMeta,
    replace: bool,
    encoder: &str,
    trash: &dyn Fn(&Path) -> Result<(), String>,
    on_progress: &dyn Fn(f64),
) -> Result<PathBuf, String> {
    spec.validate()?;
    let stems = stems_for(meta.audio_tracks);
    if stems.len() > 1 && spec.keep.len() != stems.len() {
        return Err(format!("Expected {} track choices, got {}.", stems.len(), spec.keep.len()));
    }
    let (dir, stem) = split_name(clip)?;
    let tmp = run_to_tmp(
        &dir,
        &stem,
        |tmp| edit_args(clip, tmp, spec, meta.audio_tracks, meta.has_video, encoder),
        spec.duration(),
        on_progress,
    )?;
    // Replacing must not bump the clip to "newest": remember the original dates first.
    let original_times = if replace { std::fs::metadata(clip).ok() } else { None };
    let target = if replace {
        if let Err(e) = trash(clip) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        clip.to_path_buf()
    } else {
        save_as_path(clip)?
    };
    std::fs::rename(&tmp, &target).map_err(|e| format!("Couldn't save the edited clip: {e}"))?;
    if let Some(meta) = original_times {
        restore_times(&target, &meta);
    }
    Ok(target)
}

/// Best effort: give `target` the modified (and, where available, created) time of the original.
fn restore_times(target: &Path, original: &std::fs::Metadata) {
    let Ok(modified) = original.modified() else { return };
    let mut times = std::fs::FileTimes::new().set_modified(modified);
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTimesExt;
        if let Ok(created) = original.created() {
            times = times.set_created(created);
        }
    }
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(target) {
        let _ = f.set_times(times);
    }
}

pub fn apply(clip: &Path, spec: &EditSpec, meta: &ClipMeta, replace: bool, on_progress: &dyn Fn(f64)) -> Result<PathBuf, String> {
    apply_with(clip, spec, meta, replace, detect_encoder(), &crate::files::trash_clip, on_progress)
}

/// Mix the chosen tracks into `<stem>.mp3` (`<stem> (2).mp3`…) next to the clip.
pub fn export_audio(clip: &Path, tracks: &[u32], on_progress: &dyn Fn(f64)) -> Result<PathBuf, String> {
    if tracks.is_empty() {
        return Err("Choose at least one audio track.".into());
    }
    let (dir, stem) = split_name(clip)?;
    let duration = crate::probe::probe(clip).map(|p| p.duration).unwrap_or(0.0);
    let tmp = run_to_tmp(&dir, &stem, |tmp| export_audio_args(clip, tmp, tracks), duration, on_progress)?;
    let target = unique_path(&dir, |n| if n == 1 { format!("{stem}.mp3") } else { format!("{stem} ({n}).mp3") });
    std::fs::rename(&tmp, &target).map_err(|e| format!("Couldn't save the audio file: {e}"))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::make_clip;

    fn delete(p: &Path) -> Result<(), String> {
        std::fs::remove_file(p).map_err(|e| e.to_string())
    }
    fn max_volume(p: &Path, track: u32) -> f64 {
        let o = crate::proc::command("ffmpeg")
            .args(["-hide_banner", "-nostats", "-i"])
            .arg(p)
            .args(["-map", &format!("0:a:{}", track - 1), "-af", "volumedetect", "-f", "null", "-"])
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        let line = err.lines().find(|l| l.contains("max_volume")).expect("volumedetect output");
        line.split("max_volume:").nth(1).unwrap().trim().trim_end_matches(" dB").parse().unwrap()
    }
    fn tmp_files(dir: &Path) -> usize {
        std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "clipdeck-tmp")).count()
    }
    const FOUR: ClipMeta = ClipMeta { audio_tracks: 4, has_video: true };
    fn spec(start: f64, end: f64, keep: &[bool]) -> EditSpec {
        segs(&[(start, end)], keep)
    }
    fn segs(parts: &[(f64, f64)], keep: &[bool]) -> EditSpec {
        EditSpec { segments: parts.iter().map(|&(start, end)| Segment { start, end }).collect(), keep: keep.to_vec() }
    }

    #[test]
    fn cut_out_middle_joins_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "חתוך.mp4", 4, 4);
        let out = apply_with(&clip, &segs(&[(0.0, 1.0), (2.5, 4.0)], &[true, false, true]), &FOUR, false, detect_encoder(), &delete, &|_| {}).unwrap();
        let info = crate::probe::probe(&out).unwrap();
        assert!((info.duration - 2.5).abs() < 0.06, "duration {}", info.duration);
        assert_eq!(info.audio_tracks, 4);
        assert!(max_volume(&out, 3) <= -90.0);
        assert!(max_volume(&out, 1) > -40.0);
    }

    #[test]
    fn three_segments_audio_only() {
        let d = tempfile::tempdir().unwrap();
        let clip = crate::test_support::make_audio_only(d.path(), "a.mp4", 3);
        let meta = ClipMeta { audio_tracks: 1, has_video: false };
        let out = apply_with(&clip, &segs(&[(0.0, 0.5), (1.0, 1.5), (2.0, 3.0)], &[]), &meta, false, "libx264", &delete, &|_| {}).unwrap();
        assert!((crate::probe::probe(&out).unwrap().duration - 2.0).abs() < 0.08);
    }

    #[test]
    fn overlapping_or_empty_segments_rejected() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "o.mp4", 1, 2);
        let one = ClipMeta { audio_tracks: 1, has_video: true };
        assert!(apply_with(&clip, &segs(&[(0.0, 1.0), (0.5, 1.5)], &[]), &one, false, "libx264", &delete, &|_| {}).is_err());
        assert!(apply_with(&clip, &segs(&[], &[]), &one, false, "libx264", &delete, &|_| {}).is_err());
    }

    #[test]
    fn stems_for_matches_layout() {
        assert_eq!(stems_for(4), vec![2, 3, 4]);
        assert_eq!(stems_for(5), vec![2, 3, 4]);
        assert_eq!(stems_for(3), vec![2, 3]);
        assert_eq!(stems_for(2), vec![1]);
        assert_eq!(stems_for(1), vec![1]);
        assert!(stems_for(0).is_empty());
    }

    #[test]
    fn trim_is_accurate() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "קליפ עריכה.mp4", 4, 3);
        let out = apply_with(&clip, &spec(1.0, 2.0, &[true, true, true]), &FOUR, false, detect_encoder(), &delete, &|_| {}).unwrap();
        let info = crate::probe::probe(&out).unwrap();
        assert!((info.duration - 1.0).abs() < 0.05, "duration {}", info.duration);
        assert_eq!(info.audio_tracks, 4);
        assert!(info.has_video);
    }

    #[test]
    fn removed_stem_is_silent_and_mix_excludes_it() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "קליפ.mp4", 4, 2);
        let out = apply_with(&clip, &spec(0.0, 2.0, &[true, false, true]), &FOUR, false, detect_encoder(), &delete, &|_| {}).unwrap();
        assert_eq!(crate::probe::probe(&out).unwrap().audio_tracks, 4);
        assert!(max_volume(&out, 3) <= -90.0, "removed stem not silent");
        assert!(max_volume(&out, 2) > -40.0, "kept stem silent");
        assert!(max_volume(&out, 1) > -40.0, "mix silent");
    }

    #[test]
    fn all_stems_removed_gives_silent_mix() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "a.mp4", 4, 1);
        let out = apply_with(&clip, &spec(0.0, 1.0, &[false, false, false]), &FOUR, false, detect_encoder(), &delete, &|_| {}).unwrap();
        assert!(max_volume(&out, 1) <= -90.0);
    }

    #[test]
    fn save_as_new_names_edit_then_edit2() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "clip.mp4", 1, 1);
        let one = ClipMeta { audio_tracks: 1, has_video: true };
        let a = apply_with(&clip, &spec(0.0, 0.5, &[true]), &one, false, "libx264", &delete, &|_| {}).unwrap();
        let b = apply_with(&clip, &spec(0.0, 0.5, &[true]), &one, false, "libx264", &delete, &|_| {}).unwrap();
        assert_eq!(a, d.path().join("clip_edit.mp4"));
        assert_eq!(b, d.path().join("clip_edit2.mp4"));
        assert!(clip.exists());
    }

    #[test]
    fn replace_puts_result_at_original_path() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "replace me.mp4", 4, 3);
        let out = apply_with(&clip, &spec(0.5, 1.5, &[true, true, true]), &FOUR, true, detect_encoder(), &delete, &|_| {}).unwrap();
        assert_eq!(out, clip);
        let info = crate::probe::probe(&clip).unwrap();
        assert!((info.duration - 1.0).abs() < 0.05);
        assert_eq!(tmp_files(d.path()), 0);
    }

    #[test]
    fn replace_keeps_original_modified_time() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "old.mp4", 4, 3);
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(40 * 24 * 3600);
        std::fs::OpenOptions::new().write(true).open(&clip).unwrap()
            .set_times(std::fs::FileTimes::new().set_modified(old)).unwrap();
        apply_with(&clip, &spec(0.5, 1.5, &[true, true, true]), &FOUR, true, detect_encoder(), &delete, &|_| {}).unwrap();
        let got = std::fs::metadata(&clip).unwrap().modified().unwrap();
        let diff = got.duration_since(old).unwrap_or_else(|e| e.duration());
        assert!(diff < std::time::Duration::from_secs(2), "modified time was not preserved");
    }

    #[test]
    fn failed_edit_leaves_original_and_no_tmp() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "keep.mp4", 4, 1);
        let before = std::fs::metadata(&clip).unwrap().len();
        let r = apply_with(&clip, &spec(0.0, 1.0, &[true, true, true]), &FOUR, true, "no_such_encoder", &delete, &|_| {});
        assert!(r.is_err());
        assert_eq!(std::fs::metadata(&clip).unwrap().len(), before);
        assert_eq!(tmp_files(d.path()), 0);
    }

    #[test]
    fn invalid_spec_is_rejected() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "x.mp4", 4, 1);
        assert!(apply_with(&clip, &spec(0.8, 0.2, &[true, true, true]), &FOUR, false, "libx264", &delete, &|_| {}).is_err());
        assert!(apply_with(&clip, &spec(0.0, 1.0, &[true]), &FOUR, false, "libx264", &delete, &|_| {}).is_err());
    }

    #[test]
    fn edit_single_track_clip_trims() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "edited.mp4", 1, 2);
        let one = ClipMeta { audio_tracks: 1, has_video: true };
        let out = apply_with(&clip, &spec(0.5, 1.5, &[]), &one, false, detect_encoder(), &delete, &|_| {}).unwrap();
        let info = crate::probe::probe(&out).unwrap();
        assert_eq!(info.audio_tracks, 1);
        assert!((info.duration - 1.0).abs() < 0.05);
    }

    #[test]
    fn edit_audio_only_clip() {
        let d = tempfile::tempdir().unwrap();
        let clip = crate::test_support::make_audio_only(d.path(), "שמע.mp4", 2);
        let meta = ClipMeta { audio_tracks: 1, has_video: false };
        let out = apply_with(&clip, &spec(0.0, 1.0, &[]), &meta, false, "libx264", &delete, &|_| {}).unwrap();
        let info = crate::probe::probe(&out).unwrap();
        assert!(!info.has_video);
        assert!((info.duration - 1.0).abs() < 0.06, "duration {}", info.duration);
    }

    #[test]
    fn progress_reaches_one() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "p.mp4", 1, 2);
        let seen = std::sync::Mutex::new(Vec::new());
        let one = ClipMeta { audio_tracks: 1, has_video: true };
        apply_with(&clip, &spec(0.0, 2.0, &[]), &one, false, "libx264", &delete, &|r| seen.lock().unwrap().push(r)).unwrap();
        let seen = seen.into_inner().unwrap();
        assert!(seen.last().copied().unwrap_or(0.0) >= 0.99, "{seen:?}");
        assert!(seen.iter().all(|r| (0.0..=1.0).contains(r)));
    }

    #[test]
    fn export_audio_single_stem_is_mp3() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "קליפ שמע.mp4", 4, 3);
        let out = export_audio(&clip, &[3], &|_| {}).unwrap();
        assert_eq!(out, d.path().join("קליפ שמע.mp3"));
        let o = crate::proc::command("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_name", "-of", "csv=p=0"])
            .arg(&out)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "mp3");
        assert!((crate::probe::probe(&out).unwrap().duration - 3.0).abs() < 0.15);
    }

    #[test]
    fn export_audio_mixes_two_stems() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "m.mp4", 4, 1);
        let out = export_audio(&clip, &[2, 4], &|_| {}).unwrap();
        assert!(max_volume(&out, 1) > max_volume(&clip, 2));
    }

    #[test]
    fn export_audio_unique_name() {
        let d = tempfile::tempdir().unwrap();
        let clip = make_clip(d.path(), "u.mp4", 1, 1);
        export_audio(&clip, &[1], &|_| {}).unwrap();
        assert_eq!(export_audio(&clip, &[1], &|_| {}).unwrap(), d.path().join("u (2).mp3"));
        assert!(export_audio(&clip, &[], &|_| {}).is_err());
    }
}
