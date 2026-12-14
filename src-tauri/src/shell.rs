//! What Windows itself knows about a cloud-only clip, without downloading it: the thumbnail
//! Explorer shows (supplied by the cloud provider, e.g. OneDrive) and the length.
use crate::probe::ProbeInfo;
use std::path::Path;

/// The error `thumbnail_webp` gives while Windows is still fetching the thumbnail from the
/// cloud provider (`WTS_E_EXTRACTIONPENDING`): asking again a moment later gets it.
pub const PENDING: &str = "pending";

/// Length from Windows' fast properties; 0 when Windows doesn't know it without downloading.
pub fn cloud_probe(path: &Path) -> ProbeInfo {
    ProbeInfo { duration: imp::duration(path).unwrap_or(0.0), audio_tracks: 0, has_video: true }
}

/// The thumbnail Explorer shows for `src`, as a 480-wide WebP at `out` (atomic, like
/// `thumbs::generate`). Never reads `src`'s data: only the shell's thumbnail-only path is asked.
pub fn thumbnail_webp(src: &Path, out: &Path) -> Result<(), String> {
    let bmp = out.with_extension("bmp.tmp");
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let result = imp::thumbnail_bmp(src, 480, &bmp).and_then(|()| crate::thumbs::generate(&bmp, out));
    let _ = std::fs::remove_file(&bmp);
    result
}

/// A 32-bit, top-down BMP file of `width`×`height` BGRA pixels.
pub fn bmp_bytes(width: u32, height: u32, bgra: &[u8]) -> Vec<u8> {
    let pixels = (width * height * 4) as usize;
    let mut b = Vec::with_capacity(54 + pixels);
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&(54 + pixels as u32).to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&54u32.to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(width as i32).to_le_bytes());
    b.extend_from_slice(&(-(height as i32)).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(&[0u8; 24]); // BI_RGB, size, resolution, palette: all zero
    b.extend_from_slice(&bgra[..pixels]);
    b
}

#[cfg(windows)]
mod imp {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        HGDIOBJ,
    };
    use windows::Win32::Storage::EnhancedStorage::PKEY_Media_Duration;
    use windows::Win32::System::Com::StructuredStorage::PropVariantToUInt64;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, GPS_FASTPROPERTIESONLY};
    use windows::Win32::UI::Shell::{
        IShellItem2, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_THUMBNAILONLY,
    };

    /// COM for this call on this thread; uninitialised on drop only if this call initialised it.
    struct Com(bool);
    impl Com {
        fn init() -> Com {
            Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
        }
    }
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    pub fn duration(path: &Path) -> Option<f64> {
        let _com = Com::init();
        let w = wide(path);
        unsafe {
            let item: IShellItem2 = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
            let store: IPropertyStore = item.GetPropertyStore(GPS_FASTPROPERTIESONLY).ok()?;
            let v = store.GetValue(&PKEY_Media_Duration).ok()?;
            let ticks = PropVariantToUInt64(&v).ok()?; // 100 ns units
            (ticks > 0).then(|| ticks as f64 / 10_000_000.0)
        }
    }

    pub fn thumbnail_bmp(path: &Path, size: i32, out: &Path) -> Result<(), String> {
        let _com = Com::init();
        let w = wide(path);
        unsafe {
            let item: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).map_err(|e| e.to_string())?;
            let hbm = item
                .GetImage(SIZE { cx: size, cy: size }, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK)
                .map_err(|e| if e.code().0 as u32 == 0x8004_B205 { super::PENDING.to_string() } else { format!("no thumbnail: {e}") })?;
            let obj = HGDIOBJ(hbm.0);
            let result = (|| {
                let mut bm = BITMAP::default();
                if GetObjectW(obj, size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _)) == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
                    return Err("unreadable thumbnail".to_string());
                }
                let (width, height) = (bm.bmWidth as u32, bm.bmHeight.unsigned_abs());
                let mut info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: width as i32,
                        biHeight: -(height as i32),
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut pixels = vec![0u8; (width * height * 4) as usize];
                let dc = GetDC(None);
                let lines = GetDIBits(dc, hbm, 0, height, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
                ReleaseDC(None, dc);
                if lines == 0 {
                    return Err("unreadable thumbnail".to_string());
                }
                std::fs::write(out, super::bmp_bytes(width, height, &pixels)).map_err(|e| e.to_string())
            })();
            let _ = DeleteObject(obj);
            result
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::Path;
    pub fn duration(_: &Path) -> Option<f64> {
        None
    }
    pub fn thumbnail_bmp(_: &Path, _: i32, _: &Path) -> Result<(), String> {
        Err("no shell thumbnails on this platform".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bmp_converts_to_480_wide_webp() {
        let d = tempfile::tempdir().unwrap();
        let bmp = d.path().join("t.bmp");
        let px: Vec<u8> = (0..64 * 36).flat_map(|i| [(i % 255) as u8, 80, 200, 255]).collect();
        std::fs::write(&bmp, bmp_bytes(64, 36, &px)).unwrap();
        let out = d.path().join("t.webp");
        crate::thumbs::generate(&bmp, &out).unwrap();
        let o = crate::proc::command("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_name,width", "-of", "csv=p=0"])
            .arg(&out)
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "webp,480");
    }

    #[test]
    fn cloud_probe_on_missing_file_is_zero() {
        let info = cloud_probe(Path::new("Z:\\nope\\missing.mp4"));
        assert_eq!((info.duration, info.audio_tracks, info.has_video), (0.0, 0, true));
    }

    #[test]
    fn thumbnail_of_missing_file_fails_cleanly() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("t.webp");
        assert!(thumbnail_webp(Path::new("Z:\\nope\\missing.mp4"), &out).is_err());
        assert!(!out.exists());
        assert!(!out.with_extension("bmp.tmp").exists());
    }
}

