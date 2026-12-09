// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Thumbnail generation and caching.
//!
//! JPEG/PNG/TIFF files are decoded directly. RAW files use an embedded
//! thumbnail or preview when the optional `gexiv2` feature is available.
//! Videos use the first frame extracted by `ffmpeg`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use image::{DynamicImage, ImageFormat};
use thiserror::Error;

use crate::branding;
use crate::fileformats::is_raw_extension;
use crate::scan::ScannedMedia;

/// Errors from the thumbnail cache.
#[derive(Debug, Error)]
pub enum ThumbnailError {
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),

    #[error("unable to determine the user cache directory")]
    NoCacheDirectory,

    #[error("image error: {0}")]
    Image(#[from] image::ImageError),
}

pub type ThumbnailResult<T> = std::result::Result<T, ThumbnailError>;

/// Cached, bounded-size thumbnails.
#[derive(Debug, Clone)]
pub struct ThumbnailCache {
    directory: PathBuf,
    max_size: u32,
}

impl ThumbnailCache {
    pub fn new(directory: impl Into<PathBuf>, max_size: u32) -> Self {
        Self {
            directory: directory.into(),
            max_size: max_size.max(16),
        }
    }

    pub fn open_default(max_size: u32) -> ThumbnailResult<Self> {
        let base = dirs::cache_dir().ok_or(ThumbnailError::NoCacheDirectory)?;
        Ok(Self::new(
            base.join(branding::SLUG).join("thumbnails"),
            max_size,
        ))
    }

    /// Return the cache path for a media item, without creating anything.
    pub fn path_for(&self, media: &ScannedMedia) -> PathBuf {
        let mut hasher = blake3::Hasher::new();
        // v3: metadata can arrive after the initial fast preview, so include
        // orientation in the key and regenerate oriented thumbnails later.
        hasher.update(b"thumbnail-v3");
        hasher.update(media.path.to_string_lossy().as_bytes());
        hasher.update(&media.size.to_le_bytes());
        hasher.update(&media.modified.unwrap_or(0).to_le_bytes());
        hasher.update(
            &media
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.orientation)
                .unwrap_or(0)
                .to_le_bytes(),
        );
        hasher.update(&self.max_size.to_le_bytes());
        self.directory
            .join(format!("{}.jpg", hasher.finalize().to_hex()))
    }

    /// Return an existing thumbnail or create one.
    ///
    /// Returns `Ok(None)` when no preview can be generated, for example for an
    /// unsupported RAW file or when ffmpeg is unavailable.
    pub fn get_or_create(&self, media: &ScannedMedia) -> ThumbnailResult<Option<PathBuf>> {
        let target = self.path_for(media);
        if target.is_file() {
            return Ok(Some(target));
        }
        fs::create_dir_all(&self.directory)?;

        if media.kind == crate::fileformats::MediaKind::Video {
            return self.video_thumbnail(media, &target);
        }

        let Some(image) = decode_photo(media) else {
            return Ok(None);
        };
        let image = orient(
            image,
            media
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.orientation),
        );
        let temporary = self.directory.join(format!(
            ".{}.{}.tmp",
            target
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("thumbnail"),
            std::process::id()
        ));

        let result = image
            .thumbnail(self.max_size, self.max_size)
            .save_with_format(&temporary, ImageFormat::Jpeg);
        if let Err(error) = result {
            let _ = fs::remove_file(&temporary);
            return Err(ThumbnailError::Image(error));
        }
        if let Err(error) = fs::rename(&temporary, &target) {
            let _ = fs::remove_file(&temporary);
            return Err(ThumbnailError::Io(error));
        }
        Ok(Some(target))
    }

    fn video_thumbnail(
        &self,
        media: &ScannedMedia,
        target: &Path,
    ) -> ThumbnailResult<Option<PathBuf>> {
        let temporary = self.directory.join(format!(
            ".video-{}-{}.tmp.jpg",
            std::process::id(),
            target
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("frame")
        ));
        let filter = format!(
            "scale={}:{}:force_original_aspect_ratio=decrease",
            self.max_size, self.max_size
        );
        let mut child = match Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
            .arg(&media.path)
            .args([
                "-an",
                "-sn",
                "-threads",
                "1",
                "-frames:v",
                "1",
                "-vf",
                &filter,
            ])
            .arg(&temporary)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(_) => {
                let _ = fs::remove_file(&temporary);
                return Ok(None);
            }
        };

        // A damaged or unusually expensive video must not block the whole
        // thumbnail queue. Fall back to the category icon after two seconds.
        let deadline = Instant::now() + Duration::from_secs(2);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
            }
        };

        let success = status.map(|status| status.success()).unwrap_or(false);
        if !success || !temporary.is_file() {
            let _ = fs::remove_file(&temporary);
            return Ok(None);
        }
        if let Err(error) = fs::rename(&temporary, target) {
            let _ = fs::remove_file(&temporary);
            return Err(ThumbnailError::Io(error));
        }
        Ok(Some(target.to_path_buf()))
    }
}

