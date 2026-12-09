// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Embedded metadata extraction.
//!
//! GExiv2/Exiv2 is the fast primary reader. ExifTool is used as a fallback
//! for formats or files that Exiv2 cannot read, and for video metadata.

use std::path::Path;
use std::process::Command;
#[cfg(feature = "gexiv2")]
use std::sync::OnceLock;

use chrono::{DateTime, NaiveDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Where metadata was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MetadataSource {
    Exiv2,
    ExifTool,
}

/// Embedded metadata common to photos and videos.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MediaMetadata {
    pub source: Option<MetadataSource>,
    pub captured_at: Option<NaiveDateTime>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub lens_model: Option<String>,
    pub focal_length_mm: Option<f64>,
    pub aperture: Option<f64>,
    pub exposure_time_seconds: Option<f64>,
    pub iso: Option<u32>,
    pub orientation: Option<u16>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl MediaMetadata {
    /// Whether any useful metadata value was found.
    pub fn has_data(&self) -> bool {
        self.captured_at.is_some()
            || self.camera_make.is_some()
            || self.camera_model.is_some()
            || self.lens_model.is_some()
            || self.focal_length_mm.is_some()
            || self.aperture.is_some()
            || self.exposure_time_seconds.is_some()
            || self.iso.is_some()
            || self.orientation.is_some()
            || self.width.is_some()
            || self.height.is_some()
    }
}

#[cfg(feature = "gexiv2")]
fn ensure_rexiv2() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        // Initialisation is optional in newer GExiv2 versions, but harmless.
        let _ = rexiv2::initialize();
    });
}

/// Parse an EXIF-style date/time into a naive local date/time.
pub fn parse_exif_datetime(value: &str) -> Option<NaiveDateTime> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }

    for format in [
        "%Y:%m:%d %H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y:%m:%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
    ] {
        if let Ok(value) = NaiveDateTime::parse_from_str(value, format) {
            return Some(value);
        }
    }

    for format in [
        "%Y:%m:%d %H:%M:%S%:z",
        "%Y-%m-%dT%H:%M:%S%:z",
        "%Y:%m:%d %H:%M:%S%.f%:z",
    ] {
        if let Ok(value) = DateTime::parse_from_str(value, format) {
            return Some(value.naive_local());
        }
    }

    None
}

