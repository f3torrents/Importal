// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Filename and subfolder name generation.
//!
//! Templates use small `{token}` placeholders. A token can take a format after
//! a colon, for example `{date:%Y-%m-%d}` or `{seq:04}`. Literal braces are
//! written as `{{` and `}}`.
//!
//! This is intentionally a template language rather than a direct port of the
//! Python preference-list format. It is easier to edit, test and extend, while
//! still covering the common import naming rules.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Duration, Local, TimeZone};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fileformats::MediaKind;
use crate::metadata::MediaMetadata;
use crate::scan::ScannedMedia;

/// Whether generated extensions keep their source case or are normalized.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExtensionCase {
    #[default]
    Original,
    Uppercase,
    Lowercase,
}

/// Filename and subfolder naming preferences.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NamingConfig {
    /// Template for the filename stem. The source extension is appended
    /// automatically.
    pub filename_template: String,

    /// Template for the subfolder. Use `/` to create nested folders. An empty
    /// template places files directly in the destination.
    pub subfolder_template: String,

    /// Subfolder template used for video files.
    #[serde(default = "default_video_subfolder_template")]
    pub video_subfolder_template: String,

    /// How to case the original extension.
    pub extension_case: ExtensionCase,

    /// First sequence number.
    pub sequence_start: u64,

    /// Width used by `{seq}` when no explicit width is supplied.
    pub sequence_padding: u8,
}

fn default_video_subfolder_template() -> String {
    "{date:%Y}/{date:%Y%m%d}".to_owned()
}

impl Default for NamingConfig {
    fn default() -> Self {
        Self {
            filename_template: "{name}".to_owned(),
            subfolder_template: "{date:%Y}/{date:%Y%m%d}".to_owned(),
            video_subfolder_template: default_video_subfolder_template(),
            extension_case: ExtensionCase::Original,
            sequence_start: 1,
            sequence_padding: 4,
        }
    }
}

/// Errors produced while rendering a name.
#[derive(Debug, Error)]
pub enum NamingError {
    #[error("unknown template token `{0}`")]
    UnknownToken(String),

    #[error("template token `{token}` requires data that is missing")]
    MissingData { token: String },

    #[error("template token `{token}` has an invalid format: {message}")]
    InvalidFormat { token: String, message: String },

    #[error("invalid template: {0}")]
    InvalidTemplate(String),

    #[error("generated filename is empty")]
    EmptyFilename,

    #[error("generated subfolder is unsafe: {0}")]
    UnsafeSubfolder(String),
}

/// Convenience result type for naming.
pub type NamingResult<T> = std::result::Result<T, NamingError>;

/// Input for rendering a single name.
pub struct NameInput<'a> {
    pub path: &'a Path,
    pub metadata: Option<&'a MediaMetadata>,
    pub modified: Option<u64>,
    pub sequence: u64,
    pub sequence_padding: u8,
    pub now: DateTime<Local>,
}

impl NameInput<'_> {
    fn captured_at(&self) -> Option<DateTime<Local>> {
        if let Some(captured_at) = self.metadata.and_then(|metadata| metadata.captured_at) {
            if let Some(value) = Local.from_local_datetime(&captured_at).single() {
                return Some(value);
            }
            if let Some(value) = Local.from_local_datetime(&captured_at).earliest() {
                return Some(value);
            }
        }
        self.modified
            .and_then(|seconds| Local.timestamp_opt(seconds as i64, 0).single())
    }
}

/// A generated destination name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GeneratedName {
    pub source: PathBuf,
    pub subfolder: PathBuf,
    pub file_name: String,
    pub relative_path: PathBuf,
}

/// Generates filenames and subfolders from a configuration.
pub struct NameGenerator {
    config: NamingConfig,
    next_sequence: u64,
    now: DateTime<Local>,
}