fn decode_photo(media: &ScannedMedia) -> Option<DynamicImage> {
    let extension = media
        .path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if is_raw_extension(&extension) {
        return decode_raw_preview(&media.path);
    }
    image::ImageReader::open(&media.path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()
}

#[cfg(feature = "gexiv2")]
static RAW_PREVIEW_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(feature = "gexiv2")]
fn decode_raw_preview(path: &Path) -> Option<DynamicImage> {
    // GExiv2/Exiv2 are not guaranteed to be safe for concurrent metadata
    // access. Serializing preview extraction keeps the four thumbnail workers
    // from wedging each other; JPEG/video work still runs in parallel.
    let _guard = RAW_PREVIEW_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    static INIT: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    INIT.get_or_init(|| {
        let _ = rexiv2::initialize();
    });
    let metadata = rexiv2::Metadata::new_from_path(path.as_os_str()).ok()?;

    // Avoid `get_thumbnail()`: some GExiv2/RAW combinations return a null
    // pointer with a non-zero size, which trips Rust's slice preconditions.
    // The preview list is the safer and higher-quality RAW path.
    let mut previews = metadata.get_preview_images()?;
    // Previews are ordered by stored size. Pick the smallest usable image;
    // decoding a full-size preview can take many seconds for a RAW file.
    previews.sort_by_key(|preview| preview.get_size());
    for preview in previews {
        if let Ok(data) = preview.get_data() {
            if let Ok(image) = image::load_from_memory(&data) {
                return Some(image);
            }
        }
    }
    None
}

#[cfg(not(feature = "gexiv2"))]
fn decode_raw_preview(_path: &Path) -> Option<DynamicImage> {
    None
}

fn orient(image: DynamicImage, orientation: Option<u16>) -> DynamicImage {
    match orientation {
        Some(2) => image.fliph(),
        Some(3) => image.rotate180(),
        Some(4) => image.flipv(),
        Some(5) => image.rotate90().fliph(),
        Some(6) => image.rotate90(),
        Some(7) => image.rotate270().fliph(),
        Some(8) => image.rotate270(),
        _ => image,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fileformats::MediaKind;
    use image::{Rgb, RgbImage};

    fn media(source: &Path) -> ScannedMedia {
        ScannedMedia {
            path: source.to_path_buf(),
            kind: MediaKind::Photo,
            extension: "png".to_owned(),
            size: std::fs::metadata(source).unwrap().len(),
            modified: None,
            xmp: None,
            metadata: None,
        }
    }

    #[test]
    fn creates_and_reuses_a_thumbnail() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("image.png");
        let mut image = RgbImage::new(200, 100);
        for (x, y, pixel) in image.enumerate_pixels_mut() {
            *pixel = Rgb([(x % 255) as u8, (y % 255) as u8, 120]);
        }
        image.save(&source).unwrap();

        let cache = ThumbnailCache::new(temp.path().join("cache"), 64);
        let thumbnail = cache.get_or_create(&media(&source)).unwrap().unwrap();
        assert!(thumbnail.is_file());

        let decoded = image::open(&thumbnail).unwrap();
        assert!(decoded.width() <= 64);
        assert!(decoded.height() <= 64);

        let reused = cache.get_or_create(&media(&source)).unwrap().unwrap();
        assert_eq!(thumbnail, reused);
    }

    #[test]
    fn applies_exif_orientation() {
        let source = DynamicImage::ImageRgb8(RgbImage::new(20, 10));

        assert_eq!(orient(source.clone(), Some(6)).width(), 10);
        assert_eq!(orient(source.clone(), Some(6)).height(), 20);
        assert_eq!(orient(source.clone(), Some(8)).width(), 10);
        assert_eq!(orient(source.clone(), Some(8)).height(), 20);
        assert_eq!(orient(source.clone(), Some(3)).width(), 20);
        assert_eq!(orient(source.clone(), Some(3)).height(), 10);
        assert_eq!(orient(source, None).width(), 20);
    }

    #[test]
    fn missing_preview_returns_none() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("image.tif");
        fs::write(&source, b"not an image").unwrap();
        let cache = ThumbnailCache::new(temp.path().join("cache"), 64);
        assert!(cache.get_or_create(&media(&source)).unwrap().is_none());
    }
}
