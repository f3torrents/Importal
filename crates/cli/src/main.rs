// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Command-line interface for Importal.

use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use import_core::branding;
use import_core::config::Config;
use import_core::copy::{CopyOptions, ImportProgress, ImportReport, Importer};
use import_core::fileformats::MediaKind;
use import_core::naming::{GeneratedName, NameGenerator};
use import_core::scan::{scan, ScanOptions, ScanReport};
use import_core::state::StateDb;

#[derive(Debug, Parser)]
#[command(
    name = "importal",
    version,
    about = "Scan photos, videos and XMP sidecars"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Scan a folder or mounted card without changing anything.
    Scan(ScanArgs),
    /// Inspect or create the configuration file.
    Config(ConfigArgs),
    /// Preview generated filenames and subfolders without changing anything.
    Name(NameArgs),
    /// Copy scanned media to the configured destinations.
    Import(ImportArgs),
    /// Show recently imported files.
    History(HistoryArgs),
}

#[derive(Debug, Args)]
struct ScanArgs {
    /// Folder or mounted card to scan.
    #[arg(value_name = "SOURCE")]
    source: PathBuf,

    /// Print the scan report as JSON.
    #[arg(long)]
    json: bool,

    /// Hide JPEG files that have a RAW counterpart.
    #[arg(long)]
    ignore_jpeg_with_raw: bool,

    /// Follow symbolic links.
    #[arg(long)]
    follow_links: bool,

    /// Do not read embedded metadata (faster for a quick file inventory).
    #[arg(long)]
    no_metadata: bool,

    /// Additional directory name to ignore. Can be repeated.
    #[arg(long = "ignore-dir", value_name = "NAME")]
    ignore_dirs: Vec<String>,
}

#[derive(Debug, Args)]
struct NameArgs {
    /// Folder or mounted card to scan.
    #[arg(value_name = "SOURCE")]
    source: PathBuf,

    /// Override the filename template.
    #[arg(long)]
    filename_template: Option<String>,

    /// Override the subfolder template.
    #[arg(long)]
    subfolder_template: Option<String>,

    /// Print the preview as JSON.
    #[arg(long)]
    json: bool,

    /// Hide JPEG files that have a RAW counterpart.
    #[arg(long)]
    ignore_jpeg_with_raw: bool,

    /// Do not read embedded metadata.
    #[arg(long)]
    no_metadata: bool,
}

#[derive(Debug, Args)]
struct ImportArgs {
    /// Folder or mounted card to scan.
    #[arg(value_name = "SOURCE")]
    source: PathBuf,

    /// Photo destination, overriding the configured value.
    #[arg(long)]
    photo_destination: Option<PathBuf>,

    /// Video destination, overriding the configured value.
    #[arg(long)]
    video_destination: Option<PathBuf>,

    /// Backup destination for photos.
    #[arg(long)]
    backup_photo: Option<PathBuf>,

    /// Backup destination for videos.
    #[arg(long)]
    backup_video: Option<PathBuf>,

    /// Show the plan without copying anything.
    #[arg(long)]
    dry_run: bool,

    /// Skip post-copy size verification.
    #[arg(long)]
    no_verify: bool,

    /// Print the result as JSON.
    #[arg(long)]
    json: bool,

    /// Hide JPEG files that have a RAW counterpart.
    #[arg(long)]
    ignore_jpeg_with_raw: bool,

    /// Do not read embedded metadata.
    #[arg(long)]
    no_metadata: bool,

    /// Disable the import history and duplicate detection.
    #[arg(long)]
    no_state: bool,

    /// Import files even when their content was imported before.
    #[arg(long)]
    allow_duplicates: bool,
}

#[derive(Debug, Args)]
struct HistoryArgs {
    /// Maximum number of records to show.
    #[arg(long, default_value_t = 20)]
    limit: u32,

    /// Print history as JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct ConfigArgs {
    #[command(subcommand)]
    command: ConfigCommand,
}

#[derive(Debug, Subcommand)]
enum ConfigCommand {
    /// Print the configuration file path.
    Path,
    /// Print the current configuration.
    Show {
        /// Print as JSON instead of TOML.
        #[arg(long)]
        json: bool,
    },
    /// Create a default configuration file if one does not exist.
    Init,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Scan(args) => scan_command(args),
        Command::Config(args) => config_command(args),
        Command::Name(args) => name_command(args),
        Command::Import(args) => import_command(args),
        Command::History(args) => history_command(args),
    }
}