#[cfg(all(test, windows))]
mod shell_tests {
    use super::*;

    /// Needs Windows' own video thumbnailer, so it is not run on CI.
    #[test]
    #[ignore]
    fn shell_thumbnail_of_local_clip() {
        let d = tempfile::tempdir().unwrap();
        // Windows decodes 4:2:0 H.264 only (the shared test clip is 4:4:4).
        let clip = d.path().join("a.mp4");
        let ok = crate::proc::command("ffmpeg").args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=30:duration=2", "-pix_fmt", "yuv420p", "-c:v", "libx264"]).arg(&clip).status().unwrap();
        assert!(ok.success());
        let out = d.path().join("t.webp");
        thumbnail_webp(&clip, &out).unwrap();
        assert!(out.metadata().unwrap().len() > 0);
        // Fast properties of a local file carry no length (that needs the slow handler, which
        // would read the file); for cloud placeholders the provider may supply it.
        let _ = cloud_probe(&clip);
    }
}

/// Manual check against a real OneDrive folder: `CLIPDECK_CLOUD_DIR=<folder> cargo test -- --ignored real_cloud`.
#[cfg(all(test, windows))]
mod real_cloud {
    use super::*;
    use crate::library::{collect_mp4s, file_attrs, is_cloud_only};

    #[test]
    #[ignore]
    fn real_cloud_thumbnail_does_not_download() {
        let Ok(dir) = std::env::var("CLIPDECK_CLOUD_DIR") else { return };
        let files = collect_mp4s(&[dir]);
        let cloud: Vec<_> = files.iter().filter(|(_, _, m)| is_cloud_only(file_attrs(m))).collect();
        eprintln!("found {} clips, {} cloud-only", files.len(), cloud.len());
        let (_, path, _) = cloud.first().expect("no cloud-only clip");
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("t.webp");
        let mut r = thumbnail_webp(path, &out);
        for i in 0..8 {
            if r.is_ok() { break }
            eprintln!("try {i}: {r:?}");
            std::thread::sleep(std::time::Duration::from_millis(1500));
            r = thumbnail_webp(path, &out);
        }
        let info = cloud_probe(path);
        let still = is_cloud_only(file_attrs(&std::fs::metadata(path).unwrap()));
        eprintln!("{}: thumb {:?} ({} bytes), duration {}, still cloud-only {}", path.display(), r, out.metadata().map_or(0, |m| m.len()), info.duration, still);
        assert!(still, "asking for the thumbnail downloaded the clip");
    }
}