impl NameGenerator {
    pub fn new(config: NamingConfig) -> Self {
        Self {
            next_sequence: config.sequence_start,
            config,
            now: Local::now(),
        }
    }

    pub fn generate(&mut self, media: &ScannedMedia) -> NamingResult<GeneratedName> {
        let input = NameInput {
            path: &media.path,
            metadata: media.metadata.as_ref(),
            modified: media.modified,
            sequence: self.next_sequence,
            sequence_padding: self.config.sequence_padding,
            now: self.now,
        };

        let stem = render_template(&self.config.filename_template, &input)?;
        let stem = sanitize_component(&stem)?.ok_or(NamingError::EmptyFilename)?;
        let source_extension = media
            .path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or(&media.extension);
        let extension = extension_for(source_extension, self.config.extension_case);
        let file_name = append_extension(&stem, &extension);
        let subfolder_template = match media.kind {
            MediaKind::Photo => &self.config.subfolder_template,
            MediaKind::Video => &self.config.video_subfolder_template,
        };
        let subfolder = render_subfolder(subfolder_template, &input)?;
        let relative_path = subfolder.join(&file_name);

        self.next_sequence += 1;

        Ok(GeneratedName {
            source: media.path.clone(),
            subfolder,
            file_name,
            relative_path,
        })
    }
}

fn extension_for(extension: &str, case: ExtensionCase) -> String {
    match case {
        ExtensionCase::Original => extension.to_owned(),
        ExtensionCase::Uppercase => extension.to_uppercase(),
        ExtensionCase::Lowercase => extension.to_lowercase(),
    }
}

fn append_extension(stem: &str, extension: &str) -> String {
    if extension.is_empty() {
        return stem.to_owned();
    }
    let suffix = format!(".{}", extension.to_ascii_lowercase());
    if stem.to_ascii_lowercase().ends_with(&suffix) {
        stem.to_owned()
    } else {
        format!("{stem}.{extension}")
    }
}

fn parse_width(token: &str, format: Option<&str>, default: u8) -> NamingResult<usize> {
    let Some(format) = format else {
        return Ok(default as usize);
    };
    let digits = format.trim_start_matches('0');
    if digits.is_empty() {
        return Ok(0);
    }
    if !digits.chars().all(|character| character.is_ascii_digit()) {
        return Err(NamingError::InvalidFormat {
            token: token.to_owned(),
            message: "expected a numeric width".to_owned(),
        });
    }
    digits.parse().map_err(|_| NamingError::InvalidFormat {
        token: token.to_owned(),
        message: "width is too large".to_owned(),
    })
}

fn resolve_date(token: &str, format: Option<&str>, input: &NameInput<'_>) -> NamingResult<String> {
    let format = format.unwrap_or("%Y%m%d");
    let value = match token {
        "date" => input.captured_at(),
        "today" => Some(input.now),
        "yesterday" => Some(input.now - Duration::days(1)),
        _ => unreachable!(),
    }
    .ok_or_else(|| NamingError::MissingData {
        token: token.to_owned(),
    })?;

    let rendered = value.format(format).to_string();
    if rendered.is_empty() {
        return Err(NamingError::InvalidFormat {
            token: token.to_owned(),
            message: "date format produced an empty string".to_owned(),
        });
    }
    Ok(rendered)
}

fn metadata_value<'a>(token: &str, input: &'a NameInput<'_>) -> NamingResult<&'a MediaMetadata> {
    input.metadata.ok_or_else(|| NamingError::MissingData {
        token: token.to_owned(),
    })
}

fn short_camera_model(make: Option<&str>, model: &str) -> String {
    let model = model.trim();
    if let Some(make) = make.map(str::trim).filter(|make| !make.is_empty()) {
        if model
            .to_ascii_lowercase()
            .starts_with(&make.to_ascii_lowercase())
        {
            let stripped = model[make.len()..].trim_start();
            if !stripped.is_empty() {
                return stripped.to_owned();
            }
        }
    }
    model.to_owned()
}