fn scan_command(args: ScanArgs) -> Result<()> {
    let config = Config::load()?;
    let mut options = ScanOptions::new(args.source).with_config(&config);

    if args.ignore_jpeg_with_raw {
        options.ignore_jpeg_when_raw_exists = true;
    }
    if args.follow_links {
        options.follow_symlinks = true;
    }
    if args.no_metadata {
        options.extract_metadata = false;
    }
    for directory in args.ignore_dirs {
        if !options.ignored_directories.contains(&directory) {
            options.ignored_directories.push(directory);
        }
    }

    let report = scan(&options)?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_report(&report);
    }
    Ok(())
}

fn import_command(args: ImportArgs) -> Result<()> {
    let config = Config::load()?;
    let mut scan_options = ScanOptions::new(args.source).with_config(&config);
    if args.ignore_jpeg_with_raw {
        scan_options.ignore_jpeg_when_raw_exists = true;
    }
    if args.no_metadata {
        scan_options.extract_metadata = false;
    }

    let scan_report = scan(&scan_options)?;
    let options = CopyOptions {
        photo_destination: args
            .photo_destination
            .or_else(|| config.photo_destination.clone()),
        video_destination: args
            .video_destination
            .or_else(|| config.video_destination.clone()),
        photo_backup_destination: args
            .backup_photo
            .or_else(|| config.photo_backup_destination.clone()),
        video_backup_destination: args
            .backup_video
            .or_else(|| config.video_backup_destination.clone()),
        verify: config.verify_copies && !args.no_verify,
        dry_run: args.dry_run,
        conflict_resolution: config.conflict_resolution,
        backup_duplicate_overwrite: config.backup_duplicate_overwrite,
    };

    let mut importer = Importer::new(options, config.naming.clone());
    if !args.no_state {
        importer = importer.with_state(StateDb::open_default()?, args.allow_duplicates);
    }

    let report = if args.json {
        importer.import_all(&scan_report.media)
    } else {
        print_import_header(&scan_report, args.dry_run);
        let report = importer.import_all_with_progress(&scan_report.media, |progress| {
            print_import_progress(&progress, args.dry_run);
        });
        print_import_summary(&report);
        report
    };

    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    }

    if report.error_count() > 0 {
        anyhow::bail!("{} file(s) could not be imported", report.error_count());
    }
    Ok(())
}

fn print_import_header(scan_report: &ScanReport, dry_run: bool) {
    println!(
        "{} {} — import{}",
        branding::PRODUCT_NAME,
        branding::VERSION,
        if dry_run { " (dry run)" } else { "" }
    );
    println!("Source: {}", scan_report.source.display());
    println!();
}

fn print_import_progress(progress: &ImportProgress<'_>, dry_run: bool) {
    match progress {
        ImportProgress::Imported(imported) => {
            if dry_run {
                println!(
                    "plan  {} -> {}",
                    imported.source.display(),
                    imported.destination.display()
                );
            } else {
                let verification = if imported.checksum_verified {
                    " [checksum verified]"
                } else if imported.verified {
                    " [size verified]"
                } else {
                    ""
                };
                println!(
                    "copied {} -> {}{verification}",
                    imported.source.display(),
                    imported.destination.display()
                );
            }
            if let Some(xmp) = &imported.xmp_destination {
                println!("       XMP -> {}", xmp.display());
            }
            if let Some(backup) = &imported.backup {
                println!("       backup -> {}", backup.display());
            }
            if let Some(xmp) = &imported.xmp_backup {
                println!("       backup XMP -> {}", xmp.display());
            }
        }
        ImportProgress::Skipped(skipped) => match &skipped.previous_destination {
            Some(previous) => println!(
                "skipped {} (already imported to {})",
                skipped.source.display(),
                previous.display()
            ),
            None => println!("skipped {} ({})", skipped.source.display(), skipped.reason),
        },
        ImportProgress::Conflict(conflict) => {
            println!(
                "conflict {} ({})",
                conflict.source.display(),
                conflict.reason
            );
        }
        ImportProgress::Failed(error) => {
            eprintln!("error: {}: {}", error.source.display(), error.message);
        }
    }
}

fn print_import_summary(report: &ImportReport) {
    println!();
    println!(
        "{}: {}",
        if report.dry_run {
            "Planned"
        } else {
            "Imported"
        },
        report.imported_count()
    );
    println!("Skipped:  {}", report.skipped_count());
    println!("Conflicts: {}", report.conflict_count());
    println!("Errors:   {}", report.error_count());
}

fn history_command(args: HistoryArgs) -> Result<()> {
    let state = StateDb::open_default()?;
    let records = state.recent(args.limit)?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&records)?);
    } else {
        println!(
            "{} {} — import history ({} records)",
            branding::PRODUCT_NAME,
            branding::VERSION,
            records.len()
        );
        println!();
        for record in &records {
            println!(
                "{}  {} -> {}",
                record.imported_at,
                record.source_path.display(),
                record.destination.display()
            );
        }
    }
    Ok(())
}

