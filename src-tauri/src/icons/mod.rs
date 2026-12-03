use base64::{engine::general_purpose::STANDARD, Engine};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::storage::engine::sha256_hex;

pub struct IconCache {
    cache_dir: PathBuf,
}

impl IconCache {
    pub fn default_root() -> Self {
        let cache_dir = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("SidePocket")
            .join("cache")
            .join("icons");
        let _ = fs::create_dir_all(&cache_dir);
        let cache = Self { cache_dir };
        cache.prune_cache(300);
        cache
    }

    pub fn prune_cache(&self, max_files: usize) {
        let Ok(entries) = fs::read_dir(&self.cache_dir) else {
            return;
        };
        let mut files: Vec<(PathBuf, std::time::SystemTime)> = entries
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) != Some("png") {
                    return None;
                }
                let modified = e
                    .metadata()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .unwrap_or(UNIX_EPOCH);
                Some((p, modified))
            })
            .collect();

        if files.len() <= max_files {
            return;
        }
        files.sort_by(|a, b| b.1.cmp(&a.1));
        for (stale_path, _) in files.into_iter().skip(max_files) {
            let _ = fs::remove_file(stale_path);
        }
    }

    pub fn get_icons_batch(&self, paths: &[String]) -> HashMap<String, String> {
        let mut map = HashMap::new();
        for raw in paths {
            let p = Path::new(raw);
            if !p.exists() {
                continue;
            }
            if let Some(data_url) = self.get_icon_data_url(p) {
                map.insert(raw.clone(), data_url);
            }
        }
        map
    }

    pub fn get_icon_data_url(&self, path: &Path) -> Option<String> {
        let meta = fs::metadata(path).ok()?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let is_dir = meta.is_dir();

        let key = sha256_hex(format!("{}|{}|{}", path.to_string_lossy(), mtime, is_dir).as_bytes());
        let cached_png = self.cache_dir.join(format!("{}.png", key));

        if cached_png.exists() {
            if let Ok(bytes) = fs::read(&cached_png) {
                return Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)));
            }
        }

        let png_bytes = extract_shell_icon_png(path)?;
        let _ = fs::create_dir_all(&self.cache_dir);
        let tmp = cached_png.with_extension("png.tmp");
        if fs::write(&tmp, &png_bytes).is_ok() {
            let _ = fs::rename(&tmp, &cached_png);
        }

        Some(format!(
            "data:image/png;base64,{}",
            STANDARD.encode(png_bytes)
        ))
    }
}

#[cfg(target_os = "windows")]
fn extract_shell_icon_png(path: &Path) -> Option<Vec<u8>> {
    use std::ffi::c_void;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC,
        BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
    };
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let hpath = HSTRING::from(path);
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&hpath, None).ok()?;

        let hbitmap: HBITMAP = factory
            .GetImage(
                SIZE { cx: 64, cy: 64 },
                SIIGBF_BIGGERSIZEOK | SIIGBF_ICONONLY,
            )
            .ok()?;

        if hbitmap.0.is_null() {
            return None;
        }

        let mut bmp = BITMAP::default();
        let got_obj = GetObjectW(
            HGDIOBJ(hbitmap.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&mut bmp as *mut BITMAP).cast::<c_void>()),
        );

        let width = bmp.bmWidth;
        let height = bmp.bmHeight;
        if got_obj == 0 || width <= 0 || height <= 0 {
            let _ = DeleteObject(HGDIOBJ(hbitmap.0));
            return None;
        }

        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(screen_dc);

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
        let lines = GetDIBits(
            mem_dc,
            hbitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast::<c_void>()),
            &mut bmi,
            DIB_RGB_COLORS,
        );

        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        let _ = DeleteObject(HGDIOBJ(hbitmap.0));

        if lines == 0 {
            return None;
        }

        // BGRA -> RGBA，并兼容传统无 Alpha 图标
        let mut has_alpha = false;
        for chunk in pixels.chunks_exact_mut(4) {
            chunk.swap(0, 2);
            if chunk[3] != 0 {
                has_alpha = true;
            }
        }
        if !has_alpha {
            for chunk in pixels.chunks_exact_mut(4) {
                if chunk[0] != 0 || chunk[1] != 0 || chunk[2] != 0 {
                    chunk[3] = 255;
                }
            }
        }

        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().ok()?;
            writer.write_image_data(&pixels).ok()?;
        }

        Some(out)
    }
}

#[cfg(not(target_os = "windows"))]
fn extract_shell_icon_png(_path: &Path) -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn test_icon_cache_pruning() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("sidepocket-icon-prune-{nanos}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        for i in 0..6 {
            let p = dir.join(format!("icon-{i}.png"));
            fs::write(&p, b"png").unwrap();
            std::thread::sleep(Duration::from_millis(8));
        }

        let cache = IconCache {
            cache_dir: dir.clone(),
        };
        cache.prune_cache(3);

        let remaining: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(remaining.len(), 3);
        let _ = fs::remove_dir_all(&dir);
    }
}