fn resolve_token(token: &str, input: &NameInput<'_>) -> NamingResult<String> {
    let token = token.trim();
    if token.is_empty() {
        return Err(NamingError::UnknownToken(token.to_owned()));
    }
    let (name, format) = token
        .split_once(':')
        .map_or((token, None), |(name, format)| (name, Some(format)));

    let value = match name {
        "name" => input
            .path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| NamingError::MissingData {
                token: name.to_owned(),
            })?
            .to_owned(),
        "ext" | "extension" => input
            .path
            .extension()
            .and_then(|extension| extension.to_str())
            .ok_or_else(|| NamingError::MissingData {
                token: name.to_owned(),
            })?
            .to_owned(),
        "date" | "today" | "yesterday" => resolve_date(name, format, input)?,
        "month" => resolve_date("date", Some(format.unwrap_or("%B")), input)?,
        "month_short" => resolve_date("date", Some(format.unwrap_or("%b")), input)?,
        "seq" => {
            let width = parse_width(name, format, input.sequence_padding)?;
            format!("{:0width$}", input.sequence, width = width)
        }
        "image_number" => {
            let stem = input
                .path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .ok_or_else(|| NamingError::MissingData {
                    token: name.to_owned(),
                })?;
            let digits: String = stem
                .chars()
                .rev()
                .take_while(|character| character.is_ascii_digit())
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            if digits.is_empty() {
                return Err(NamingError::MissingData {
                    token: name.to_owned(),
                });
            }
            match parse_width(name, format, digits.len() as u8)? {
                0 => digits,
                width => digits[digits.len().saturating_sub(width)..].to_owned(),
            }
        }
        "camera_make" => metadata_value(name, input)?
            .camera_make
            .clone()
            .ok_or_else(|| NamingError::MissingData {
                token: name.to_owned(),
            })?,
        "camera_model" => metadata_value(name, input)?
            .camera_model
            .clone()
            .ok_or_else(|| NamingError::MissingData {
                token: name.to_owned(),
            })?,
        "camera_model_short" => {
            let metadata = metadata_value(name, input)?;
            let model =
                metadata
                    .camera_model
                    .as_deref()
                    .ok_or_else(|| NamingError::MissingData {
                        token: name.to_owned(),
                    })?;
            short_camera_model(metadata.camera_make.as_deref(), model)
        }
        "lens" | "lens_model" => {
            metadata_value(name, input)?
                .lens_model
                .clone()
                .ok_or_else(|| NamingError::MissingData {
                    token: name.to_owned(),
                })?
        }
        "iso" => metadata_value(name, input)?
            .iso
            .map(|value| value.to_string())
            .ok_or_else(|| NamingError::MissingData {
                token: name.to_owned(),
            })?,
        "aperture" => metadata_value(name, input)?
            .aperture
            .map(|value| format!("{value:.1}"))
            .ok_or_else(|| NamingError::MissingData {
                token: name.to_owned(),
            })?,
        "focal_length" => metadata_value(name, input)?
            .focal_length_mm
            .map(|value| format!("{value:.0}"))
            .ok_or_else(|| NamingError::MissingData {
                token: name.to_owned(),
            })?,
        "exposure_time" => {
            let exposure = metadata_value(name, input)?
                .exposure_time_seconds
                .ok_or_else(|| NamingError::MissingData {
                    token: name.to_owned(),
                })?;
            if exposure < 1.0 {
                format!("{:.0}", 1.0 / exposure)
            } else {
                format!("{exposure:.1}s")
            }
        }
        "width" => metadata_value(name, input)?
            .width
            .map(|value| value.to_string())
            .ok_or_else(|| NamingError::MissingData {
                token: name.to_owned(),
            })?,
        "height" => metadata_value(name, input)?
            .height
            .map(|value| value.to_string())
            .ok_or_else(|| NamingError::MissingData {
                token: name.to_owned(),
            })?,
        _ => return Err(NamingError::UnknownToken(name.to_owned())),
    };

    Ok(value)
}