fn name_command(args: NameArgs) -> Result<()> {
    let config = Config::load()?;
    let mut options = ScanOptions::new(args.source).with_config(&config);

    if args.ignore_jpeg_with_raw {
        options.ignore_jpeg_when_raw_exists = true;
    }
    if args.no_metadata {
        options.extract_metadata = false;
    }

    let report = scan(&options)?;

    let mut naming = config.naming.clone();
    if let Some(template) = args.filename_template {
        naming.filename_template = template;
    }
    if let Some(template) = args.subfolder_template {
        naming.subfolder_template = template;
    }

    let mut generator = NameGenerator::new(naming.clone());
    let mut generated: Vec<GeneratedName> = Vec::new();
    let mut errors = Vec::new();
    for media in &report.media {
        match generator.generate(media) {
            Ok(name) => generated.push(name),
            Err(error) => errors.push(format!("{}: {error}", media.path.display())),
        }
    }

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "generated": &generated,
                "errors": &errors,
            }))?
        );
    } else {
        println!(
            "{} {} — naming preview",
            branding::PRODUCT_NAME,
            branding::VERSION
        );
        println!("Source: {}", report.source.display());
        println!("Filename: {}", naming.filename_template);
        println!("Subfolder: {}", naming.subfolder_template);
        println!();
        for name in &generated {
            println!(
                "{}
  -> {}",
                name.source.display(),
                name.relative_path.display()
            );
        }
        for error in &errors {
            eprintln!("error: {error}");
        }
    }

    if !errors.is_empty() {
        anyhow::bail!("{} file(s) could not be named", errors.len());
    }
    Ok(())
}

fn print_report(report: &ScanReport) {
    println!(
        "{} {} — {}",
        branding::PRODUCT_NAME,
        branding::VERSION,
        branding::DESCRIPTION
    );
    println!("Source: {}", report.source.display());
    println!();
    println!("Photos:        {}", report.photo_count());
    println!("Videos:        {}", report.video_count());
    println!("XMP sidecars:  {}", report.xmp_count());
    println!("Metadata:      {}", report.metadata_count());
    println!("Ignored JPEGs: {}", report.ignored_jpegs.len());
    println!("Warnings:      {}", report.warnings.len());
    println!();

    for media in &report.media {
        let kind = match media.kind {
            MediaKind::Photo => "photo",
            MediaKind::Video => "video",
        };
        let xmp = media
            .xmp
            .as_ref()
            .map(|sidecar| format!(" + XMP ({:?})", sidecar.style))
            .unwrap_or_default();
        let metadata = media
            .metadata
            .as_ref()
            .map(format_metadata)
            .filter(|value| !value.is_empty())
            .map(|value| format!("  {value}"))
            .unwrap_or_default();
        println!(
            "{kind:5}  {}  [{}]{xmp}{metadata}",
            media.path.display(),
            media.extension
        );
    }

    for warning in &report.warnings {
        eprintln!("warning: {warning}");
    }
}

fn format_metadata(metadata: &import_core::metadata::MediaMetadata) -> String {
    let mut parts = Vec::new();
    if let Some(captured_at) = metadata.captured_at {
        parts.push(captured_at.format("%Y-%m-%d %H:%M").to_string());
    }
    if let Some(model) = metadata.camera_model.as_deref() {
        parts.push(model.to_owned());
    }
    if let Some(lens) = metadata.lens_model.as_deref() {
        parts.push(lens.to_owned());
    }
    if let Some(focal_length) = metadata.focal_length_mm {
        parts.push(format!("{focal_length:.0}mm"));
    }
    if let Some(aperture) = metadata.aperture {
        parts.push(format!("f/{aperture:.1}"));
    }
    if let Some(exposure) = metadata.exposure_time_seconds {
        if exposure >= 1.0 {
            parts.push(format!("{exposure:.1}s"));
        } else {
            parts.push(format!("1/{:.0}s", 1.0 / exposure));
        }
    }
    if let Some(iso) = metadata.iso {
        parts.push(format!("ISO {iso}"));
    }
    parts.join(" · ")
}

fn config_command(args: ConfigArgs) -> Result<()> {
    match args.command {
        ConfigCommand::Path => {
            println!("{}", Config::path()?.display());
        }
        ConfigCommand::Show { json } => {
            let config = Config::load()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&config)?);
            } else {
                println!("{}", toml::to_string_pretty(&config)?);
            }
        }
        ConfigCommand::Init => {
            let (path, created) = Config::init()?;
            if created {
                println!("Created {}", path.display());
            } else {
                println!("Already exists: {}", path.display());
            }
        }
    }
    Ok(())
}