#[cfg(feature = "gexiv2")]
fn tag_string(metadata: &rexiv2::Metadata, names: &[&str]) -> Option<String> {
    for name in names {
        if let Ok(value) = metadata.get_tag_string(name) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}

#[cfg(feature = "gexiv2")]
fn tag_positive_i32(metadata: &rexiv2::Metadata, names: &[&str]) -> Option<i32> {
    for name in names {
        let value = metadata.get_tag_numeric(name);
        if value > 0 {
            return Some(value);
        }
    }
    None
}

#[cfg(feature = "gexiv2")]
fn tag_positive_f64(metadata: &rexiv2::Metadata, names: &[&str]) -> Option<f64> {
    for name in names {
        if let Some(value) = metadata.get_tag_rational(name) {
            let denominator = *value.denom();
            if denominator != 0 {
                let value = *value.numer() as f64 / denominator as f64;
                if value > 0.0 {
                    return Some(value);
                }
            }
        }
    }
    None
}

#[cfg(feature = "gexiv2")]
fn read_with_exiv2(path: &Path) -> Option<MediaMetadata> {
    ensure_rexiv2();
    let metadata = rexiv2::Metadata::new_from_path(path.as_os_str()).ok()?;

    let captured_at = tag_string(
        &metadata,
        &[
            "Exif.Photo.DateTimeOriginal",
            "Exif.Image.DateTimeOriginal",
            "Exif.Image.DateTime",
        ],
    )
    .and_then(|value| parse_exif_datetime(&value));

    let camera_make = tag_string(&metadata, &["Exif.Image.Make"]);
    let camera_model = tag_string(&metadata, &["Exif.Image.Model"]);
    let lens_model = tag_string(
        &metadata,
        &[
            "Exif.Photo.LensModel",
            "Exif.Photo.Lens",
            "Exif.Photo.LensID",
        ],
    );
    let focal_length_mm = tag_positive_f64(&metadata, &["Exif.Photo.FocalLength"]);
    let aperture = tag_positive_f64(&metadata, &["Exif.Photo.FNumber"]);
    let exposure_time_seconds = tag_positive_f64(&metadata, &["Exif.Photo.ExposureTime"]);
    let iso = tag_positive_i32(
        &metadata,
        &[
            "Exif.Photo.ISOSpeedRatings",
            "Exif.Photo.PhotographicSensitivity",
        ],
    )
    .and_then(|value| u32::try_from(value).ok());
    let orientation = tag_positive_i32(&metadata, &["Exif.Image.Orientation"])
        .and_then(|value| u16::try_from(value).ok());
    let width = u32::try_from(metadata.get_pixel_width())
        .ok()
        .filter(|v| *v > 0);
    let height = u32::try_from(metadata.get_pixel_height())
        .ok()
        .filter(|v| *v > 0);

    let result = MediaMetadata {
        source: Some(MetadataSource::Exiv2),
        captured_at,
        camera_make,
        camera_model,
        lens_model,
        focal_length_mm,
        aperture,
        exposure_time_seconds,
        iso,
        orientation,
        width,
        height,
    };

    // Files can open successfully but contain no useful tags (for example an
    // MP4). Let the caller try ExifTool.
    result.has_data().then_some(result)
}

fn json_string(map: &Map<String, Value>, names: &[&str]) -> Option<String> {
    for name in names {
        if let Some(value) = map.get(*name) {
            if let Some(value) = value.as_str() {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
    }
    None
}

fn json_f64(map: &Map<String, Value>, names: &[&str]) -> Option<f64> {
    for name in names {
        if let Some(value) = map.get(*name) {
            if let Some(value) = value.as_f64() {
                if value > 0.0 {
                    return Some(value);
                }
            } else if let Some(value) = value.as_str().and_then(|value| value.parse().ok()) {
                return Some(value);
            }
        }
    }
    None
}

fn json_u32(map: &Map<String, Value>, names: &[&str]) -> Option<u32> {
    for name in names {
        if let Some(value) = map.get(*name) {
            if let Some(value) = value.as_u64() {
                if let Ok(value) = u32::try_from(value) {
                    return Some(value);
                }
            } else if let Some(value) = value.as_str().and_then(|value| value.parse().ok()) {
                return Some(value);
            }
        }
    }
    None
}

fn parse_exiftool_values(map: &Map<String, Value>) -> MediaMetadata {
    let captured_at = json_string(map, &["DateTimeOriginal", "CreateDate", "MediaCreateDate"])
        .and_then(|value| parse_exif_datetime(&value));

    MediaMetadata {
        source: Some(MetadataSource::ExifTool),
        captured_at,
        camera_make: json_string(map, &["Make"]),
        camera_model: json_string(map, &["Model"]),
        lens_model: json_string(map, &["LensModel", "Lens", "LensID"]),
        focal_length_mm: json_f64(map, &["FocalLength"]),
        aperture: json_f64(map, &["FNumber", "Aperture"]),
        exposure_time_seconds: json_f64(map, &["ExposureTime"]),
        iso: json_u32(map, &["ISO", "ISOSpeedRatings"]),
        orientation: json_u32(map, &["Orientation"]).and_then(|value| u16::try_from(value).ok()),
        width: json_u32(map, &["ImageWidth", "SourceImageWidth"]),
        height: json_u32(map, &["ImageHeight", "SourceImageHeight"]),
    }
}

fn read_with_exiftool(path: &Path) -> Option<MediaMetadata> {
    let output = Command::new("exiftool")
        .args(["-json", "-n", "-q", "-q"])
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let values: Vec<Value> = serde_json::from_slice(&output.stdout).ok()?;
    let map = values.first()?.as_object()?;
    let metadata = parse_exiftool_values(map);
    metadata.has_data().then_some(metadata)
}

#[cfg(not(feature = "gexiv2"))]
fn read_with_exiv2(_path: &Path) -> Option<MediaMetadata> {
    None
}

/// Read metadata for a photo or video.
///
/// GExiv2 is tried first when the `gexiv2` feature is enabled; ExifTool is
/// always the fallback.
pub fn read_metadata(path: &Path) -> Option<MediaMetadata> {
    read_with_exiv2(path).or_else(|| read_with_exiftool(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_exif_dates() {
        assert_eq!(
            parse_exif_datetime("2026:09:12 14:31:05")
                .unwrap()
                .to_string(),
            "2026-09-12 14:31:05"
        );
        assert_eq!(
            parse_exif_datetime("2026-09-12T14:31:05")
                .unwrap()
                .to_string(),
            "2026-09-12 14:31:05"
        );
        let offset = parse_exif_datetime("2026:09:12 14:31:05+02:00").unwrap();
        assert_eq!(offset.to_string(), "2026-09-12 14:31:05");
        assert!(parse_exif_datetime("not a date").is_none());
    }

    #[test]
    fn parses_exiftool_json() {
        let value = json!({
            "DateTimeOriginal": "2026:09:12 14:31:05",
            "Make": "Nikon",
            "Model": "Z 7",
            "LensModel": "NIKKOR Z 24-70mm f/2.8 S",
            "FocalLength": 70.0,
            "FNumber": 2.8,
            "ExposureTime": 0.005,
            "ISO": 400,
            "Orientation": 1,
            "ImageWidth": 8256,
            "ImageHeight": 5504
        });
        let map = value.as_object().unwrap();
        let metadata = parse_exiftool_values(map);
        assert_eq!(metadata.source, Some(MetadataSource::ExifTool));
        assert_eq!(metadata.camera_make.as_deref(), Some("Nikon"));
        assert_eq!(metadata.camera_model.as_deref(), Some("Z 7"));
        assert_eq!(metadata.focal_length_mm, Some(70.0));
        assert_eq!(metadata.aperture, Some(2.8));
        assert_eq!(metadata.iso, Some(400));
        assert_eq!(metadata.width, Some(8256));
        assert_eq!(metadata.height, Some(5504));
    }
}