/// Render a template for a single name.
pub fn render_template(template: &str, input: &NameInput<'_>) -> NamingResult<String> {
    let mut output = String::with_capacity(template.len());
    let mut characters = template.char_indices().peekable();

    while let Some((index, character)) = characters.next() {
        match character {
            '{' => {
                if let Some((_, '{')) = characters.peek() {
                    characters.next();
                    output.push('{');
                    continue;
                }
                let start = index + 1;
                let mut end = None;
                for (candidate, character) in characters.by_ref() {
                    if character == '}' {
                        end = Some(candidate);
                        break;
                    }
                }
                let end = end.ok_or_else(|| {
                    NamingError::InvalidTemplate("unclosed `{` placeholder".to_owned())
                })?;
                output.push_str(&resolve_token(&template[start..end], input)?);
            }
            '}' => {
                if let Some((_, '}')) = characters.peek() {
                    characters.next();
                }
                output.push('}');
            }
            _ => output.push(character),
        }
    }

    Ok(output)
}

fn sanitize_component(value: &str) -> NamingResult<Option<String>> {
    let value: String = value
        .chars()
        .filter(|character| {
            !matches!(
                character,
                '\0' | '\n' | '\r' | '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
            )
        })
        .collect();
    let value = value.trim().to_owned();
    if value.is_empty() || value == "." {
        return Ok(None);
    }
    if value == ".." {
        return Err(NamingError::UnsafeSubfolder(value));
    }
    Ok(Some(value))
}

fn render_subfolder(template: &str, input: &NameInput<'_>) -> NamingResult<PathBuf> {
    let rendered = render_template(template, input)?;
    let mut subfolder = PathBuf::new();
    for component in rendered.split('/') {
        if let Some(component) = sanitize_component(component)? {
            if component == ".." {
                return Err(NamingError::UnsafeSubfolder(component));
            }
            subfolder.push(component);
        }
    }
    Ok(subfolder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::MediaMetadata;
    use crate::scan::ScannedMedia;
    use chrono::NaiveDate;

    fn metadata() -> MediaMetadata {
        MediaMetadata {
            captured_at: Some(
                NaiveDate::from_ymd_opt(2026, 9, 12)
                    .unwrap()
                    .and_hms_opt(14, 31, 5)
                    .unwrap(),
            ),
            camera_make: Some("Nikon".to_owned()),
            camera_model: Some("Nikon Z 7".to_owned()),
            lens_model: Some("NIKKOR Z 24-70mm f/2.8 S".to_owned()),
            focal_length_mm: Some(70.0),
            aperture: Some(2.8),
            exposure_time_seconds: Some(0.005),
            iso: Some(400),
            width: Some(8256),
            height: Some(5504),
            ..MediaMetadata::default()
        }
    }

    fn media(path: &str) -> ScannedMedia {
        ScannedMedia {
            path: PathBuf::from(path),
            kind: crate::fileformats::MediaKind::Photo,
            extension: "JPG".to_owned(),
            size: 10,
            modified: None,
            xmp: None,
            metadata: Some(metadata()),
        }
    }

    fn input<'a>(metadata: &'a MediaMetadata) -> NameInput<'a> {
        NameInput {
            path: Path::new("IMG_1000.JPG"),
            metadata: Some(metadata),
            modified: None,
            sequence: 7,
            sequence_padding: 4,
            now: Local
                .with_ymd_and_hms(2026, 9, 12, 18, 0, 0)
                .single()
                .unwrap(),
        }
    }

    #[test]
    fn renders_date_and_name() {
        let metadata = metadata();
        let input = input(&metadata);
        assert_eq!(
            render_template("{date:%Y-%m-%d}_{name}", &input).unwrap(),
            "2026-09-12_IMG_1000"
        );
        assert_eq!(
            render_template("{date:%Y%m%d}_{seq:3}", &input).unwrap(),
            "20260912_007"
        );
    }

    #[test]
    fn renders_metadata_and_exposure_safely() {
        let metadata = metadata();
        let input = input(&metadata);
        assert_eq!(
            render_template(
                "{camera_model_short}_{iso}_f{aperture}_{focal_length}mm_1-{exposure_time}",
                &input
            )
            .unwrap(),
            "Z 7_400_f2.8_70mm_1-200"
        );
    }

    #[test]
    fn renders_month_names() {
        let metadata = metadata();
        let input = input(&metadata);
        assert_eq!(render_template("{month}", &input).unwrap(), "September");
        assert_eq!(render_template("{month_short}", &input).unwrap(), "Sep");
        assert_eq!(
            render_template("{date:%Y}/{month}", &input).unwrap(),
            "2026/September"
        );
    }

    #[test]
    fn uses_separate_video_subfolder_template() {
        let mut video = media("VID_1000.MP4");
        video.kind = MediaKind::Video;
        video.extension = "MP4".to_owned();
        let mut generator = NameGenerator::new(NamingConfig {
            subfolder_template: "photos/{date:%Y}".to_owned(),
            video_subfolder_template: "videos/{date:%Y}/{month}".to_owned(),
            ..NamingConfig::default()
        });
        let generated = generator.generate(&video).unwrap();
        assert_eq!(generated.subfolder, Path::new("videos/2026/September"));
    }

    #[test]
    fn renders_image_number() {
        let metadata = metadata();
        let input = input(&metadata);
        assert_eq!(
            render_template("{image_number}_{image_number:2}", &input).unwrap(),
            "1000_00"
        );
    }

    #[test]
    fn escapes_braces_and_rejects_unknown_tokens() {
        let metadata = metadata();
        let input = input(&metadata);
        assert_eq!(render_template("{{literal}}", &input).unwrap(), "{literal}");
        assert!(matches!(
            render_template("{nope}", &input),
            Err(NamingError::UnknownToken(_))
        ));
    }

    #[test]
    fn generates_relative_paths() {
        let media = media("IMG_1000.JPG");
        let mut generator = NameGenerator::new(NamingConfig {
            filename_template: "{date:%Y%m%d}_{name}".to_owned(),
            subfolder_template: "{date:%Y}/{date:%Y%m%d}".to_owned(),
            ..NamingConfig::default()
        });
        let generated = generator.generate(&media).unwrap();
        assert_eq!(generated.file_name, "20260912_IMG_1000.JPG");
        assert_eq!(generated.subfolder, Path::new("2026/20260912"));
        assert_eq!(
            generated.relative_path,
            Path::new("2026/20260912/20260912_IMG_1000.JPG")
        );
    }

    #[test]
    fn increments_sequence_and_preserves_extension_case() {
        let media = media("IMG_1000.JPG");
        let mut generator = NameGenerator::new(NamingConfig {
            filename_template: "{seq:3}_{name}".to_owned(),
            subfolder_template: String::new(),
            video_subfolder_template: String::new(),
            extension_case: ExtensionCase::Original,
            ..NamingConfig::default()
        });
        let first = generator.generate(&media).unwrap();
        let second = generator.generate(&media).unwrap();
        assert_eq!(first.file_name, "001_IMG_1000.JPG");
        assert_eq!(second.file_name, "002_IMG_1000.JPG");
    }

    #[test]
    fn rejects_unsafe_subfolder() {
        let media = media("IMG_1000.JPG");
        let mut generator = NameGenerator::new(NamingConfig {
            subfolder_template: "../{date:%Y}".to_owned(),
            ..NamingConfig::default()
        });
        assert!(matches!(
            generator.generate(&media),
            Err(NamingError::UnsafeSubfolder(_))
        ));
    }
}
