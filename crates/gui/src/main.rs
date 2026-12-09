// SPDX-FileCopyrightText: 2026 Importal contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! GTK4/libadwaita frontend for Importal.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk4 as gtk;
use libadwaita as adw;

use import_core::branding;
use import_core::config::{AccentColor, Config, ConflictResolution, GridDensity};
use import_core::copy::{CopyOptions, ImportProgress, ImportReport, Importer};
use import_core::fileformats::MediaKind;
use import_core::metadata_cache::MetadataCache;
use import_core::naming::ExtensionCase;
use import_core::scan::{scan, ScanOptions, ScanReport, ScannedMedia};
use import_core::state::StateDb;
use import_core::thumbnail::ThumbnailCache;

const CSS: &str = r#"
@define-color accent_color __ACCENT__;
@define-color accent_bg_color __ACCENT__;
@define-color accent_fg_color __ACCENT_FG__;

.app-logo {
    color: __ACCENT__;
}
@define-color window_bg_color #222222;
@define-color window_fg_color #f2f2f2;
@define-color view_bg_color #232323;
@define-color view_fg_color #f2f2f2;
@define-color headerbar_bg_color #1f1f1f;
@define-color headerbar_fg_color #f2f2f2;
@define-color card_bg_color #2a2a2a;
@define-color card_fg_color #f2f2f2;
@define-color popover_bg_color #292929;
@define-color popover_fg_color #f2f2f2;
@define-color dialog_bg_color #1f1f1f;
@define-color dialog_fg_color #f2f2f2;

/* Newer Adwaita stylesheets resolve accents through CSS custom properties. */
window,
popover,
dialog {
    --accent-bg-color: __ACCENT__;
    --accent-fg-color: __ACCENT_FG__;
    --accent-color: __ACCENT__;
}

window, .background {
    background-color: #222222;
    color: #f2f2f2;
}

headerbar {
    background-color: #1f1f1f;
    color: #f2f2f2;
}

.sidebar,
.sidebar > viewport {
    background-color: #1d1d1d;
}

.sidebar {
    border-right: 1px solid #353535;
}

entry, spinbutton, dropdown {
    background-color: #2a2a2a;
    color: #f2f2f2;
}

popover {
    background-color: #2a2a2a;
    color: #f2f2f2;
}

.shortcut-key {
    font-family: monospace;
    font-size: 0.88em;
    background-color: #2a2a2a;
    border-radius: 6px;
    padding: 2px 8px;
    color: @accent_color;
}

.section-title {
    font-size: 0.72em;
    font-weight: 700;
    letter-spacing: 0.08em;
    color: @accent_color;
}

.media-icon {
    background-color: alpha(@accent_bg_color, 0.12);
    border-radius: 10px;
    padding: 8px;
}

.media-icon image {
    color: @accent_color;
}

.media-title {
    font-weight: 600;
}

.media-meta {
    font-size: 0.9em;
    opacity: 0.66;
}

.count-pill {
    background-color: alpha(@accent_bg_color, 0.16);
    color: @accent_color;
    border-radius: 999px;
    padding: 2px 10px;
    font-weight: 700;
}

.xmp-badge {
    background-color: alpha(@accent_bg_color, 0.14);
    color: @accent_color;
    border-radius: 6px;
    padding: 1px 6px;
    font-size: 0.72em;
    font-weight: 700;
}

row.entry:disabled {
    opacity: 0.55;
}

.subfolder-preview .subtitle {
    color: alpha(@window_fg_color, 0.62);
}

.variable-token {
    font-family: monospace;
    font-size: 0.9em;
    color: @accent_color;
    background-color: alpha(@accent_bg_color, 0.14);
    border-radius: 6px;
    padding: 1px 6px;
}

.accent-swatch {
    min-width: 30px;
    min-height: 30px;
    padding: 0;
    border-radius: 999px;
}

.accent-swatch:checked {
    background-color: alpha(@accent_bg_color, 0.16);
    box-shadow: 0 0 0 2px alpha(@accent_bg_color, 0.45);
}

.accent-check {
    color: #ffffff;
    font-weight: 700;
}

.custom-accent {
    min-width: 32px;
    min-height: 32px;
    padding: 2px;
    border-radius: 999px;
}

.custom-accent.custom-accent-active {
    box-shadow: 0 0 0 2px alpha(@accent_color, 0.65);
}

.preferences-window {
    background-color: #222222;
}

button.suggested-action {
    background-image: none;
    background-color: __ACCENT__;
    color: __ACCENT_FG__;
    box-shadow: none;
}

button.suggested-action:hover {
    background-image: none;
    background-color: __ACCENT_HOVER__;
}

button.suggested-action:active {
    background-image: none;
    background-color: __ACCENT_ACTIVE__;
}

button.suggested-action:disabled {
    background-image: none;
    background-color: alpha(__ACCENT__, 0.35);
    color: alpha(__ACCENT_FG__, 0.65);
}

entry:focus {
    border-color: __ACCENT__;
}

.media-card {
    background-color: #2a2a2a;
    border: 1px solid #353535;
    border-radius: 16px;
    padding: 14px;
    transition: background-color 120ms ease;
}

.media-card:hover {
    background-color: #323232;
}

.density-compact {
    padding: 8px;
}

.density-compact .grid-icon {
    padding: 4px;
}

.density-normal {
    padding: 10px;
}

.density-normal .grid-icon {
    padding: 6px;
}

.density-large {
    padding: 12px;
}

.density-large .grid-icon {
    padding: 8px;
}

.media-imported {
    opacity: 0.4;
}

.media-selected {
    background-color: alpha(@accent_bg_color, 0.18);
    border-color: @accent_color;
}

entry, button, dropdown, spinbutton {
    border-radius: 10px;
}

checkbutton check:checked,
checkbutton check:indeterminate,
checkbutton.radio check:checked,
checkbutton.radio check:indeterminate,
radiobutton check:checked,
radiobutton radio:checked {
    background-image: none;
    background-color: __ACCENT__;
    border-color: __ACCENT__;
    color: __ACCENT_FG__;
}

checkbutton.accent-choice check:checked,
checkbutton.accent-choice check:indeterminate,
checkbutton.accent-choice radio:checked,
checkbutton.accent-choice radio:indeterminate {
    background-image: none;
    background-color: __ACCENT__;
    border-color: __ACCENT__;
    color: __ACCENT_FG__;
}

checkbutton.accent-choice check,
checkbutton.accent-choice radio,
checkbutton.radio check,
radiobutton check,
radiobutton radio {
    border-color: alpha(@accent_color, 0.55);
}

.accent-dropdown dropdown > button,
.accent-dropdown dropdown > button:hover,
.accent-dropdown dropdown > button:focus {
    background-image: none;
    background-color: alpha(@accent_bg_color, 0.16);
    color: @accent_color;
    border-color: alpha(@accent_color, 0.5);
}

dropdown > button,
dropdown > button:hover,
dropdown > button:focus {
    background-image: none;
    background-color: alpha(@accent_bg_color, 0.16);
    color: @accent_color;
    border-color: alpha(@accent_color, 0.5);
}

dropdown > popover.menu listview > row:selected,
dropdown > popover.menu listview > row:hover,
popover.menu listview > row:selected,
popover.menu listview > row:hover,
listview > row:selected {
    background-image: none;
    background-color: __ACCENT__;
    color: __ACCENT_FG__;
}

dropdown > popover.menu listview > row:selected label,
dropdown > popover.menu listview > row:selected image,
popover.menu listview > row:selected label,
listview > row:selected label {
    color: __ACCENT_FG__;
}

entry > text > selection,
textview > text > selection {
    background-color: __ACCENT__;
    color: __ACCENT_FG__;
}

progressbar > trough > progress {
    background-image: none;
    background-color: __ACCENT__;
}

switch:checked {
    background-image: none;
    background-color: __ACCENT__;
}

switch:checked > slider {
    background-color: __ACCENT_FG__;
}

scale highlight {
    background-image: none;
    background-color: __ACCENT__;
    border-color: __ACCENT__;
}

scale > trough > slider {
    background-image: none;
    background-color: __ACCENT__;
    border-color: __ACCENT_FG__;
    border-radius: 100%;
    box-shadow: none;
}

scale > trough > slider:hover {
    background-color: __ACCENT_HOVER__;
}

scale > trough > slider:active {
    background-color: __ACCENT_ACTIVE__;
}

progressbar progress {
    background-image: none;
    background-color: __ACCENT__;
}

selection,
text selection,
label selection,
entry selection {
    background-color: __ACCENT__;
    color: __ACCENT_FG__;
}

link {
    color: __ACCENT__;
}

:focus-visible {
    outline-color: __ACCENT__;
}

scrollbar slider,
scrollbar > range > trough > slider {
    background-image: none;
    background-color: alpha(@window_fg_color, 0.35);
    border: none;
}

scrollbar slider:hover,
scrollbar > range > trough > slider:hover {
    background-image: none;
    background-color: alpha(@window_fg_color, 0.5);
}

scrollbar slider:active,
scrollbar > range > trough > slider:active {
    background-image: none;
    background-color: __ACCENT__;
}

.grid-icon {
    background-color: #353535;
    border-radius: 14px;
    padding: 10px;
}
"#;

fn normalize_hex(hex: &str) -> Option<String> {
    let raw = hex.trim().trim_start_matches('#');
    let expanded = match raw.len() {
        3 => raw.chars().flat_map(|ch| [ch, ch]).collect::<String>(),
        6 => raw.to_owned(),
        _ => return None,
    };
    if expanded.chars().all(|ch| ch.is_ascii_hexdigit()) {
        Some(format!("#{}", expanded.to_ascii_lowercase()))
    } else {
        None
    }
}

fn hex_from_rgb(red: f64, green: f64, blue: f64) -> String {
    let channel = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02x}{:02x}{:02x}",
        channel(red),
        channel(green),
        channel(blue)
    )
}

fn rgba_to_hex(rgba: &gtk::gdk::RGBA) -> String {
    hex_from_rgb(rgba.red() as f64, rgba.green() as f64, rgba.blue() as f64)
}

fn mix_channel(value: f64, target: f64, amount: f64) -> f64 {
    (value + (target - value) * amount).clamp(0.0, 1.0)
}

fn accent_palette(accent: AccentColor, custom_hex: &str) -> (String, String, String, String) {
    if accent != AccentColor::Custom {
        let (base, hover, active, foreground) = accent.colors();
        return (
            base.to_owned(),
            hover.to_owned(),
            active.to_owned(),
            foreground.to_owned(),
        );
    }

    let base = normalize_hex(custom_hex).unwrap_or_else(|| "#f28c28".to_owned());
    let (red, green, blue) = hex_rgb(&base);
    let hover = hex_from_rgb(
        mix_channel(red, 1.0, 0.12),
        mix_channel(green, 1.0, 0.12),
        mix_channel(blue, 1.0, 0.12),
    );
    let active = hex_from_rgb(
        mix_channel(red, 0.0, 0.14),
        mix_channel(green, 0.0, 0.14),
        mix_channel(blue, 0.0, 0.14),
    );
    let luminance = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    let foreground = if luminance > 0.6 {
        "#1f1f1f"
    } else {
        "#ffffff"
    };
    (base, hover, active, foreground.to_owned())
}

fn css_for(accent: AccentColor, custom_hex: &str) -> String {
    let (base, hover, active, foreground) = accent_palette(accent, custom_hex);
    CSS.replace("__ACCENT_HOVER__", &hover)
        .replace("__ACCENT_ACTIVE__", &active)
        .replace("__ACCENT_FG__", &foreground)
        .replace("__ACCENT__", &base)
}

/// Horizontal gap between grid cards, mirrored from the FlowBox column spacing.
const GRID_SPACING: f64 = 12.0;
/// Width used to estimate the grid before it has been allocated for the first time.
const GRID_FALLBACK_WIDTH: f64 = 746.0;
/// Upper bound for the number of grid columns on very wide windows.
const MAX_GRID_COLUMNS: u32 = 32;
/// Extra space between preference sections on pages with multiple groups.
const PREFERENCES_SECTION_GAP: i32 = 18;

/// Slider/combo position for a density: 0 = Low (large), 2 = High (compact).
fn density_index(density: GridDensity) -> u32 {
    match density {
        GridDensity::Large => 0,
        GridDensity::Normal => 1,
        GridDensity::Compact => 2,
    }
}

fn density_from_index(index: u32) -> GridDensity {
    match index {
        0 => GridDensity::Large,
        1 => GridDensity::Normal,
        _ => GridDensity::Compact,
    }
}

const SUBFOLDER_STYLES: [(&str, &str); 9] = [
    ("Year / Date (2026/2026-11-26)", "{date:%Y}/{date:%Y-%m-%d}"),
    ("Year / Month / Day", "{date:%Y}/{date:%m}/{date:%d}"),
    ("Date only", "{date:%Y-%m-%d}"),
    ("Year / Month", "{date:%Y}/{date:%m}"),
    ("Year / Month name", "{date:%Y}/{month}"),
    ("Year / Month name / Day", "{date:%Y}/{month}/{date:%d}"),
    ("Date and time", "{date:%Y}/{date:%Y-%m-%d}/{date:%H-%M-%S}"),
    ("Year / Compact date", "{date:%Y}/{date:%Y%m%d}"),
    ("Custom template", ""),
];

fn render_subfolder_sample(template: &str) -> String {
    let now = chrono::Local::now();
    let mut result = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        result.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            result.push_str(&rest[open..]);
            return result;
        };
        let token = &after[..close];
        let value = if let Some(format) = token.strip_prefix("date:") {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                now.format(format).to_string()
            }))
            .unwrap_or_else(|_| format!("{{date:{format}}}"))
        } else {
            match token {
                "name" => "IMG_0001".to_owned(),
                "seq" => "0001".to_owned(),
                "camera_model" => "Camera".to_owned(),
                "month" => now.format("%B").to_string(),
                "month_short" => now.format("%b").to_string(),
                _ => format!("{{{token}}}"),
            }
        };
        result.push_str(&value);
        rest = &after[close + 1..];
    }
    result.push_str(rest);
    result
}

fn refresh_subfolder_editor(
    enabled: &adw::SwitchRow,
    style: &adw::ComboRow,
    custom: &adw::EntryRow,
    preview: &adw::ActionRow,
    destination: &adw::EntryRow,
    sample_name: &str,
    fallback_destination: &str,
) {
    let active = enabled.is_active();
    let index = (style.selected() as usize).min(SUBFOLDER_STYLES.len() - 1);
    let custom_mode = index == SUBFOLDER_STYLES.len() - 1;
    custom.set_sensitive(active && custom_mode);
    let template = if !active {
        String::new()
    } else if custom_mode {
        custom.text().to_string()
    } else {
        SUBFOLDER_STYLES[index].1.to_owned()
    };
    let destination = destination.text();
    let destination = destination.trim().trim_end_matches('/');
    let destination = if destination.is_empty() {
        fallback_destination
    } else {
        destination
    };
    let preview_text = if !active || template.trim().is_empty() {
        format!("{destination}/{sample_name}")
    } else {
        format!(
            "{destination}/{}/{}",
            render_subfolder_sample(&template),
            sample_name
        )
    };
    preview.set_subtitle(&preview_text);
}

fn hex_rgb(hex: &str) -> (f64, f64, f64) {
    let value = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xffffff);
    (
        ((value >> 16) & 0xff) as f64 / 255.0,
        ((value >> 8) & 0xff) as f64 / 255.0,
        (value & 0xff) as f64 / 255.0,
    )
}

#[derive(Clone)]
struct DeviceMount {
    label: String,
    path: PathBuf,
}

#[derive(Clone)]
struct DeviceUi {
    dropdown: gtk::DropDown,
    devices: Rc<RefCell<Vec<DeviceMount>>>,
    scan_button: gtk::Button,
    refresh_button: gtk::Button,
    last_auto_scanned: Rc<RefCell<Option<PathBuf>>>,
}

enum ImportMessage {
    Progress { processed: usize, total: usize },
    Done(std::result::Result<ImportReport, String>),
}

enum ScanMessage {
    /// Fast filesystem-only result, shown immediately.
    Preview(std::result::Result<ScanReport, String>),
    /// Same files with metadata and capture-time ordering.
    Complete(std::result::Result<ScanReport, String>),
}

#[derive(Clone)]
struct PreferenceRows {
    photo_destination: adw::EntryRow,
    video_destination: adw::EntryRow,
    photo_backup: adw::EntryRow,
    video_backup: adw::EntryRow,
    filename_template: adw::EntryRow,
    subfolder_template: adw::EntryRow,
    subfolder_enabled: adw::SwitchRow,
    subfolder_style: adw::ComboRow,
    video_subfolder_template: adw::EntryRow,
    video_subfolder_enabled: adw::SwitchRow,
    video_subfolder_style: adw::ComboRow,
    extension_case: adw::ComboRow,
    accent_color: Rc<Cell<AccentColor>>,
    custom_accent: Rc<RefCell<String>>,
    verify_copies: adw::SwitchRow,
    ignore_paired_jpegs: adw::SwitchRow,
    follow_symlinks: adw::SwitchRow,
    eject_after_import: adw::SwitchRow,
    scan_specific_folders: adw::SwitchRow,
    folders_to_scan: Rc<RefCell<Vec<String>>>,
    ignored_paths: Rc<RefCell<Vec<String>>>,
    conflict_resolution: Rc<Cell<ConflictResolution>>,
    backup_duplicate_overwrite: Rc<Cell<bool>>,
}

#[derive(Clone)]
struct Ui {
    window: adw::ApplicationWindow,
    source: gtk::Entry,
    photo_destination_summary: gtk::Label,
    video_destination_summary: gtk::Label,
    media_list: gtk::ListBox,
    media_grid: gtk::FlowBox,
    grid_scroll: gtk::ScrolledWindow,
    media_stack: gtk::Stack,
    media_scroll: gtk::ScrolledWindow,
    view_toggle: gtk::ToggleButton,
    select_all_button: gtk::Button,
    deselect_button: gtk::Button,
    density_button: gtk::Button,
    count_label: gtk::Label,
    import_button: gtk::Button,
    import_stack: gtk::Stack,
    import_progress: gtk::ProgressBar,
    scan_button: gtk::Button,
    config: Rc<RefCell<Config>>,
    media: Rc<RefCell<Vec<ScannedMedia>>>,
    thumbnails: Option<Arc<ThumbnailCache>>,
    row_icons: Rc<RefCell<Vec<gtk::Image>>>,
    grid_icons: Rc<RefCell<Vec<gtk::Image>>>,
    list_details: Rc<RefCell<Vec<gtk::Label>>>,
    list_checks: Rc<RefCell<Vec<gtk::CheckButton>>>,
    grid_checks: Rc<RefCell<Vec<gtk::CheckButton>>>,
    list_widgets: Rc<RefCell<Vec<gtk::Widget>>>,
    grid_widgets: Rc<RefCell<Vec<gtk::Widget>>>,
    last_selected: Rc<Cell<Option<usize>>>,
    updating_checks: Rc<Cell<bool>>,
    thumbnail_paths: Rc<RefCell<HashMap<usize, PathBuf>>>,
    thumbnail_pending: Rc<RefCell<HashMap<usize, Instant>>>,
    thumbnail_failed: Rc<RefCell<HashSet<usize>>>,
    thumbnail_busy: Rc<Cell<bool>>,
    thumbnail_refresh: Rc<Cell<bool>>,
    thumbnail_active: Rc<Cell<u64>>,
    thumbnail_generation: Rc<Cell<u64>>,
    view_generation: Rc<Cell<u64>>,
    busy: Rc<Cell<bool>>,
    scan_token: Rc<Cell<u64>>,
    list_building: Rc<Cell<bool>>,
    grid_building: Rc<Cell<bool>>,
    grid_build: Rc<Cell<u64>>,
    grid_density: Rc<Cell<GridDensity>>,
    source_monitors: Rc<RefCell<Vec<gio::FileMonitor>>>,
    source_refresh_pending: Rc<Cell<bool>>,
    css_provider: gtk::CssProvider,
    selected: Rc<RefCell<Vec<bool>>>,
    highlighted: Rc<RefCell<Vec<bool>>>,
    imported: Rc<RefCell<Vec<bool>>>,
    devices: DeviceUi,
}

fn main() -> glib::ExitCode {
    // Keep the X11 WM_CLASS and Wayland app_id aligned with the desktop entry.
    glib::set_prgname(Some(branding::APP_ID));
    glib::set_application_name(branding::PRODUCT_NAME);
    // Keep the app's look consistent across KDE, GNOME and AppImage runs.
    std::env::set_var("GTK_THEME", "Adwaita:dark");
    let app = adw::Application::builder()
        .application_id(branding::APP_ID)
        .build();
    app.connect_activate(build_ui);
    app.run()
}

fn install_icon_search_paths() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let theme = gtk::IconTheme::for_display(&display);
    if let Some(appdir) = std::env::var_os("APPDIR") {
        theme.add_search_path(Path::new(&appdir).join("usr/share/icons"));
    }
    // Development builds run from a checkout; installed/AppImage builds use
    // their bundled hicolor/Adwaita theme instead.
    let dev_icons = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/icons");
    if dev_icons.is_dir() {
        theme.add_search_path(&dev_icons);
    }
}

fn app_logo() -> gtk::Image {
    let symbolic = gtk::gdk::Display::default()
        .map(|display| gtk::IconTheme::for_display(&display).has_icon("importal-symbolic"))
        .unwrap_or(false);
    let image = if symbolic {
        let image = gtk::Image::from_icon_name("importal-symbolic");
        image.add_css_class("app-logo");
        image
    } else {
        let loader = gtk::gdk_pixbuf::PixbufLoader::new();
        let pixbuf = loader
            .write(include_bytes!("../../../docs/app-icon.png"))
            .ok()
            .and_then(|_| loader.close().ok())
            .and_then(|_| loader.pixbuf());
        match pixbuf {
            Some(pixbuf) => {
                let texture = gtk::gdk::Texture::for_pixbuf(&pixbuf);
                gtk::Image::from_paintable(Some(&texture))
            }
            None => gtk::Image::from_icon_name("importal"),
        }
    };
    image.set_pixel_size(44);
    image.set_valign(gtk::Align::Center);
    image.set_tooltip_text(Some(&format!(
        "{} {}",
        branding::PRODUCT_NAME,
        branding::VERSION
    )));
    image
}

fn shortcut_info_row(title: &str, keys: &str) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    row.set_margin_top(3);
    row.set_margin_bottom(3);
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    let key = gtk::Label::new(Some(keys));
    key.add_css_class("shortcut-key");
    key.set_halign(gtk::Align::End);
    row.append(&label);
    row.append(&key);
    row
}

fn keyboard_shortcuts_button() -> gtk::MenuButton {
    let popover = gtk::Popover::new();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(14);
    content.set_margin_end(14);
    let heading = gtk::Label::new(Some("Keyboard shortcuts"));
    heading.add_css_class("title-4");
    heading.set_xalign(0.0);
    heading.set_margin_bottom(8);
    content.append(&heading);
    for (title, keys) in [
        ("Select all", "Ctrl+A"),
        ("Deselect", "Ctrl+D"),
        ("Toggle selection", "Space"),
        ("Quit", "Ctrl+Q"),
        ("Preferences", "Ctrl+,"),
        ("Import", "Enter"),
    ] {
        content.append(&shortcut_info_row(title, keys));
    }
    popover.set_child(Some(&content));

    let button = gtk::MenuButton::builder()
        .icon_name("input-keyboard-symbolic")
        .popover(&popover)
        .always_show_arrow(false)
        .build();
    button.add_css_class("flat");
    button.set_tooltip_text(Some("Keyboard shortcuts"));
    button
}

fn build_ui(app: &adw::Application) {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_theme_name(Some("Adwaita:dark"));
        settings.set_gtk_icon_theme_name(Some("Adwaita"));
        settings.set_gtk_application_prefer_dark_theme(true);
        // KDE/XSettings can replace the icon theme with Papirus/Breeze after
        // startup; those themes lack several symbolic names used by the UI.
        // Reassert the bundled Adwaita theme whenever the setting changes.
        let settings_for_icons = settings.clone();
        settings.connect_gtk_icon_theme_name_notify(move |settings| {
            if settings.gtk_icon_theme_name().as_deref() != Some("Adwaita") {
                settings_for_icons.set_gtk_icon_theme_name(Some("Adwaita"));
            }
        });
    }
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    install_icon_search_paths();

    let config = match Config::load() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("Could not load settings: {error}");
            Config::default()
        }
    };
    let css_provider = install_css(config.accent_color, &config.accent_custom_color);
    let config = Rc::new(RefCell::new(config));
    {
        let mut config = config.borrow_mut();
        if config.photo_destination.is_none() {
            config.photo_destination =
                dirs::picture_dir().or_else(|| dirs::home_dir().map(|home| home.join("Pictures")));
        }
        if config.video_destination.is_none() {
            config.video_destination =
                dirs::video_dir().or_else(|| dirs::home_dir().map(|home| home.join("Videos")));
        }
    }

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(branding::PRODUCT_NAME)
        .default_width(1180)
        .default_height(760)
        .build();

    let preferences_button = gtk::Button::from_icon_name("emblem-system-symbolic");
    preferences_button.add_css_class("flat");
    preferences_button.set_tooltip_text(Some("Preferences"));
    let shortcuts_button = keyboard_shortcuts_button();

    let import_button = gtk::Button::new();
    import_button.add_css_class("suggested-action");
    import_button.set_sensitive(false);
    import_button.set_tooltip_text(Some("Scan a source first"));
    let import_label = gtk::Label::new(Some("Import"));
    let import_progress = gtk::ProgressBar::new();
    import_progress.set_show_text(true);
    import_progress.set_size_request(110, -1);
    import_progress.add_css_class("import-progress");
    let import_stack = gtk::Stack::new();
    import_stack.add_named(&import_label, Some("label"));
    import_stack.add_named(&import_progress, Some("progress"));
    import_stack.set_visible_child_name("label");
    import_button.set_child(Some(&import_stack));

    let header = adw::HeaderBar::new();
    let title_box = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    title_box.set_valign(gtk::Align::Center);
    let title_text = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let title = gtk::Label::new(Some(branding::PRODUCT_NAME));
    title.add_css_class("title-3");
    title.set_halign(gtk::Align::Start);
    let subtitle = gtk::Label::new(Some("Photo & video importer"));
    subtitle.add_css_class("dim-label");
    subtitle.add_css_class("caption");
    subtitle.set_halign(gtk::Align::Start);
    title_text.append(&title);
    title_text.append(&subtitle);
    title_box.append(&app_logo());
    title_box.append(&title_text);
    header.set_title_widget(Some(&title_box));
    header.pack_start(&preferences_button);
    header.pack_start(&shortcuts_button);
    header.pack_end(&import_button);

    let source = gtk::Entry::new();
    source.set_placeholder_text(Some("/media/card or /home/you/Pictures"));
    source.set_hexpand(true);
    // Cap the entry's natural width so long device paths cannot keep the
    // sidebar wide. The text still scrolls horizontally when focused.
    source.set_width_chars(16);
    source.set_max_width_chars(24);
    #[cfg(debug_assertions)]
    if let Ok(initial_source) = std::env::var("IMPORTAL_SOURCE") {
        if std::path::Path::new(&initial_source).is_dir() {
            source.set_text(&initial_source);
        }
    }

    source.set_editable(false);
    source.set_tooltip_text(Some("Select a local folder or mounted device below"));
    let photo_destination_summary =
        destination_value_label(config.borrow().photo_destination.as_deref());
    let video_destination_summary =
        destination_value_label(config.borrow().video_destination.as_deref());
    let scan_label = gtk::Label::new(Some("Scan media"));
    scan_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    scan_label.set_max_width_chars(22);
    let scan_button = gtk::Button::new();
    scan_button.set_child(Some(&scan_label));
    scan_button.set_tooltip_text(Some("Scan media"));
    scan_button.add_css_class("suggested-action");

    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 14);
    sidebar.set_vexpand(true);
    sidebar.set_margin_top(18);
    sidebar.set_margin_bottom(18);
    sidebar.set_margin_start(18);
    sidebar.set_margin_end(18);

    sidebar.append(&section_title("SOURCE"));
    let source_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    source_row.append(&source);
    source_row.append(&browse_button(&source, &window, "Choose source folder"));
    sidebar.append(&source_row);
    sidebar.append(&scan_button);

    let separator = gtk::Separator::new(gtk::Orientation::Horizontal);
    separator.set_margin_top(4);
    separator.set_margin_bottom(4);
    sidebar.append(&separator);

    sidebar.append(&section_title("DESTINATIONS"));
    sidebar.append(&destination_summary_row(
        "Photos",
        &photo_destination_summary,
    ));
    sidebar.append(&destination_summary_row(
        "Videos",
        &video_destination_summary,
    ));

    let devices = build_device_section(&sidebar);

    let footer = gtk::Label::new(Some(&format!(
        "{} {}",
        branding::PRODUCT_NAME,
        branding::VERSION
    )));
    footer.add_css_class("dim-label");
    footer.add_css_class("caption");
    footer.set_halign(gtk::Align::Start);
    footer.set_valign(gtk::Align::End);
    footer.set_margin_top(12);
    let footer_spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    footer_spacer.set_vexpand(true);
    sidebar.append(&footer_spacer);
    sidebar.append(&footer);

    let sidebar_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .vexpand(true)
        .child(&sidebar)
        .build();
    sidebar_scroll.add_css_class("sidebar");

    let count_label = gtk::Label::new(Some("0 items"));
    count_label.add_css_class("count-pill");
    // Keep the statistics from forcing the media header wider when the window
    // is narrow; the full text is still available as a tooltip.
    count_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    count_label.set_max_width_chars(40);

    let media_list = gtk::ListBox::new();
    media_list.set_selection_mode(gtk::SelectionMode::None);
    media_list.set_show_separators(true);
    media_list.set_valign(gtk::Align::Start);
    media_list.add_css_class("boxed-list");

    let media_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .vexpand(true)
        .child(&media_list)
        .build();

    let media_grid = gtk::FlowBox::new();
    media_grid.set_selection_mode(gtk::SelectionMode::None);
    media_grid.set_homogeneous(false);
    media_grid.set_column_spacing(GRID_SPACING as u32);
    media_grid.set_row_spacing(12);
    media_grid.set_max_children_per_line(MAX_GRID_COLUMNS);
    media_grid.set_min_children_per_line(1);
    // Let the flow box fill the viewport so full rows reach the right border
    // and reflow naturally when the window is resized.
    media_grid.set_halign(gtk::Align::Fill);
    media_grid.set_hexpand(true);
    media_grid.set_valign(gtk::Align::Start);
    media_grid.set_margin_top(4);
    media_grid.set_margin_bottom(4);

    let grid_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .vexpand(true)
        .child(&media_grid)
        .build();

    let empty = adw::StatusPage::builder()
        .icon_name("folder-pictures-symbolic")
        .title("No media scanned")
        .description("Choose a source folder or mounted card, then scan it.")
        .vexpand(true)
        .build();

    let media_stack = gtk::Stack::new();
    media_stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    media_stack.set_vexpand(true);
    media_stack.add_named(&empty, Some("empty"));
    media_stack.add_named(&media_scroll, Some("list"));
    media_stack.add_named(&grid_scroll, Some("grid"));
    media_stack.set_visible_child_name("empty");

    let view_toggle = gtk::ToggleButton::new();
    view_toggle.set_icon_name("view-list-symbolic");
    view_toggle.add_css_class("flat");
    view_toggle.set_tooltip_text(Some("Switch to list view"));
    view_toggle.set_sensitive(false);

    let select_all_button = gtk::Button::with_label("Select all");
    select_all_button.add_css_class("flat");
    select_all_button.set_tooltip_text(Some("Select all media (Ctrl+A)"));
    select_all_button.set_halign(gtk::Align::Center);
    select_all_button.set_valign(gtk::Align::Center);
    select_all_button.set_sensitive(false);

    let deselect_button = gtk::Button::with_label("Deselect");
    deselect_button.add_css_class("flat");
    deselect_button.set_tooltip_text(Some("Clear selection (Ctrl+D)"));
    deselect_button.set_halign(gtk::Align::Center);
    deselect_button.set_valign(gtk::Align::Center);
    deselect_button.set_sensitive(false);

    let density_button = gtk::Button::from_icon_name("view-app-grid-symbolic");
    density_button.add_css_class("flat");
    density_button.set_tooltip_text(Some("Thumbnail density"));

    let media_heading = gtk::Label::new(Some("Media"));
    media_heading.add_css_class("title-2");
    media_heading.set_halign(gtk::Align::Start);
    media_heading.set_valign(gtk::Align::Center);

    let selection_controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    selection_controls.set_halign(gtk::Align::Center);
    selection_controls.set_valign(gtk::Align::Center);
    selection_controls.append(&select_all_button);
    selection_controls.append(&deselect_button);

    let right_controls = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    right_controls.set_halign(gtk::Align::End);
    right_controls.set_valign(gtk::Align::Center);
    right_controls.set_margin_end(24);
    right_controls.append(&density_button);
    right_controls.append(&view_toggle);
    right_controls.append(&count_label);

    let content_header = gtk::CenterBox::new();
    content_header.set_hexpand(true);
    content_header.set_start_widget(Some(&media_heading));
    content_header.set_center_widget(Some(&selection_controls));
    content_header.set_end_widget(Some(&right_controls));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.set_margin_top(24);
    content.set_margin_bottom(18);
    content.set_margin_start(24);
    content.set_margin_end(0);
    content.set_hexpand(true);
    content.append(&content_header);
    content.append(&media_stack);

    let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
    paned.set_start_child(Some(&sidebar_scroll));
    paned.set_end_child(Some(&content));
    paned.set_position(310);
    paned.set_resize_start_child(false);
    paned.set_shrink_start_child(false);
    paned.set_wide_handle(true);
    paned.set_vexpand(true);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&paned));
    window.set_content(Some(&toolbar));

    let ui = Ui {
        window: window.clone(),
        source,
        photo_destination_summary,
        video_destination_summary,
        media_list,
        media_grid,
        grid_scroll,
        media_stack,
        media_scroll,
        view_toggle,
        select_all_button: select_all_button.clone(),
        deselect_button: deselect_button.clone(),
        density_button: density_button.clone(),
        count_label,
        import_button: import_button.clone(),
        import_stack,
        import_progress,
        scan_button: scan_button.clone(),
        config: config.clone(),
        media: Rc::new(RefCell::new(Vec::new())),
        thumbnails: ThumbnailCache::open_default(320).ok().map(Arc::new),
        row_icons: Rc::new(RefCell::new(Vec::new())),
        grid_icons: Rc::new(RefCell::new(Vec::new())),
        list_details: Rc::new(RefCell::new(Vec::new())),
        list_checks: Rc::new(RefCell::new(Vec::new())),
        grid_checks: Rc::new(RefCell::new(Vec::new())),
        list_widgets: Rc::new(RefCell::new(Vec::new())),
        grid_widgets: Rc::new(RefCell::new(Vec::new())),
        last_selected: Rc::new(Cell::new(None)),
        updating_checks: Rc::new(Cell::new(false)),
        thumbnail_paths: Rc::new(RefCell::new(HashMap::new())),
        thumbnail_pending: Rc::new(RefCell::new(HashMap::new())),
        thumbnail_failed: Rc::new(RefCell::new(HashSet::new())),
        thumbnail_busy: Rc::new(Cell::new(false)),
        thumbnail_refresh: Rc::new(Cell::new(false)),
        thumbnail_active: Rc::new(Cell::new(0)),
        thumbnail_generation: Rc::new(Cell::new(0)),
        view_generation: Rc::new(Cell::new(0)),
        busy: Rc::new(Cell::new(false)),
        scan_token: Rc::new(Cell::new(0)),
        list_building: Rc::new(Cell::new(false)),
        grid_building: Rc::new(Cell::new(false)),
        grid_build: Rc::new(Cell::new(0)),
        grid_density: Rc::new(Cell::new(config.borrow().grid_density)),
        source_monitors: Rc::new(RefCell::new(Vec::new())),
        source_refresh_pending: Rc::new(Cell::new(false)),
        css_provider,
        selected: Rc::new(RefCell::new(Vec::new())),
        highlighted: Rc::new(RefCell::new(Vec::new())),
        imported: Rc::new(RefCell::new(Vec::new())),
        devices,
    };

    let ui_clone = ui.clone();
    scan_button.connect_clicked(move |_| start_scan(ui_clone.clone()));

    let ui_clone = ui.clone();
    import_button.connect_clicked(move |_| start_import(ui_clone.clone()));

    let ui_clone = ui.clone();
    preferences_button.connect_clicked(move |_| open_preferences(ui_clone.clone()));

    let ui_clone = ui.clone();
    ui.select_all_button
        .connect_clicked(move |_| set_all_selected(&ui_clone, true));

    let ui_clone = ui.clone();
    ui.deselect_button
        .connect_clicked(move |_| set_all_selected(&ui_clone, false));

    let ui_clone = ui.clone();
    ui.view_toggle.connect_toggled(move |button| {
        let grid = button.is_active();
        button.set_icon_name(if grid {
            "view-list-symbolic"
        } else {
            "view-grid-symbolic"
        });
        button.set_tooltip_text(Some(if grid {
            "Switch to list view"
        } else {
            "Switch to grid view"
        }));
        ui_clone.density_button.set_visible(grid);
        update_media_view(&ui_clone);
        request_visible_thumbnails(&ui_clone);
    });

    let ui_clone = ui.clone();
    let density_anchor = density_button.clone();
    density_button.connect_clicked(move |_| show_density_popover(&ui_clone, &density_anchor));

    let ui_clone = ui.clone();
    ui.devices
        .scan_button
        .connect_clicked(move |_| scan_selected_device(ui_clone.clone()));
    let ui_clone = ui.clone();
    ui.devices
        .dropdown
        .connect_selected_notify(move |_| select_device(&ui_clone));
    let ui_clone = ui.clone();
    ui.devices
        .refresh_button
        .connect_clicked(move |_| refresh_devices(&ui_clone));

    let ui_clone = ui.clone();
    gio::VolumeMonitor::get().connect_mount_added(move |_, _| refresh_devices(&ui_clone));
    let ui_clone = ui.clone();
    gio::VolumeMonitor::get().connect_mount_removed(move |_, _| refresh_devices(&ui_clone));
    let ui_clone = ui.clone();
    glib::timeout_add_local(Duration::from_secs(1), move || {
        refresh_devices(&ui_clone);
        glib::ControlFlow::Continue
    });

    let ui_clone = ui.clone();
    let last_grid_width = Rc::new(Cell::new(0));
    glib::timeout_add_local(Duration::from_millis(250), move || {
        let width = ui_clone.grid_scroll.width();
        if width != last_grid_width.get() {
            last_grid_width.set(width);
            // The grid reflows itself; request thumbnails for the newly
            // exposed columns/rows after a resize.
            request_visible_thumbnails(&ui_clone);
        }
        glib::ControlFlow::Continue
    });
    let ui_clone = ui.clone();
    ui.grid_scroll
        .vadjustment()
        .connect_value_changed(move |_| request_visible_thumbnails(&ui_clone));
    let ui_clone = ui.clone();
    ui.grid_scroll
        .vadjustment()
        .connect_changed(move |_| request_visible_thumbnails(&ui_clone));
    let ui_clone = ui.clone();
    ui.media_scroll
        .vadjustment()
        .connect_value_changed(move |_| request_visible_thumbnails(&ui_clone));
    let ui_clone = ui.clone();
    ui.media_scroll
        .vadjustment()
        .connect_changed(move |_| request_visible_thumbnails(&ui_clone));
    // Safety net: if a request was dropped while the grid was rebuilding, or
    // a worker got wedged, retry any still-missing visible thumbnails. Failed
    // previews are remembered so unsupported files do not retry forever.
    let ui_retry = ui.clone();
    glib::timeout_add_local(Duration::from_secs(2), move || {
        let now = Instant::now();
        ui_retry
            .thumbnail_pending
            .borrow_mut()
            .retain(|_, started| now.duration_since(*started) < THUMBNAIL_PENDING_TIMEOUT);
        if !ui_retry.thumbnail_busy.get() && !ui_retry.media.borrow().is_empty() {
            request_visible_thumbnails(&ui_retry);
        }
        glib::ControlFlow::Continue
    });
    install_shortcuts(app, &ui);
    refresh_devices(&ui);
    ui.view_toggle.set_active(true);
    window.present();

    #[cfg(debug_assertions)]
    if std::env::var_os("IMPORTAL_GRID").is_some() {
        ui.view_toggle.set_active(true);
    }

    #[cfg(debug_assertions)]
    if std::env::var_os("IMPORTAL_AUTO_SCAN").is_some() {
        let ui = ui.clone();
        glib::timeout_add_local_once(Duration::from_millis(300), move || {
            start_scan(ui);
        });
    }

    #[cfg(debug_assertions)]
    if std::env::var_os("IMPORTAL_OPEN_PREFERENCES").is_some() {
        let ui = ui.clone();
        glib::timeout_add_local_once(Duration::from_millis(500), move || {
            open_preferences(ui);
        });
    }
}

fn set_all_selected(ui: &Ui, value: bool) {
    let count = ui.highlighted.borrow().len();
    for index in 0..count {
        set_highlight(ui, index, value);
    }
    ui.last_selected.set(if value && count > 0 {
        Some(count - 1)
    } else {
        None
    });
}

fn toggle_mark_for_import(ui: &Ui) {
    if ui.busy.get() {
        return;
    }
    let media_len = ui.media.borrow().len();
    if media_len == 0 {
        return;
    }
    let target = ui
        .last_selected
        .get()
        .filter(|index| *index < media_len)
        .or_else(|| {
            ui.highlighted
                .borrow()
                .iter()
                .position(|highlighted| *highlighted)
        })
        .unwrap_or(0);
    let check = ui
        .list_checks
        .borrow()
        .get(target)
        .cloned()
        .or_else(|| ui.grid_checks.borrow().get(target).cloned());
    if let Some(check) = check {
        check.set_active(!check.is_active());
        ui.last_selected.set(Some(target));
    }
}

fn install_shortcuts(app: &adw::Application, ui: &Ui) {
    let select_all = gio::SimpleAction::new("select-all", None);
    let ui_select = ui.clone();
    select_all.connect_activate(move |_, _| set_all_selected(&ui_select, true));
    app.add_action(&select_all);

    let deselect = gio::SimpleAction::new("deselect-all", None);
    let ui_deselect = ui.clone();
    deselect.connect_activate(move |_, _| set_all_selected(&ui_deselect, false));
    app.add_action(&deselect);

    let preferences = gio::SimpleAction::new("preferences", None);
    let ui_preferences = ui.clone();
    preferences.connect_activate(move |_, _| open_preferences(ui_preferences.clone()));
    app.add_action(&preferences);

    let import = gio::SimpleAction::new("import", None);
    let ui_import = ui.clone();
    import.connect_activate(move |_, _| start_import(ui_import.clone()));
    app.add_action(&import);

    let quit = gio::SimpleAction::new("quit", None);
    let app_quit = app.clone();
    quit.connect_activate(move |_, _| app_quit.quit());
    app.add_action(&quit);

    app.set_accels_for_action("app.select-all", &["<Primary>a"]);
    app.set_accels_for_action("app.deselect-all", &["<Primary>d"]);
    app.set_accels_for_action("app.preferences", &["<Primary>comma"]);
    app.set_accels_for_action("app.import", &["Return", "KP_Enter"]);
    app.set_accels_for_action("app.quit", &["<Primary>q"]);

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let ui_keys = ui.clone();
    let app_keys = app.clone();
    keys.connect_key_pressed(move |_, key, _, state| {
        let command = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
        let reserved = state.intersects(
            gtk::gdk::ModifierType::CONTROL_MASK
                | gtk::gdk::ModifierType::ALT_MASK
                | gtk::gdk::ModifierType::SUPER_MASK,
        );
        if key == gtk::gdk::Key::space && !reserved {
            toggle_mark_for_import(&ui_keys);
            return glib::Propagation::Stop;
        }
        if !command {
            return glib::Propagation::Proceed;
        }
        match key {
            gtk::gdk::Key::a => {
                set_all_selected(&ui_keys, true);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::d => {
                set_all_selected(&ui_keys, false);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::i => {
                start_import(ui_keys.clone());
                glib::Propagation::Stop
            }
            gtk::gdk::Key::q => {
                app_keys.quit();
                glib::Propagation::Stop
            }
            gtk::gdk::Key::comma => {
                open_preferences(ui_keys.clone());
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        }
    });
    ui.window.add_controller(keys);

    let shortcuts = gtk::ShortcutController::new();
    shortcuts.set_scope(gtk::ShortcutScope::Global);
    let add_shortcut = |accel: &str, action: Rc<dyn Fn()>| {
        if let Some(trigger) = gtk::ShortcutTrigger::parse_string(accel) {
            let shortcut = gtk::Shortcut::new(
                Some(trigger),
                Some(gtk::CallbackAction::new(move |_, _| {
                    action();
                    glib::Propagation::Stop
                })),
            );
            shortcuts.add_shortcut(shortcut);
        }
    };
    let ui_shortcut = ui.clone();
    add_shortcut(
        "<Primary>a",
        Rc::new(move || set_all_selected(&ui_shortcut, true)),
    );
    let ui_shortcut = ui.clone();
    add_shortcut(
        "<Primary>d",
        Rc::new(move || set_all_selected(&ui_shortcut, false)),
    );
    let ui_shortcut = ui.clone();
    add_shortcut(
        "<Primary>comma",
        Rc::new(move || open_preferences(ui_shortcut.clone())),
    );
    let ui_shortcut = ui.clone();
    add_shortcut("Return", Rc::new(move || start_import(ui_shortcut.clone())));
    let ui_shortcut = ui.clone();
    add_shortcut(
        "KP_Enter",
        Rc::new(move || start_import(ui_shortcut.clone())),
    );
    let app_shortcut = app.clone();
    add_shortcut("<Primary>q", Rc::new(move || app_shortcut.quit()));
    ui.window.add_controller(shortcuts);
}

fn install_css(accent: AccentColor, custom_hex: &str) -> gtk::CssProvider {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css_for(accent, custom_hex));
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    provider
}

fn section_title(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("section-title");
    label.set_halign(gtk::Align::Start);
    label
}

fn destination_value_label(path: Option<&Path>) -> gtk::Label {
    let label = gtk::Label::new(Some(
        path.map(|path| path.to_string_lossy().to_string())
            .as_deref()
            .unwrap_or("Not set"),
    ));
    label.add_css_class("caption");
    label.add_css_class("dim-label");
    label.set_halign(gtk::Align::Start);
    label.set_hexpand(true);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label.set_tooltip_text(
        path.map(|path| path.to_string_lossy().to_string())
            .as_deref(),
    );
    label
}

fn destination_summary_row(name: &str, value: &gtk::Label) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let name = gtk::Label::new(Some(name));
    name.add_css_class("caption");
    name.add_css_class("dim-label");
    name.set_width_chars(6);
    name.set_halign(gtk::Align::Start);
    row.append(&name);
    row.append(value);
    row
}

fn refresh_destination_summary(ui: &Ui) {
    let config = ui.config.borrow();
    let photo = config.photo_destination.as_deref();
    let video = config.video_destination.as_deref();
    ui.photo_destination_summary.set_text(
        photo
            .map(|path| path.to_string_lossy().to_string())
            .as_deref()
            .unwrap_or("Not set"),
    );
    ui.photo_destination_summary.set_tooltip_text(
        photo
            .map(|path| path.to_string_lossy().to_string())
            .as_deref(),
    );
    ui.video_destination_summary.set_text(
        video
            .map(|path| path.to_string_lossy().to_string())
            .as_deref()
            .unwrap_or("Not set"),
    );
    ui.video_destination_summary.set_tooltip_text(
        video
            .map(|path| path.to_string_lossy().to_string())
            .as_deref(),
    );
}

fn find_text_widget(widget: &gtk::Widget) -> Option<gtk::Text> {
    let mut current = widget.first_child();
    while let Some(child) = current {
        if let Some(text) = child.downcast_ref::<gtk::Text>() {
            return Some(text.clone());
        }
        if let Some(text) = find_text_widget(&child) {
            return Some(text);
        }
        current = child.next_sibling();
    }
    None
}

fn clear_text_selection(widget: &gtk::Widget) {
    if let Some(text) = widget.downcast_ref::<gtk::Text>() {
        text.select_region(0, 0);
    }
}

fn preference_browse_button(
    entry: &adw::EntryRow,
    parent: &impl IsA<gtk::Window>,
    title: &str,
) -> gtk::Button {
    let button = gtk::Button::from_icon_name("folder-open-symbolic");
    button.add_css_class("flat");
    button.set_tooltip_text(Some(title));
    let entry = entry.clone();
    let parent = parent.clone();
    let title = title.to_owned();
    button.connect_clicked(move |_| {
        let dialog = gtk::FileDialog::builder().title(&title).modal(true).build();
        let entry = entry.clone();
        dialog.select_folder(Some(&parent), None::<&gio::Cancellable>, move |result| {
            if let Ok(file) = result {
                if let Some(path) = file.path() {
                    entry.set_text(&path.to_string_lossy());
                }
            }
        });
    });
    button
}

fn browse_button(entry: &gtk::Entry, window: &adw::ApplicationWindow, title: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name("folder-open-symbolic");
    button.add_css_class("flat");
    button.set_tooltip_text(Some(title));

    let entry = entry.clone();
    let window = window.clone();
    let title = title.to_owned();
    button.connect_clicked(move |_| {
        let dialog = gtk::FileDialog::builder().title(&title).modal(true).build();
        let entry = entry.clone();
        dialog.select_folder(Some(&window), None::<&gio::Cancellable>, move |result| {
            if let Ok(file) = result {
                if let Some(path) = file.path() {
                    entry.set_text(&path.to_string_lossy());
                }
            }
        });
    });
    button
}

fn dropdown_label_factory(max_chars: i32) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, object| {
        let Some(item) = object.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let label = gtk::Label::new(None);
        label.set_halign(gtk::Align::Start);
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_max_width_chars(max_chars);
        label.set_single_line_mode(true);
        item.set_child(Some(&label));
    });
    factory.connect_bind(|_, object| {
        let Some(item) = object.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let Some(label) = item.child().and_downcast::<gtk::Label>() else {
            return;
        };
        let text = item
            .item()
            .and_downcast::<gtk::StringObject>()
            .map(|value| value.string().to_string())
            .unwrap_or_default();
        label.set_text(&text);
        label.set_tooltip_text(if text.is_empty() { None } else { Some(&text) });
    });
    factory
}

fn build_device_section(sidebar: &gtk::Box) -> DeviceUi {
    sidebar.append(&section_title("DEVICES"));
    let dropdown = gtk::DropDown::from_strings(&["No removable media"]);
    dropdown.set_sensitive(false);
    // Compact the selected label while keeping the full text in tooltips.
    let button_factory = dropdown_label_factory(24);
    let list_factory = dropdown_label_factory(48);
    dropdown.set_factory(Some(&button_factory));
    dropdown.set_list_factory(Some(&list_factory));
    let refresh_button = gtk::Button::from_icon_name("view-refresh-symbolic");
    refresh_button.add_css_class("flat");
    refresh_button.set_tooltip_text(Some("Refresh devices"));
    let scan_button = gtk::Button::from_icon_name("system-search-symbolic");
    scan_button.add_css_class("flat");
    scan_button.set_tooltip_text(Some("Scan selected device"));
    scan_button.set_sensitive(false);
    let dropdown_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    dropdown.set_hexpand(true);
    dropdown_row.append(&dropdown);
    dropdown_row.append(&refresh_button);
    dropdown_row.append(&scan_button);
    sidebar.append(&dropdown_row);

    DeviceUi {
        dropdown,
        devices: Rc::new(RefCell::new(Vec::new())),
        scan_button,
        refresh_button,
        last_auto_scanned: Rc::new(RefCell::new(None)),
    }
}

fn refresh_devices(ui: &Ui) {
    let previous_path = selected_device(ui).map(|device| device.path);
    let mut devices = Vec::new();
    let mut seen = HashSet::new();
    for mount in gio::VolumeMonitor::get().mounts() {
        let Some(path) = mount.root().path() else {
            continue;
        };
        let removable_drive = mount
            .drive()
            .map(|drive| drive.is_removable())
            .unwrap_or(false);
        let removable_path = path.starts_with("/run/media") || path.starts_with("/Volumes");
        if !removable_drive && !removable_path && !mount.can_eject() {
            continue;
        }
        if path == Path::new("/") || !seen.insert(path.clone()) {
            continue;
        }
        devices.push(DeviceMount {
            label: format!("{} — {}", mount.name(), path.display()),
            path,
        });
    }
    devices.sort_by(|left, right| left.label.cmp(&right.label));

    let labels: Vec<&str> = devices.iter().map(|device| device.label.as_str()).collect();
    let model = if labels.is_empty() {
        gtk::StringList::new(&["No removable media"])
    } else {
        gtk::StringList::new(&labels)
    };
    let selected_index = previous_path
        .as_ref()
        .and_then(|path| devices.iter().position(|device| &device.path == path))
        .unwrap_or(0);
    ui.devices.dropdown.set_model(Some(&model));
    ui.devices.dropdown.set_sensitive(!devices.is_empty());
    ui.devices.scan_button.set_sensitive(!devices.is_empty());
    if devices.is_empty() {
        ui.devices
            .dropdown
            .set_tooltip_text(Some("No removable media"));
        ui.devices.last_auto_scanned.replace(None);
    } else {
        ui.devices
            .dropdown
            .set_tooltip_text(Some(&devices[selected_index].label));
    }
    let new_device = devices.get(selected_index).cloned();
    if !devices.is_empty() {
        ui.devices.dropdown.set_selected(selected_index as u32);
        if ui.source.text().trim().is_empty() {
            ui.source
                .set_text(&devices[selected_index].path.to_string_lossy());
            ui.source.set_position(0);
            ui.source
                .set_tooltip_text(Some(&devices[selected_index].path.to_string_lossy()));
        }
    }
    ui.devices.devices.replace(devices);

    #[cfg(debug_assertions)]
    let debug_source = std::env::var_os("IMPORTAL_SOURCE").is_some();
    #[cfg(not(debug_assertions))]
    let debug_source = false;
    if !debug_source {
        if let Some(device) = new_device {
            let already_scanned = ui
                .devices
                .last_auto_scanned
                .borrow()
                .as_ref()
                .map(|path| path == &device.path)
                .unwrap_or(false);
            if !already_scanned && !ui.busy.get() {
                ui.devices
                    .last_auto_scanned
                    .replace(Some(device.path.clone()));
                ui.source.set_text(&device.path.to_string_lossy());
                ui.source.set_position(0);
                ui.source
                    .set_tooltip_text(Some(&device.path.to_string_lossy()));
                let ui = ui.clone();
                glib::timeout_add_local_once(Duration::from_millis(250), move || {
                    if !ui.busy.get() {
                        start_scan(ui);
                    }
                });
            }
        }
    }
}

fn selected_device(ui: &Ui) -> Option<DeviceMount> {
    let index = ui.devices.dropdown.selected() as usize;
    ui.devices.devices.borrow().get(index).cloned()
}

fn select_device(ui: &Ui) {
    if let Some(device) = selected_device(ui) {
        ui.source.set_text(&device.path.to_string_lossy());
        ui.source.set_position(0);
        ui.source
            .set_tooltip_text(Some(&device.path.to_string_lossy()));
        ui.devices.dropdown.set_tooltip_text(Some(&device.label));
    }
}

fn scan_selected_device(ui: Ui) {
    if let Some(device) = selected_device(&ui) {
        ui.source.set_text(&device.path.to_string_lossy());
        start_scan(ui);
    }
}

fn start_scan(ui: Ui) {
    let source = ui.source.text().trim().to_owned();
    if source.is_empty() {
        eprintln!("Choose a source folder first.");
        return;
    }
    let source = PathBuf::from(source);
    if !source.is_dir() {
        eprintln!("The source folder is not available.");
        return;
    }
    let mut options = ScanOptions::new(source).with_config(&ui.config.borrow());
    options.metadata_cache = MetadataCache::open_default().map(Arc::new);
    // Metadata extraction is expensive on cold cards. Scan filenames first,
    // display them immediately, then read metadata and apply capture ordering.
    let mut preview_options = options.clone();
    preview_options.extract_metadata = false;
    options.extract_metadata = true;
    let token = ui.scan_token.get().wrapping_add(1);
    ui.scan_token.set(token);

    set_busy(&ui, true);

    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let preview = match scan(&preview_options) {
            Ok(report) => report,
            Err(error) => {
                let _ = sender.send(ScanMessage::Preview(Err(error.to_string())));
                return;
            }
        };
        if sender.send(ScanMessage::Preview(Ok(preview))).is_err() {
            return;
        }
        let complete = scan(&options).map_err(|error| error.to_string());
        let _ = sender.send(ScanMessage::Complete(complete));
    });

    poll_scan(ui, receiver, token);
}

fn poll_scan(ui: Ui, receiver: Receiver<ScanMessage>, token: u64) {
    glib::timeout_add_local(Duration::from_millis(120), move || {
        if ui.scan_token.get() != token {
            return glib::ControlFlow::Break;
        }

        // Drain everything queued in this tick. With a warm metadata cache the
        // full result may already be available; applying only that result
        // avoids a pointless rebuild of the preview view.
        let mut preview = None;
        let mut complete = None;
        loop {
            match receiver.try_recv() {
                Ok(ScanMessage::Preview(result)) => preview = Some(result),
                Ok(ScanMessage::Complete(result)) => {
                    complete = Some(result);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }

        if let Some(result) = complete {
            match result {
                Ok(report) => {
                    apply_scan(&ui, report);
                }
                Err(error) => eprintln!("Metadata scan failed: {error}"),
            }
            set_busy(&ui, false);
            return glib::ControlFlow::Break;
        }

        if let Some(result) = preview {
            match result {
                Ok(report) => {
                    apply_scan(&ui, report);
                }
                Err(error) => {
                    set_busy(&ui, false);
                    eprintln!("Scan failed: {error}");
                    return glib::ControlFlow::Break;
                }
            }
            return glib::ControlFlow::Continue;
        }

        glib::ControlFlow::Continue
    });
}

fn media_timestamp(media: &ScannedMedia) -> i64 {
    media
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.captured_at)
        .map(|captured| captured.and_utc().timestamp())
        .or_else(|| media.modified.map(|seconds| seconds as i64))
        .unwrap_or(0)
}

fn media_group_key(media: &ScannedMedia) -> Option<(PathBuf, String)> {
    let parent = media.path.parent()?.to_path_buf();
    let stem = media.path.file_stem()?.to_str()?.to_ascii_lowercase();
    Some((parent, stem))
}

fn apply_scan(ui: &Ui, mut report: ScanReport) {
    ui.grid_build.set(ui.grid_build.get().wrapping_add(1));
    ui.view_generation
        .set(ui.view_generation.get().wrapping_add(1));
    ui.list_building.set(false);
    ui.grid_building.set(false);
    ui.thumbnail_generation
        .set(ui.thumbnail_generation.get().wrapping_add(1));
    let previous_state: Option<HashMap<PathBuf, (bool, bool, bool)>> = {
        let media = ui.media.borrow();
        if media.is_empty() {
            None
        } else {
            let selected = ui.selected.borrow();
            let highlighted = ui.highlighted.borrow();
            let imported = ui.imported.borrow();
            Some(
                media
                    .iter()
                    .enumerate()
                    .map(|(index, item)| {
                        (
                            item.path.clone(),
                            (
                                selected.get(index).copied().unwrap_or(true),
                                highlighted.get(index).copied().unwrap_or(false),
                                imported.get(index).copied().unwrap_or(false),
                            ),
                        )
                    })
                    .collect(),
            )
        }
    };
    let previous_last_path = ui
        .last_selected
        .get()
        .and_then(|index| ui.media.borrow().get(index).map(|item| item.path.clone()));
    // Group a RAW and its paired JPEG under one timestamp so they remain
    // adjacent even if the filesystem modification times differ.
    let mut group_times: HashMap<(PathBuf, String), i64> = HashMap::new();
    for media in &report.media {
        if let Some(key) = media_group_key(media) {
            let timestamp = media_timestamp(media);
            group_times
                .entry(key)
                .and_modify(|current| *current = (*current).max(timestamp))
                .or_insert(timestamp);
        }
    }
    report.media.sort_by(|left, right| {
        let left_key = media_group_key(left);
        let right_key = media_group_key(right);
        let left_time = left_key
            .as_ref()
            .and_then(|key| group_times.get(key).copied())
            .unwrap_or_else(|| media_timestamp(left));
        let right_time = right_key
            .as_ref()
            .and_then(|key| group_times.get(key).copied())
            .unwrap_or_else(|| media_timestamp(right));
        right_time
            .cmp(&left_time)
            .then_with(|| right_key.cmp(&left_key))
            .then_with(|| right.path.cmp(&left.path))
    });
    ui.media_list.remove_all();
    ui.media_grid.remove_all();
    ui.row_icons.borrow_mut().clear();
    ui.grid_icons.borrow_mut().clear();
    ui.list_details.borrow_mut().clear();
    ui.list_checks.borrow_mut().clear();
    ui.grid_checks.borrow_mut().clear();
    ui.list_widgets.borrow_mut().clear();
    ui.grid_widgets.borrow_mut().clear();
    ui.thumbnail_paths.borrow_mut().clear();
    ui.thumbnail_pending.borrow_mut().clear();
    ui.thumbnail_failed.borrow_mut().clear();
    ui.last_selected.set(None);
    let count = report.media.len();
    let marked = StateDb::open_default()
        .and_then(|state| state.marked_imports())
        .unwrap_or_default();
    let mut imported_flags = vec![false; count];
    for (index, item) in report.media.iter().enumerate() {
        if marked.get(&item.path).copied() == Some(item.size) {
            imported_flags[index] = true;
        }
    }
    let mut selected_flags = vec![true; count];
    let mut highlighted_flags = vec![false; count];
    if let Some(previous) = &previous_state {
        for (index, item) in report.media.iter().enumerate() {
            if let Some((selected, highlighted, imported)) = previous.get(&item.path) {
                selected_flags[index] = *selected;
                highlighted_flags[index] = *highlighted;
                imported_flags[index] |= *imported;
            }
        }
    }
    ui.selected.replace(selected_flags);
    ui.highlighted.replace(highlighted_flags);
    ui.imported.replace(imported_flags);

    ui.media.replace(report.media);
    ui.last_selected.set(
        previous_last_path
            .and_then(|path| ui.media.borrow().iter().position(|item| item.path == path)),
    );
    install_source_monitors(ui);
    update_count_label(ui);

    let has_media = !ui.media.borrow().is_empty();
    ui.view_toggle.set_sensitive(has_media);
    ui.select_all_button.set_sensitive(has_media);
    ui.deselect_button.set_sensitive(has_media);
    update_media_view(ui);
    start_thumbnails(ui.clone());
    update_import_sensitivity(ui);
    ui.import_button.set_tooltip_text(if has_media {
        None
    } else {
        Some("Scan a source first")
    });

    #[cfg(debug_assertions)]
    if std::env::var_os("IMPORTAL_AUTO_IMPORT").is_some() {
        let ui = ui.clone();
        glib::timeout_add_local_once(Duration::from_millis(300), move || {
            start_import(ui);
        });
    }
}

fn install_source_monitors(ui: &Ui) {
    ui.source_monitors.borrow_mut().clear();
    let directories: HashSet<PathBuf> = ui
        .media
        .borrow()
        .iter()
        .filter_map(|media| media.path.parent().map(Path::to_path_buf))
        .collect();
    for directory in directories {
        let file = gio::File::for_path(&directory);
        let Ok(monitor) = file.monitor_directory(
            gio::FileMonitorFlags::WATCH_MOVES,
            None::<&gio::Cancellable>,
        ) else {
            continue;
        };
        let ui_monitor = ui.clone();
        monitor.connect_changed(move |_, _, _, event| {
            if !matches!(
                event,
                gio::FileMonitorEvent::Deleted
                    | gio::FileMonitorEvent::Created
                    | gio::FileMonitorEvent::MovedIn
                    | gio::FileMonitorEvent::MovedOut
                    | gio::FileMonitorEvent::Renamed
            ) {
                return;
            }
            if ui_monitor.source_refresh_pending.replace(true) {
                return;
            }
            let ui_timeout = ui_monitor.clone();
            glib::timeout_add_local_once(Duration::from_millis(700), move || {
                ui_timeout.source_refresh_pending.set(false);
                if ui_timeout.busy.get() {
                    return;
                }
                let source = ui_timeout.source.text().trim().to_owned();
                if !source.is_empty() && Path::new(&source).is_dir() {
                    start_scan(ui_timeout.clone());
                }
            });
        });
        ui.source_monitors.borrow_mut().push(monitor);
    }
}

fn append_path_row(list: &gtk::ListBox, store: &Rc<RefCell<Vec<String>>>, value: &str) {
    let row = adw::ActionRow::builder().title(value).build();
    row.set_activatable(false);
    let remove = gtk::Button::from_icon_name("user-trash-symbolic");
    remove.set_tooltip_text(Some("Remove"));
    remove.set_valign(gtk::Align::Center);
    remove.add_css_class("flat");
    row.add_suffix(&remove);

    let list_remove = list.clone();
    let store_remove = store.clone();
    let value_remove = value.to_owned();
    let row_remove = row.clone();
    remove.connect_clicked(move |_| {
        store_remove
            .borrow_mut()
            .retain(|item| item != &value_remove);
        list_remove.remove(&row_remove);
    });

    list.append(&row);
}

fn prompt_path_value(
    parent: &gtk::Window,
    list: &gtk::ListBox,
    store: &Rc<RefCell<Vec<String>>>,
    title: &str,
    placeholder: &str,
) {
    let window = gtk::Window::builder()
        .title(title)
        .transient_for(parent)
        .modal(true)
        .resizable(false)
        .default_width(380)
        .build();

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    content.append(&label);

    let entry = gtk::Entry::builder()
        .placeholder_text(placeholder)
        .hexpand(true)
        .build();
    content.append(&entry);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.set_margin_top(6);
    let cancel = gtk::Button::with_label("Cancel");
    let add = gtk::Button::with_label("Add");
    add.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&add);
    content.append(&buttons);
    window.set_child(Some(&content));
    window.set_default_widget(Some(&add));

    let window_cancel = window.clone();
    cancel.connect_clicked(move |_| window_cancel.close());

    let list_add = list.clone();
    let store_add = store.clone();
    let entry_add = entry.clone();
    let window_add = window.clone();
    add.connect_clicked(move |_| {
        let value = entry_add.text().trim().to_owned();
        let duplicate = value.is_empty()
            || store_add
                .borrow()
                .iter()
                .any(|item| item.eq_ignore_ascii_case(&value));
        if duplicate {
            entry_add.grab_focus();
            return;
        }
        store_add.borrow_mut().push(value.clone());
        append_path_row(&list_add, &store_add, &value);
        window_add.close();
    });

    let add_activate = add.clone();
    entry.connect_activate(move |_| add_activate.emit_clicked());

    let window_key = window.clone();
    let add_key = add.clone();
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::Escape {
            window_key.close();
            glib::Propagation::Stop
        } else if matches!(key, gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter) {
            add_key.emit_clicked();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);

    window.present();
    entry.grab_focus();
}

fn build_path_list(
    group: &adw::PreferencesGroup,
    parent: &gtk::Window,
    values: &[String],
    add_title: &str,
    placeholder: &str,
) -> (gtk::ListBox, Rc<RefCell<Vec<String>>>) {
    let store = Rc::new(RefCell::new(values.to_vec()));
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    for value in values {
        append_path_row(&list, &store, value);
    }

    let add = gtk::Button::with_label("+");
    add.set_tooltip_text(Some(add_title));
    add.set_halign(gtk::Align::Start);
    add.set_margin_top(4);
    add.add_css_class("pill");
    add.add_css_class("suggested-action");

    let list_add = list.clone();
    let store_add = store.clone();
    let parent_add = parent.clone();
    let add_title_owned = add_title.to_owned();
    let placeholder_owned = placeholder.to_owned();
    add.connect_clicked(move |_| {
        prompt_path_value(
            &parent_add,
            &list_add,
            &store_add,
            &add_title_owned,
            &placeholder_owned,
        );
    });

    let container = gtk::Box::new(gtk::Orientation::Vertical, 6);
    container.append(&list);
    container.append(&add);
    group.add(&container);

    (list, store)
}

fn move_hints_to_tooltips(widget: &gtk::Widget) {
    if let Some(group) = widget.downcast_ref::<adw::PreferencesGroup>() {
        if let Some(description) = group.description() {
            group.set_tooltip_text(Some(&description));
            group.set_description(None);
        }
    }
    if let Some(row) = widget.downcast_ref::<adw::ActionRow>() {
        // The subfolder preview is live information, not a hint.
        if !row.has_css_class("subfolder-preview") {
            if let Some(subtitle) = row.subtitle() {
                row.set_tooltip_text(Some(&subtitle));
                row.set_subtitle("");
            }
        }
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        let next = current.next_sibling();
        move_hints_to_tooltips(&current);
        child = next;
    }
}

fn open_preferences(ui: Ui) {
    let config = ui.config.borrow().clone();
    let dialog = adw::PreferencesWindow::builder()
        .title("Preferences")
        .default_width(900)
        .default_height(760)
        .build();
    dialog.set_resizable(true);
    dialog.set_modal(true);
    dialog.set_search_enabled(true);
    dialog.set_transient_for(Some(&ui.window));
    dialog.add_css_class("preferences-window");

    let destinations = adw::PreferencesGroup::builder()
        .title("Destinations")
        .description("Where imported photos and videos are copied.")
        .build();
    let photo_destination = adw::EntryRow::builder()
        .title("Photos")
        .text(
            config
                .photo_destination
                .as_ref()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default(),
        )
        .build();
    let video_destination = adw::EntryRow::builder()
        .title("Videos")
        .text(
            config
                .video_destination
                .as_ref()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default(),
        )
        .build();
    let photo_backup = adw::EntryRow::builder()
        .title("Photo backup")
        .text(
            config
                .photo_backup_destination
                .as_ref()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default(),
        )
        .build();
    let video_backup = adw::EntryRow::builder()
        .title("Video backup")
        .text(
            config
                .video_backup_destination
                .as_ref()
                .map(|path| path.to_string_lossy().to_string())
                .unwrap_or_default(),
        )
        .build();
    photo_destination.add_suffix(&preference_browse_button(
        &photo_destination,
        &dialog,
        "Choose photo destination",
    ));
    video_destination.add_suffix(&preference_browse_button(
        &video_destination,
        &dialog,
        "Choose video destination",
    ));
    photo_backup.add_suffix(&preference_browse_button(
        &photo_backup,
        &dialog,
        "Choose photo backup destination",
    ));
    video_backup.add_suffix(&preference_browse_button(
        &video_backup,
        &dialog,
        "Choose video backup destination",
    ));
    destinations.add(&photo_destination);
    destinations.add(&video_destination);
    let backups = adw::PreferencesGroup::builder()
        .title("Backups")
        .description("Optional second copies, in addition to the destinations above.")
        .build();
    backups.set_margin_top(PREFERENCES_SECTION_GAP);
    backups.add(&photo_backup);
    backups.add(&video_backup);

    let naming = adw::PreferencesGroup::builder()
        .title("Naming")
        .description("Use {name}, {date:%Y-%m-%d}, {camera_model}, {seq:04} and other tokens.")
        .build();
    naming.set_margin_top(PREFERENCES_SECTION_GAP);
    let filename_template = adw::EntryRow::builder()
        .title("Filename template")
        .text(config.naming.filename_template.clone())
        .build();
    let subfolder_template = adw::EntryRow::builder()
        .title("Custom template")
        .text(config.naming.subfolder_template.clone())
        .build();
    let subfolder_enabled = adw::SwitchRow::builder()
        .title("Generate photo subfolders")
        .subtitle("Organize imported photos into dated folders below the destination.")
        .active(!config.naming.subfolder_template.is_empty())
        .build();
    let style_labels: Vec<&str> = SUBFOLDER_STYLES.iter().map(|(label, _)| *label).collect();
    let style_index = SUBFOLDER_STYLES
        .iter()
        .position(|(_, template)| *template == config.naming.subfolder_template)
        .unwrap_or_else(|| {
            if config.naming.subfolder_template.is_empty() {
                0
            } else {
                SUBFOLDER_STYLES.len() - 1
            }
        });
    let subfolder_style = adw::ComboRow::builder()
        .title("Folder organization")
        .model(&gtk::StringList::new(&style_labels))
        .selected(style_index as u32)
        .build();
    subfolder_style.add_css_class("accent-dropdown");
    let subfolder_preview = adw::ActionRow::builder()
        .title("Preview")
        .subtitle_lines(2)
        .subtitle_selectable(true)
        .activatable(false)
        .build();
    subfolder_preview.add_css_class("subfolder-preview");
    let cases = gtk::StringList::new(&["Original case", "UPPERCASE", "lowercase"]);
    let extension_case = adw::ComboRow::builder()
        .title("Extension case")
        .model(&cases)
        .selected(match config.naming.extension_case {
            ExtensionCase::Original => 0,
            ExtensionCase::Uppercase => 1,
            ExtensionCase::Lowercase => 2,
        })
        .build();
    extension_case.add_css_class("accent-dropdown");
    naming.add(&filename_template);
    naming.add(&extension_case);

    let subfolders = adw::PreferencesGroup::builder()
        .title("Photo subfolders")
        .description("Choose how photo folders are named below the destination.")
        .build();
    subfolders.add(&subfolder_enabled);
    subfolders.add(&subfolder_style);
    subfolders.add(&subfolder_template);
    subfolders.add(&subfolder_preview);

    let refresh = Rc::new({
        let enabled = subfolder_enabled.clone();
        let style = subfolder_style.clone();
        let custom = subfolder_template.clone();
        let preview = subfolder_preview.clone();
        let destination = photo_destination.clone();
        move || {
            refresh_subfolder_editor(
                &enabled,
                &style,
                &custom,
                &preview,
                &destination,
                "IMG_0001.NEF",
                "~/Pictures",
            );
        }
    });
    let refresh_toggle = refresh.clone();
    subfolder_enabled.connect_active_notify(move |_| refresh_toggle());
    let refresh_style = refresh.clone();
    subfolder_style.connect_selected_notify(move |_| refresh_style());
    let refresh_custom = refresh.clone();
    subfolder_template.connect_changed(move |_| refresh_custom());
    let refresh_destination = refresh.clone();
    photo_destination.connect_changed(move |_| refresh_destination());
    refresh();

    let video_subfolder_template = adw::EntryRow::builder()
        .title("Custom video template")
        .text(config.naming.video_subfolder_template.clone())
        .build();
    let video_subfolder_enabled = adw::SwitchRow::builder()
        .title("Generate video subfolders")
        .subtitle("Use a separate folder layout for videos.")
        .active(!config.naming.video_subfolder_template.is_empty())
        .build();
    let video_style_index = SUBFOLDER_STYLES
        .iter()
        .position(|(_, template)| *template == config.naming.video_subfolder_template)
        .unwrap_or_else(|| {
            if config.naming.video_subfolder_template.is_empty() {
                0
            } else {
                SUBFOLDER_STYLES.len() - 1
            }
        });
    let video_subfolder_style = adw::ComboRow::builder()
        .title("Video folder organization")
        .model(&gtk::StringList::new(&style_labels))
        .selected(video_style_index as u32)
        .build();
    video_subfolder_style.add_css_class("accent-dropdown");
    let video_subfolder_preview = adw::ActionRow::builder()
        .title("Preview")
        .subtitle_lines(2)
        .subtitle_selectable(true)
        .activatable(false)
        .build();
    video_subfolder_preview.add_css_class("subfolder-preview");

    let video_subfolders = adw::PreferencesGroup::builder()
        .title("Video subfolders")
        .description("Optional separate folder layout for videos.")
        .build();
    video_subfolders.set_margin_top(PREFERENCES_SECTION_GAP);
    video_subfolders.add(&video_subfolder_enabled);
    video_subfolders.add(&video_subfolder_style);
    video_subfolders.add(&video_subfolder_template);
    video_subfolders.add(&video_subfolder_preview);

    let video_refresh = Rc::new({
        let enabled = video_subfolder_enabled.clone();
        let style = video_subfolder_style.clone();
        let custom = video_subfolder_template.clone();
        let preview = video_subfolder_preview.clone();
        let destination = video_destination.clone();
        move || {
            refresh_subfolder_editor(
                &enabled,
                &style,
                &custom,
                &preview,
                &destination,
                "VID_0001.MP4",
                "~/Videos",
            );
        }
    });
    let refresh_toggle = video_refresh.clone();
    video_subfolder_enabled.connect_active_notify(move |_| refresh_toggle());
    let refresh_style = video_refresh.clone();
    video_subfolder_style.connect_selected_notify(move |_| refresh_style());
    let refresh_custom = video_refresh.clone();
    video_subfolder_template.connect_changed(move |_| refresh_custom());
    let refresh_destination = video_refresh.clone();
    video_destination.connect_changed(move |_| refresh_destination());
    video_refresh();

    let variable_group = adw::PreferencesGroup::builder()
        .title("Available variables")
        .description("Use these tokens in custom filename and folder templates.")
        .build();
    variable_group.set_margin_top(PREFERENCES_SECTION_GAP);
    let variable_grid = gtk::Grid::new();
    variable_grid.set_column_spacing(18);
    variable_grid.set_row_spacing(6);
    variable_grid.set_margin_top(8);
    variable_grid.set_margin_bottom(8);
    variable_grid.set_margin_start(12);
    variable_grid.set_margin_end(12);
    let variable_rows = [
        ("{name}", "Original filename without extension"),
        ("{date:%Y}", "Four-digit year"),
        ("{date:%m}", "Two-digit month number"),
        ("{date:%d}", "Two-digit day"),
        ("{month}", "Full month name: January, February, March…"),
        ("{month_short}", "Short month name: Jan, Feb, Mar…"),
        ("{seq:04}", "Sequence number, zero-padded to four digits"),
        ("{image_number}", "Trailing digits from the filename"),
        ("{ext}", "Original file extension"),
    ];
    for (row, (token, description)) in variable_rows.iter().enumerate() {
        let token_label = gtk::Label::new(Some(token));
        token_label.add_css_class("variable-token");
        token_label.set_halign(gtk::Align::Start);
        token_label.set_valign(gtk::Align::Start);
        token_label.set_xalign(0.0);
        token_label.set_selectable(true);
        token_label.set_margin_top(2);
        variable_grid.attach(&token_label, 0, row as i32, 1, 1);

        let description_label = gtk::Label::new(Some(description));
        description_label.add_css_class("dim-label");
        description_label.set_halign(gtk::Align::Start);
        description_label.set_valign(gtk::Align::Start);
        description_label.set_xalign(0.0);
        description_label.set_wrap(true);
        description_label.set_selectable(true);
        description_label.set_hexpand(true);
        description_label.set_margin_top(2);
        variable_grid.attach(&description_label, 1, row as i32, 1, 1);
    }
    variable_group.add(&variable_grid);

    let accent_value = Rc::new(Cell::new(config.accent_color));
    let custom_accent = Rc::new(RefCell::new(
        normalize_hex(&config.accent_custom_color).unwrap_or_else(|| "#f28c28".to_owned()),
    ));
    let accent_choices = [
        (AccentColor::Orange, "Orange"),
        (AccentColor::Blue, "Blue"),
        (AccentColor::Green, "Green"),
        (AccentColor::Purple, "Purple"),
        (AccentColor::Pink, "Pink"),
    ];

    let color_dialog = gtk::ColorDialog::builder()
        .title("Custom accent color")
        .with_alpha(false)
        .build();
    let custom_button = gtk::ColorDialogButton::new(Some(color_dialog));
    custom_button.add_css_class("custom-accent");
    custom_button.set_tooltip_text(Some("Choose a custom accent color"));
    custom_button.set_valign(gtk::Align::Center);
    custom_button.set_size_request(32, 32);
    let initial_rgba = gtk::gdk::RGBA::parse(custom_accent.borrow().as_str())
        .unwrap_or_else(|_| gtk::gdk::RGBA::new(0.949, 0.549, 0.157, 1.0));
    custom_button.set_rgba(&initial_rgba);
    if config.accent_color == AccentColor::Custom {
        custom_button.add_css_class("custom-accent-active");
    }

    let accent_swatches = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    accent_swatches.set_valign(gtk::Align::Center);
    accent_swatches.set_margin_top(4);
    accent_swatches.set_margin_bottom(4);
    let swatch_checks: Rc<RefCell<Vec<(AccentColor, gtk::Label)>>> =
        Rc::new(RefCell::new(Vec::new()));
    let mut first_swatch: Option<gtk::ToggleButton> = None;
    let mut swatch_buttons: Vec<(AccentColor, gtk::ToggleButton)> = Vec::new();
    for (color, label) in accent_choices {
        let swatch = gtk::ToggleButton::new();
        swatch.add_css_class("accent-swatch");
        swatch.add_css_class("flat");
        swatch.set_tooltip_text(Some(label));
        swatch.set_size_request(28, 28);
        let (red, green, blue) = hex_rgb(color.colors().0);
        let circle = gtk::DrawingArea::new();
        circle.set_content_width(20);
        circle.set_content_height(20);
        circle.set_halign(gtk::Align::Center);
        circle.set_valign(gtk::Align::Center);
        circle.set_draw_func(move |_, context, width, height| {
            let radius = (width.min(height) as f64 - 2.0) / 2.0;
            context.set_source_rgb(red, green, blue);
            context.arc(
                width as f64 / 2.0,
                height as f64 / 2.0,
                radius,
                0.0,
                std::f64::consts::TAU,
            );
            let _ = context.fill();
        });
        let check = gtk::Label::new(Some("✓"));
        check.add_css_class("accent-check");
        check.set_halign(gtk::Align::Center);
        check.set_valign(gtk::Align::Center);
        check.set_visible(false);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&circle));
        overlay.add_overlay(&check);
        swatch.set_child(Some(&overlay));
        if let Some(first) = &first_swatch {
            swatch.set_group(Some(first));
        } else {
            first_swatch = Some(swatch.clone());
        }
        swatch_checks.borrow_mut().push((color, check));
        let value = accent_value.clone();
        let ui_css = ui.clone();
        let checks = swatch_checks.clone();
        let custom_btn = custom_button.clone();
        let custom_hex = custom_accent.clone();
        swatch.connect_toggled(move |swatch| {
            if swatch.is_active() {
                value.set(color);
                custom_btn.remove_css_class("custom-accent-active");
                for (check_color, check) in checks.borrow().iter() {
                    check.set_visible(*check_color == color);
                }
                ui_css
                    .css_provider
                    .load_from_string(&css_for(color, &custom_hex.borrow()));
            }
        });
        accent_swatches.append(&swatch);
        swatch_buttons.push((color, swatch));
    }
    for (color, swatch) in &swatch_buttons {
        if *color == config.accent_color {
            swatch.set_active(true);
        }
    }

    {
        let value = accent_value.clone();
        let custom_hex = custom_accent.clone();
        let checks = swatch_checks.clone();
        let buttons = swatch_buttons.clone();
        let custom_for_signal = custom_button.clone();
        let ui_css = ui.clone();
        custom_button.connect_rgba_notify(move |button| {
            let hex = rgba_to_hex(&button.rgba());
            *custom_hex.borrow_mut() = hex.clone();
            value.set(AccentColor::Custom);
            for (_, swatch) in &buttons {
                swatch.set_active(false);
            }
            for (_, check) in checks.borrow().iter() {
                check.set_visible(false);
            }
            custom_for_signal.add_css_class("custom-accent-active");
            ui_css
                .css_provider
                .load_from_string(&css_for(AccentColor::Custom, &hex));
        });
    }

    let accent_row = adw::ActionRow::builder().title("Accent color").build();
    accent_row.set_activatable(false);
    accent_row.add_suffix(&accent_swatches);
    let custom_row = adw::ActionRow::builder()
        .title("Custom accent color")
        .subtitle("Pick any color for highlights and controls.")
        .build();
    custom_row.set_activatable(false);
    custom_row.add_suffix(&custom_button);
    let appearance_group = adw::PreferencesGroup::builder()
        .title("Theme")
        .description("Choose the app's accent color.")
        .build();
    appearance_group.add(&accent_row);
    appearance_group.add(&custom_row);

    let behaviour = adw::PreferencesGroup::builder()
        .title("Import behavior")
        .description("Applied to every import.")
        .build();
    let verify_copies = adw::SwitchRow::builder()
        .title("Verify copies")
        .subtitle("Compare size and available checksums after copying.")
        .active(config.verify_copies)
        .build();
    let ignore_paired_jpegs = adw::SwitchRow::builder()
        .title("Ignore JPEGs with a RAW counterpart")
        .subtitle("Import only the RAW version of a paired shot.")
        .active(config.ignore_jpeg_when_raw_exists)
        .build();
    let follow_symlinks = adw::SwitchRow::builder()
        .title("Follow symbolic links")
        .subtitle("Allow the scanner to descend into linked directories.")
        .active(config.follow_symlinks)
        .build();
    let eject_after_import = adw::SwitchRow::builder()
        .title("Eject after import")
        .subtitle("Unmount the source device after a successful import.")
        .active(config.eject_after_import)
        .build();
    behaviour.add(&verify_copies);
    behaviour.add(&ignore_paired_jpegs);
    behaviour.add(&follow_symlinks);
    behaviour.add(&eject_after_import);

    let scanning = adw::PreferencesGroup::builder()
        .title("Scanning")
        .description("Choose which folders on a card or drive are searched.")
        .build();
    scanning.set_margin_top(PREFERENCES_SECTION_GAP);
    let scan_specific_folders = adw::SwitchRow::builder()
        .title("Only scan these folders")
        .subtitle("Search only the base folders listed below.")
        .active(config.scan_specific_folders)
        .build();
    scanning.add(&scan_specific_folders);

    let folders_group = adw::PreferencesGroup::builder()
        .title("Folders to scan")
        .description("Base-level folder names such as DCIM, PRIVATE and MP_ROOT.")
        .build();
    folders_group.set_margin_top(PREFERENCES_SECTION_GAP);
    let parent_window: &gtk::Window = dialog.upcast_ref();
    let (_, folders_to_scan) = build_path_list(
        &folders_group,
        parent_window,
        &config.folders_to_scan,
        "Add folder",
        "Folder name, e.g. DCIM",
    );

    let ignored_group = adw::PreferencesGroup::builder()
        .title("Ignored paths")
        .description("Directory names that should never be scanned.")
        .build();
    ignored_group.set_margin_top(PREFERENCES_SECTION_GAP);
    let (_, ignored_paths) = build_path_list(
        &ignored_group,
        parent_window,
        &config.ignored_directories,
        "Add ignored path",
        "Path or folder name, e.g. .thumbnails",
    );

    let error_handling = adw::PreferencesGroup::builder()
        .title("Error handling")
        .build();
    error_handling.set_margin_top(PREFERENCES_SECTION_GAP);
    let conflict_value = Rc::new(Cell::new(config.conflict_resolution));
    let skip_download = gtk::CheckButton::new();
    skip_download.add_css_class("accent-choice");
    skip_download.set_tooltip_text(Some(
        "Skip the download and leave the existing destination file untouched.",
    ));
    let add_identifier = gtk::CheckButton::new();
    add_identifier.add_css_class("accent-choice");
    add_identifier.set_tooltip_text(Some(
        "Append _1, _2 and so on to the filename so both files are kept.",
    ));
    add_identifier.set_group(Some(&skip_download));
    if config.conflict_resolution == ConflictResolution::Skip {
        skip_download.set_active(true);
    } else {
        add_identifier.set_active(true);
    }
    let conflict_value_skip = conflict_value.clone();
    skip_download.connect_toggled(move |button| {
        if button.is_active() {
            conflict_value_skip.set(ConflictResolution::Skip);
        }
    });
    let conflict_value_add = conflict_value.clone();
    add_identifier.connect_toggled(move |button| {
        if button.is_active() {
            conflict_value_add.set(ConflictResolution::AddIdentifier);
        }
    });

    let skip_download_row = adw::ActionRow::builder().title("Skip download").build();
    skip_download_row.set_activatable(true);
    skip_download_row.set_tooltip_text(Some(
        "Do not copy this file when a destination file with the same name already exists.",
    ));
    skip_download_row.add_prefix(&skip_download);
    let skip_check = skip_download.clone();
    skip_download_row.connect_activated(move |_| skip_check.set_active(true));

    let add_identifier_row = adw::ActionRow::builder()
        .title("Add unique identifier")
        .build();
    add_identifier_row.set_activatable(true);
    add_identifier_row.set_tooltip_text(Some(
        "Append _1, _2 and so on to the filename so both files are kept.",
    ));
    add_identifier_row.add_prefix(&add_identifier);
    let add_check = add_identifier.clone();
    add_identifier_row.connect_activated(move |_| add_check.set_active(true));

    let backup_value = Rc::new(Cell::new(config.backup_duplicate_overwrite));
    let skip_backup = gtk::CheckButton::new();
    skip_backup.add_css_class("accent-choice");
    skip_backup.set_tooltip_text(Some(
        "Keep the existing backup file and skip this backup copy.",
    ));
    let overwrite_backup = gtk::CheckButton::new();
    overwrite_backup.add_css_class("accent-choice");
    overwrite_backup.set_tooltip_text(Some(
        "Replace the existing backup file with the imported copy.",
    ));
    overwrite_backup.set_group(Some(&skip_backup));
    if config.backup_duplicate_overwrite {
        overwrite_backup.set_active(true);
    } else {
        skip_backup.set_active(true);
    }
    let backup_value_skip = backup_value.clone();
    skip_backup.connect_toggled(move |button| {
        if button.is_active() {
            backup_value_skip.set(false);
        }
    });
    let backup_value_overwrite = backup_value.clone();
    overwrite_backup.connect_toggled(move |button| {
        if button.is_active() {
            backup_value_overwrite.set(true);
        }
    });

    let skip_backup_row = adw::ActionRow::builder().title("Skip backup").build();
    skip_backup_row.set_activatable(true);
    skip_backup_row.set_tooltip_text(Some(
        "Keep the existing backup file instead of replacing it.",
    ));
    skip_backup_row.add_prefix(&skip_backup);
    let skip_backup_check = skip_backup.clone();
    skip_backup_row.connect_activated(move |_| skip_backup_check.set_active(true));

    let overwrite_backup_row = adw::ActionRow::builder().title("Overwrite backup").build();
    overwrite_backup_row.set_activatable(true);
    overwrite_backup_row.set_tooltip_text(Some(
        "Replace the existing backup file with the imported copy.",
    ));
    overwrite_backup_row.add_prefix(&overwrite_backup);
    let overwrite_backup_check = overwrite_backup.clone();
    overwrite_backup_row.connect_activated(move |_| overwrite_backup_check.set_active(true));

    error_handling.add(&skip_download_row);
    error_handling.add(&add_identifier_row);
    error_handling.set_tooltip_text(Some(
        "Choose what happens when the destination file already exists.",
    ));

    // A separate titleless group guarantees a visible gap between the
    // destination and backup choices; PreferencesGroup does not lay out
    // arbitrary spacer widgets reliably.
    let backup_handling = adw::PreferencesGroup::builder().build();
    backup_handling.set_margin_top(12);
    backup_handling.add(&skip_backup_row);
    backup_handling.add(&overwrite_backup_row);

    let destinations_page = adw::PreferencesPage::builder()
        .title("Destinations")
        .icon_name("folder-symbolic")
        .build();
    destinations_page.add(&destinations);
    destinations_page.add(&backups);
    let subfolders_page = adw::PreferencesPage::builder()
        .title("Subfolders")
        .icon_name("folder-symbolic")
        .build();
    subfolders_page.add(&subfolders);
    subfolders_page.add(&video_subfolders);
    subfolders_page.add(&naming);
    subfolders_page.add(&variable_group);
    let appearance_page = adw::PreferencesPage::builder()
        .title("Appearance")
        .icon_name("applications-graphics-symbolic")
        .build();
    appearance_page.add(&appearance_group);
    let behaviour_page = adw::PreferencesPage::builder()
        .title("Import")
        .icon_name("document-save-symbolic")
        .build();
    behaviour_page.add(&behaviour);
    behaviour_page.add(&error_handling);
    behaviour_page.add(&backup_handling);
    behaviour_page.add(&scanning);
    behaviour_page.add(&folders_group);
    behaviour_page.add(&ignored_group);

    dialog.add(&destinations_page);
    dialog.add(&behaviour_page);
    dialog.add(&subfolders_page);
    dialog.add(&appearance_page);

    move_hints_to_tooltips(dialog.upcast_ref::<gtk::Widget>());

    dialog.connect_visible_page_notify(|window| {
        let window = window.clone();
        glib::timeout_add_local_once(Duration::from_millis(75), move || {
            if let Some(focus) = gtk::prelude::GtkWindowExt::focus(&window) {
                clear_text_selection(&focus);
            }
        });
    });

    let rows = PreferenceRows {
        photo_destination,
        video_destination,
        photo_backup,
        video_backup,
        filename_template,
        subfolder_template,
        subfolder_enabled,
        subfolder_style,
        video_subfolder_template,
        video_subfolder_enabled,
        video_subfolder_style,
        extension_case,
        accent_color: accent_value,
        custom_accent: custom_accent.clone(),
        verify_copies,
        ignore_paired_jpegs,
        follow_symlinks,
        eject_after_import,
        scan_specific_folders,
        folders_to_scan,
        ignored_paths,
        conflict_resolution: conflict_value,
        backup_duplicate_overwrite: backup_value,
    };
    let ui_clone = ui.clone();
    let rows_clone = rows.clone();
    dialog.connect_close_request(move |_| {
        apply_preferences(&ui_clone, &rows_clone);
        glib::Propagation::Proceed
    });

    dialog.present();

    // Avoid the first destination entry opening with all of its text
    // selected; keep focus but clear the selection.
    let first_entry = rows.photo_destination.clone();
    glib::timeout_add_local_once(Duration::from_millis(50), move || {
        if let Some(text) = find_text_widget(first_entry.upcast_ref::<gtk::Widget>()) {
            clear_text_selection(text.upcast_ref::<gtk::Widget>());
        }
    });
}

fn apply_preferences(ui: &Ui, rows: &PreferenceRows) {
    let previous_ignore_jpeg = ui.config.borrow().ignore_jpeg_when_raw_exists;
    let previous_scan = {
        let config = ui.config.borrow();
        (
            config.scan_specific_folders,
            config.folders_to_scan.clone(),
            config.ignored_directories.clone(),
        )
    };
    let mut config = ui.config.borrow_mut();
    config.photo_destination = path_from_text(&rows.photo_destination.text());
    config.video_destination = path_from_text(&rows.video_destination.text());
    config.photo_backup_destination = path_from_text(&rows.photo_backup.text());
    config.video_backup_destination = path_from_text(&rows.video_backup.text());
    config.naming.filename_template = rows.filename_template.text().to_string();
    let style_index = (rows.subfolder_style.selected() as usize).min(SUBFOLDER_STYLES.len() - 1);
    config.naming.subfolder_template = if !rows.subfolder_enabled.is_active() {
        String::new()
    } else if style_index == SUBFOLDER_STYLES.len() - 1 {
        rows.subfolder_template.text().trim().to_string()
    } else {
        SUBFOLDER_STYLES[style_index].1.to_owned()
    };
    let video_style_index =
        (rows.video_subfolder_style.selected() as usize).min(SUBFOLDER_STYLES.len() - 1);
    config.naming.video_subfolder_template = if !rows.video_subfolder_enabled.is_active() {
        String::new()
    } else if video_style_index == SUBFOLDER_STYLES.len() - 1 {
        rows.video_subfolder_template.text().trim().to_string()
    } else {
        SUBFOLDER_STYLES[video_style_index].1.to_owned()
    };
    config.naming.extension_case = match rows.extension_case.selected() {
        1 => ExtensionCase::Uppercase,
        2 => ExtensionCase::Lowercase,
        _ => ExtensionCase::Original,
    };
    config.accent_color = rows.accent_color.get();
    config.accent_custom_color = rows.custom_accent.borrow().clone();
    config.verify_copies = rows.verify_copies.is_active();
    config.ignore_jpeg_when_raw_exists = rows.ignore_paired_jpegs.is_active();
    config.follow_symlinks = rows.follow_symlinks.is_active();
    config.eject_after_import = rows.eject_after_import.is_active();
    config.scan_specific_folders = rows.scan_specific_folders.is_active();
    config.folders_to_scan = rows.folders_to_scan.borrow().clone();
    config.ignored_directories = rows.ignored_paths.borrow().clone();
    config.conflict_resolution = rows.conflict_resolution.get();
    config.backup_duplicate_overwrite = rows.backup_duplicate_overwrite.get();

    let scan_settings_changed = config.scan_specific_folders != previous_scan.0
        || config.folders_to_scan != previous_scan.1
        || config.ignored_directories != previous_scan.2;
    let ignore_jpeg_changed =
        config.ignore_jpeg_when_raw_exists != previous_ignore_jpeg || scan_settings_changed;
    if let Err(error) = config.save() {
        eprintln!("Could not save preferences: {error}");
        return;
    }
    let accent_color = config.accent_color;
    let accent_custom = config.accent_custom_color.clone();
    drop(config);
    refresh_destination_summary(ui);
    ui.css_provider
        .load_from_string(&css_for(accent_color, &accent_custom));

    // The preference only affects a scan, not the media list that is already
    // displayed. Rescan the current source so toggling it immediately changes
    // which files are previewed and importable.
    if ignore_jpeg_changed && !ui.busy.get() && !ui.media.borrow().is_empty() {
        start_scan(ui.clone());
    }
}

fn path_from_text(text: &str) -> Option<PathBuf> {
    let text = text.trim();
    if text.is_empty() {
        None
    } else {
        Some(PathBuf::from(text))
    }
}

fn populate_list(ui: &Ui, token: u64) {
    if ui.list_building.get() || !ui.list_details.borrow().is_empty() {
        return;
    }
    let generation = ui.view_generation.get();
    if ui.media.borrow().is_empty() {
        return;
    }
    ui.list_building.set(true);
    ui.media_stack.set_visible_child_name("list");
    ui.media_scroll.set_sensitive(false);
    let ui = ui.clone();
    let mut next = 0usize;
    glib::timeout_add_local(Duration::from_millis(16), move || {
        if ui.scan_token.get() != token || ui.view_generation.get() != generation {
            if ui.view_generation.get() == generation {
                ui.list_building.set(false);
            }
            ui.media_scroll.set_sensitive(true);
            return glib::ControlFlow::Break;
        }
        let total = ui.media.borrow().len();
        let end = (next + 100).min(total);
        for index in next..end {
            let item = ui.media.borrow()[index].clone();
            let (row, icon, detail, check) = media_row(&item, index, &ui);
            if let Some(path) = ui.thumbnail_paths.borrow().get(&index).cloned() {
                apply_thumbnail(&icon, &path, 32);
            }
            if ui.imported.borrow().get(index).copied().unwrap_or(false) {
                row.add_css_class("media-imported");
            }
            if ui.highlighted.borrow().get(index).copied().unwrap_or(false) {
                row.add_css_class("media-selected");
            }
            let widget = row.clone().upcast::<gtk::Widget>();
            ui.media_list.append(&row);
            ui.row_icons.borrow_mut().push(icon);
            ui.list_details.borrow_mut().push(detail);
            ui.list_checks.borrow_mut().push(check);
            ui.list_widgets.borrow_mut().push(widget);
        }
        next = end;
        if next >= total {
            ui.list_building.set(false);
            ui.media_scroll.set_sensitive(true);
            request_visible_thumbnails(&ui);
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

fn populate_grid(ui: &Ui, token: u64) {
    if ui.grid_building.get() || !ui.grid_checks.borrow().is_empty() {
        return;
    }
    let generation = ui.view_generation.get();
    if ui.media.borrow().is_empty() {
        return;
    }
    ui.grid_building.set(true);
    let build = ui.grid_build.get();
    ui.media_stack.set_visible_child_name("grid");
    // Prevent the scrollbar from moving underneath the user while the initial
    // batch of cards is still being inserted.
    ui.grid_scroll.set_sensitive(false);
    let ui = ui.clone();
    let mut next = 0usize;
    glib::timeout_add_local(Duration::from_millis(16), move || {
        if ui.scan_token.get() != token || ui.view_generation.get() != generation {
            if ui.view_generation.get() == generation {
                ui.grid_building.set(false);
            }
            ui.grid_scroll.set_sensitive(true);
            return glib::ControlFlow::Break;
        }
        if ui.grid_build.get() != build {
            ui.grid_scroll.set_sensitive(true);
            return glib::ControlFlow::Break;
        }
        let total = ui.media.borrow().len();
        let end = (next + 200).min(total);
        for index in next..end {
            let item = ui.media.borrow()[index].clone();
            let (card, icon, check) = media_card(&item, index, &ui);
            if let Some(path) = ui.thumbnail_paths.borrow().get(&index).cloned() {
                apply_thumbnail(&icon, &path, ui.grid_density.get().thumbnail_size() as i32);
            }
            if ui.imported.borrow().get(index).copied().unwrap_or(false) {
                card.add_css_class("media-imported");
            }
            if ui.highlighted.borrow().get(index).copied().unwrap_or(false) {
                card.add_css_class("media-selected");
            }
            let widget = card.clone().upcast::<gtk::Widget>();
            ui.media_grid.insert(&card, -1);
            ui.grid_icons.borrow_mut().push(icon);
            ui.grid_checks.borrow_mut().push(check);
            ui.grid_widgets.borrow_mut().push(widget);
        }
        next = end;
        if next >= total {
            ui.grid_building.set(false);
            ui.grid_scroll.set_sensitive(true);
            request_visible_thumbnails(&ui);
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

fn apply_grid_density(ui: &Ui, next: GridDensity) {
    ui.grid_density.set(next);
    {
        let mut config = ui.config.borrow_mut();
        config.grid_density = next;
        let _ = config.save();
    }
    ui.grid_build.set(ui.grid_build.get().wrapping_add(1));
    ui.view_generation
        .set(ui.view_generation.get().wrapping_add(1));
    ui.grid_building.set(false);
    if ui.view_toggle.is_active() {
        ui.media_grid.remove_all();
        ui.grid_icons.borrow_mut().clear();
        ui.grid_checks.borrow_mut().clear();
        ui.grid_widgets.borrow_mut().clear();
        ui.grid_building.set(false);
        update_media_view(ui);
        start_thumbnails(ui.clone());
    }
}

fn show_density_popover(ui: &Ui, anchor: &gtk::Button) {
    let popover = gtk::Popover::new();
    popover.set_parent(anchor);
    popover.set_has_arrow(false);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(14);
    content.set_margin_end(14);
    let title = gtk::Label::new(Some("Thumbnail density"));
    title.set_halign(gtk::Align::Start);
    title.add_css_class("heading");
    content.append(&title);

    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 2.0, 1.0);
    scale.set_draw_value(false);
    scale.set_round_digits(0);
    scale.set_hexpand(true);
    scale.set_size_request(240, -1);
    scale.set_tooltip_text(Some(
        "Low shows larger thumbnails; High shows more per row.",
    ));
    scale.set_value(density_index(ui.grid_density.get()) as f64);
    let ui_scale = ui.clone();
    scale.connect_value_changed(move |scale| {
        let next = density_from_index(scale.value().round() as u32);
        if next != ui_scale.grid_density.get() {
            apply_grid_density(&ui_scale, next);
        }
    });
    content.append(&scale);

    let labels = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    labels.set_margin_top(2);
    for (text, align, xalign) in [
        ("Low", gtk::Align::Start, 0.0),
        ("Normal", gtk::Align::Center, 0.5),
        ("High", gtk::Align::End, 1.0),
    ] {
        let label = gtk::Label::new(Some(text));
        label.add_css_class("caption");
        label.add_css_class("dim-label");
        label.set_halign(align);
        label.set_xalign(xalign);
        label.set_hexpand(true);
        labels.append(&label);
    }
    content.append(&labels);
    popover.set_child(Some(&content));
    popover.connect_closed(|popover| popover.unparent());
    popover.popup();
}

fn grid_card_outer_width(density: GridDensity) -> f64 {
    // Thumbnail plus the per-side `.grid-icon` and `.media-card` padding and
    // the 1px card border. `card_width()` is only a lower bound; the
    // thumbnail determines the natural width used for column layout.
    let padding = match density {
        GridDensity::Compact => 4.0 + 8.0,
        GridDensity::Normal => 6.0 + 10.0,
        GridDensity::Large => 8.0 + 12.0,
    };
    density.thumbnail_size() as f64 + 2.0 * padding + 2.0
}

/// Number of grid columns that fit in `width` for `density`.
///
/// This mirrors the FlowBox's own column layout and is used to decide which
/// rows need thumbnails. The FlowBox itself does the visual reflow, so this is
/// only an estimate of the visible range.
fn grid_columns_for_width(width: i32, density: GridDensity) -> usize {
    let width = if width > 100 {
        width as f64
    } else {
        GRID_FALLBACK_WIDTH
    };
    let card_width = grid_card_outer_width(density);
    (((width + GRID_SPACING) / (card_width + GRID_SPACING)).floor() as u32)
        .clamp(1, MAX_GRID_COLUMNS) as usize
}

fn update_media_view(ui: &Ui) {
    if ui.media.borrow().is_empty() {
        ui.media_stack.set_visible_child_name("empty");
        return;
    }
    let token = ui.scan_token.get();
    if ui.view_toggle.is_active() {
        ui.media_stack.set_visible_child_name("grid");
        populate_grid(ui, token);
    } else {
        ui.media_stack.set_visible_child_name("list");
        populate_list(ui, token);
    }
}

fn apply_thumbnail(icon: &gtk::Image, path: &std::path::Path, size: i32) {
    if let Ok(pixbuf) = gtk::gdk_pixbuf::Pixbuf::from_file_at_size(path, size, size) {
        let texture = gtk::gdk::Texture::for_pixbuf(&pixbuf);
        icon.set_paintable(Some(&texture));
    }
}

fn start_thumbnails(ui: Ui) {
    request_visible_thumbnails(&ui);
}

const THUMBNAIL_PENDING_TIMEOUT: Duration = Duration::from_secs(8);

fn request_visible_thumbnails(ui: &Ui) {
    let media_len = ui.media.borrow().len();
    if media_len == 0 {
        return;
    }
    // A worker can occasionally get wedged on a malformed preview or a slow
    // video. Never let that index block retries forever.
    let now = Instant::now();
    ui.thumbnail_pending
        .borrow_mut()
        .retain(|_, started| now.duration_since(*started) < THUMBNAIL_PENDING_TIMEOUT);
    if ui.thumbnail_busy.get() {
        // Coalesce rapid scroll events. The current request is a small batch
        // (about two screens of thumbnails), so let it finish; when it does,
        // request the latest viewport. Cancelling on every scroll event caused
        // more churn than the actual thumbnail work.
        ui.thumbnail_refresh.set(true);
        return;
    }
    let grid = ui.view_toggle.is_active();
    let columns = if grid {
        grid_columns_for_width(ui.grid_scroll.width(), ui.grid_density.get())
    } else {
        1
    };
    // Use the actual widget bounds rather than deriving rows from scrollbar
    // range estimates. The previous estimate could request almost every item
    // in a large grid, forcing all thumbnails to be decoded on startup.
    let scroll = if grid {
        ui.grid_scroll.vadjustment()
    } else {
        ui.media_scroll.vadjustment()
    };
    let value = scroll.value();
    let page = scroll.page_size();
    let upper = scroll.upper();
    let (core_start, core_end) = if upper > 1.0 && page > 0.0 {
        let first = ((value / upper) * media_len as f64).floor() as usize;
        let last = (((value + page) / upper) * media_len as f64).ceil() as usize;
        (first.min(media_len - 1), last.min(media_len - 1))
    } else {
        (
            0,
            (columns.saturating_mul(3))
                .saturating_sub(1)
                .min(media_len - 1),
        )
    };
    let cushion = columns.saturating_mul(2);
    let start = core_start.saturating_sub(cushion);
    let mut end = core_end
        .saturating_add(1)
        .saturating_add(cushion)
        .min(media_len);
    // Keep each request small; scrolling requests the next visible window.
    let max_batch = if grid {
        columns.saturating_mul(12).max(48)
    } else {
        120
    };
    if end.saturating_sub(start) > max_batch {
        end = start.saturating_add(max_batch).min(media_len);
    }
    let indices: Vec<usize> = (start..end)
        .filter(|index| {
            !ui.thumbnail_paths.borrow().contains_key(index)
                && !ui.thumbnail_pending.borrow().contains_key(index)
                && !ui.thumbnail_failed.borrow().contains(index)
        })
        .collect();
    if indices.is_empty() {
        return;
    }
    let cache = ui.thumbnails.as_ref().map(Arc::clone);
    let Some(cache) = cache else {
        return;
    };
    let media = ui.media.borrow().clone();
    let token = ui.scan_token.get();
    let generation = ui.thumbnail_generation.get();
    let requested = indices.clone();
    let now = Instant::now();
    for index in &indices {
        ui.thumbnail_pending.borrow_mut().insert(*index, now);
    }
    let request_id = ui.thumbnail_active.get().wrapping_add(1);
    ui.thumbnail_active.set(request_id);
    ui.thumbnail_busy.set(true);
    let ui = ui.clone();
    let pending = Rc::clone(&ui.thumbnail_pending);
    let active = Rc::clone(&ui.thumbnail_active);
    let (sender, receiver) = mpsc::channel();
    // RAW preview extraction is the slow part; generate a handful in parallel
    // so a fresh scroll position fills in quickly.
    let worker_count = indices.len().clamp(1, 4);
    for worker in 0..worker_count {
        let worker_indices: Vec<usize> = indices
            .iter()
            .skip(worker)
            .step_by(worker_count)
            .copied()
            .collect();
        let media = media.clone();
        let cache = Arc::clone(&cache);
        let sender = sender.clone();
        thread::spawn(move || {
            for index in worker_indices {
                let result = media
                    .get(index)
                    .and_then(|item| match cache.get_or_create(item) {
                        Ok(Some(path)) => Some(Ok(path)),
                        Ok(None) => Some(Err(())),
                        // Transient failures are retried after the pending entry
                        // expires instead of being marked as permanently failed.
                        Err(_) => None,
                    });
                if sender.send((index, result)).is_err() {
                    break;
                }
            }
        });
    }
    // The original sender must be dropped so the receiver disconnects after
    // the last worker finishes.
    drop(sender);
    let request_started = Instant::now();

    let mut released_slow_request = false;
    glib::timeout_add_local(Duration::from_millis(80), move || {
        if !released_slow_request && request_started.elapsed() > Duration::from_millis(500) {
            // A slow video or damaged RAW must not hold up the next scroll
            // position. Release the queue, but keep this request alive so its
            // late results still replace the right icons.
            released_slow_request = true;
            if active.get() == request_id {
                finish_thumbnail_request(&ui);
            }
        }
        if ui.scan_token.get() != token || ui.thumbnail_generation.get() != generation {
            for index in &requested {
                pending.borrow_mut().remove(index);
            }
            if active.get() == request_id {
                finish_thumbnail_request(&ui);
            }
            return glib::ControlFlow::Break;
        }
        loop {
            match receiver.try_recv() {
                Ok((index, Some(Ok(path)))) => {
                    pending.borrow_mut().remove(&index);
                    ui.thumbnail_failed.borrow_mut().remove(&index);
                    ui.thumbnail_paths.borrow_mut().insert(index, path.clone());
                    if let Some(icon) = ui.row_icons.borrow().get(index) {
                        apply_thumbnail(icon, &path, 32);
                    }
                    if let Some(icon) = ui.grid_icons.borrow().get(index) {
                        apply_thumbnail(icon, &path, ui.grid_density.get().thumbnail_size() as i32);
                    }
                }
                Ok((index, Some(Err(())))) => {
                    pending.borrow_mut().remove(&index);
                    ui.thumbnail_failed.borrow_mut().insert(index);
                }
                Ok((index, None)) => {
                    pending.borrow_mut().remove(&index);
                }
                Err(TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(TryRecvError::Disconnected) => {
                    for index in &requested {
                        pending.borrow_mut().remove(index);
                    }
                    if active.get() == request_id {
                        finish_thumbnail_request(&ui);
                    }
                    return glib::ControlFlow::Break;
                }
            }
        }
    });
}

fn finish_thumbnail_request(ui: &Ui) {
    ui.thumbnail_busy.set(false);
    let refresh = ui.thumbnail_refresh.replace(false);
    if refresh {
        request_visible_thumbnails(ui);
    }
}

fn finish_import_button(ui: &Ui) {
    ui.import_stack.set_visible_child_name("label");
    ui.import_progress.set_fraction(0.0);
    ui.import_progress.set_text(None);
    ui.import_button.remove_css_class("importing");
}

fn show_import_summary(ui: &Ui, report: &ImportReport) {
    let window = gtk::Window::builder()
        .title("Import complete")
        .transient_for(&ui.window)
        .modal(true)
        .resizable(false)
        .default_width(360)
        .build();

    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(24);
    content.set_margin_bottom(24);
    content.set_margin_start(24);
    content.set_margin_end(24);

    let heading = gtk::Label::new(Some("Import complete"));
    heading.add_css_class("title-2");
    heading.set_xalign(0.0);
    content.append(&heading);

    let summary = gtk::Label::new(Some(&format!(
        "Copied successfully: {}\nSkipped: {}\nConflicts: {}\nErrors: {}",
        report.imported_count(),
        report.skipped_count(),
        report.conflict_count(),
        report.error_count()
    )));
    summary.set_xalign(0.0);
    summary.set_wrap(true);
    // Keep the summary labels out of the focus/selection path. Otherwise the
    // selectable label can appear highlighted when the dialog opens.
    summary.set_selectable(false);
    content.append(&summary);

    let close = gtk::Button::with_label("Close");
    close.add_css_class("suggested-action");
    close.set_halign(gtk::Align::End);
    close.set_margin_top(6);
    content.append(&close);

    window.set_child(Some(&content));
    window.set_default_widget(Some(&close));

    let window_close = window.clone();
    close.connect_clicked(move |_| window_close.close());

    let window_key = window.clone();
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        if matches!(
            key,
            gtk::gdk::Key::Escape | gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter
        ) {
            window_key.close();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);

    window.present();
    let close_focus = close.clone();
    glib::timeout_add_local_once(Duration::from_millis(50), move || {
        close_focus.grab_focus();
    });
}

fn start_import(ui: Ui) {
    let media: Vec<ScannedMedia> = {
        let media = ui.media.borrow();
        let selected = ui.selected.borrow();
        let imported = ui.imported.borrow();
        media
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                selected.get(*index).copied().unwrap_or(false)
                    && !imported.get(*index).copied().unwrap_or(false)
            })
            .map(|(_, item)| item.clone())
            .collect()
    };
    if media.is_empty() {
        eprintln!("No files are marked for import.");
        return;
    }

    let config = ui.config.borrow().clone();
    let options = CopyOptions {
        photo_destination: config.photo_destination.clone(),
        video_destination: config.video_destination.clone(),
        photo_backup_destination: config.photo_backup_destination.clone(),
        video_backup_destination: config.video_backup_destination.clone(),
        verify: config.verify_copies,
        dry_run: false,
        conflict_resolution: config.conflict_resolution,
        backup_duplicate_overwrite: config.backup_duplicate_overwrite,
    };

    ui.import_stack.set_visible_child_name("progress");
    ui.import_progress.set_fraction(0.0);
    ui.import_progress.set_text(Some("0%"));
    ui.import_button.add_css_class("importing");
    set_busy(&ui, true);

    let (sender, receiver) = mpsc::channel::<ImportMessage>();
    thread::spawn(move || {
        let mut importer = Importer::new(options, config.naming);
        match StateDb::open_default() {
            Ok(state) => importer = importer.with_state(state, false),
            Err(error) => {
                let _ = sender.send(ImportMessage::Done(Err(format!(
                    "Could not open the import history: {error}"
                ))));
                return;
            }
        }
        let total = media.len();
        let mut processed = 0usize;
        let progress_sender = sender.clone();
        let result = importer.import_all_with_progress(&media, |event| {
            if matches!(
                event,
                ImportProgress::Imported(_)
                    | ImportProgress::Skipped(_)
                    | ImportProgress::Conflict(_)
                    | ImportProgress::Failed(_)
            ) {
                processed += 1;
                let _ = progress_sender.send(ImportMessage::Progress { processed, total });
            }
        });
        let _ = sender.send(ImportMessage::Done(Ok(result)));
    });

    poll_import(ui, receiver);
}

fn poll_import(ui: Ui, receiver: Receiver<ImportMessage>) {
    glib::timeout_add_local(Duration::from_millis(80), move || loop {
        match receiver.try_recv() {
            Ok(ImportMessage::Progress { processed, total }) => {
                let fraction = processed as f64 / total.max(1) as f64;
                ui.import_progress.set_fraction(fraction);
                ui.import_progress
                    .set_text(Some(&format!("{:.0}%", fraction * 100.0)));
            }
            Ok(ImportMessage::Done(Ok(report))) => {
                finish_import_button(&ui);
                set_busy(&ui, false);
                let errors = report.error_count();
                for imported_file in &report.imported {
                    if let Some(index) = ui
                        .media
                        .borrow()
                        .iter()
                        .position(|item| item.path == imported_file.source)
                    {
                        set_imported(&ui, index, true);
                        persist_mark(&ui, index, true);
                    }
                }
                for skipped_file in &report.skipped {
                    if let Some(index) = ui
                        .media
                        .borrow()
                        .iter()
                        .position(|item| item.path == skipped_file.source)
                    {
                        set_imported(&ui, index, true);
                        persist_mark(&ui, index, true);
                    }
                }
                if errors == 0 && ui.config.borrow().eject_after_import {
                    eject_source_device(&ui);
                }
                show_import_summary(&ui, &report);
                return glib::ControlFlow::Break;
            }
            Ok(ImportMessage::Done(Err(error))) => {
                finish_import_button(&ui);
                set_busy(&ui, false);
                eprintln!("Import failed: {error}");
                return glib::ControlFlow::Break;
            }
            Err(TryRecvError::Empty) => return glib::ControlFlow::Continue,
            Err(TryRecvError::Disconnected) => {
                finish_import_button(&ui);
                set_busy(&ui, false);
                eprintln!("Import worker stopped unexpectedly.");
                return glib::ControlFlow::Break;
            }
        }
    });
}

fn eject_source_device(ui: &Ui) {
    let source = PathBuf::from(ui.source.text().trim());
    for mount in gio::VolumeMonitor::get().mounts() {
        let Some(root) = mount.root().path() else {
            continue;
        };
        if source != root && !source.starts_with(&root) {
            continue;
        }
        mount.eject_with_operation(
            gio::MountUnmountFlags::NONE,
            None::<&gio::MountOperation>,
            None::<&gio::Cancellable>,
            |_| {},
        );
        return;
    }
}

fn set_busy(ui: &Ui, busy: bool) {
    ui.busy.set(busy);
    ui.scan_button.set_sensitive(!busy);
    ui.select_all_button
        .set_sensitive(!busy && !ui.media.borrow().is_empty());
    ui.deselect_button
        .set_sensitive(!busy && !ui.media.borrow().is_empty());
    update_import_sensitivity(ui);
    ui.source.set_sensitive(!busy);
    ui.devices
        .scan_button
        .set_sensitive(!busy && !ui.devices.devices.borrow().is_empty());
    ui.devices
        .dropdown
        .set_sensitive(!busy && !ui.devices.devices.borrow().is_empty());
    ui.devices.refresh_button.set_sensitive(!busy);
}

fn has_importable(ui: &Ui) -> bool {
    let selected = ui.selected.borrow();
    let imported = ui.imported.borrow();
    selected
        .iter()
        .zip(imported.iter())
        .any(|(selected, imported)| *selected && !*imported)
}

fn update_import_sensitivity(ui: &Ui) {
    ui.import_button
        .set_sensitive(!ui.busy.get() && has_importable(ui));
}

fn set_selected(ui: &Ui, index: usize, value: bool) {
    if let Some(selected) = ui.selected.borrow_mut().get_mut(index) {
        *selected = value;
    }
    ui.updating_checks.set(true);
    if let Some(check) = ui.list_checks.borrow().get(index) {
        check.set_active(value);
    }
    if let Some(check) = ui.grid_checks.borrow().get(index) {
        check.set_active(value);
    }
    ui.updating_checks.set(false);
    update_import_sensitivity(ui);
    update_count_label(ui);
}

fn set_imported(ui: &Ui, index: usize, value: bool) {
    if let Some(imported) = ui.imported.borrow_mut().get_mut(index) {
        *imported = value;
    }
    if value {
        if let Some(selected) = ui.selected.borrow_mut().get_mut(index) {
            *selected = false;
        }
    }
    ui.updating_checks.set(true);
    let active = !value && ui.selected.borrow().get(index).copied().unwrap_or(false);
    if let Some(check) = ui.list_checks.borrow().get(index) {
        check.set_active(active);
    }
    if let Some(check) = ui.grid_checks.borrow().get(index) {
        check.set_active(active);
    }
    ui.updating_checks.set(false);
    for widget in [
        ui.list_widgets.borrow().get(index).cloned(),
        ui.grid_widgets.borrow().get(index).cloned(),
    ]
    .into_iter()
    .flatten()
    {
        if value {
            widget.add_css_class("media-imported");
        } else {
            widget.remove_css_class("media-imported");
        }
    }
    update_import_sensitivity(ui);
    update_count_label(ui);
}

fn persist_mark(ui: &Ui, index: usize, value: bool) {
    let Some(item) = ui.media.borrow().get(index).cloned() else {
        return;
    };
    let result = StateDb::open_default().and_then(|state| {
        if value {
            state.mark_imported(&item.path, item.size)
        } else {
            state.unmark_imported(&item.path)
        }
    });
    if let Err(error) = result {
        eprintln!("Could not save import mark: {error}");
    }
}

fn set_imported_persistent(ui: &Ui, index: usize, value: bool) {
    set_imported(ui, index, value);
    persist_mark(ui, index, value);
}

fn context_targets(ui: &Ui, index: usize) -> Vec<usize> {
    let highlighted = ui.highlighted.borrow();
    if highlighted.get(index).copied().unwrap_or(false) {
        highlighted
            .iter()
            .enumerate()
            .filter(|(_, highlighted)| **highlighted)
            .map(|(index, _)| index)
            .collect()
    } else {
        vec![index]
    }
}

fn set_highlight(ui: &Ui, index: usize, value: bool) {
    if let Some(highlighted) = ui.highlighted.borrow_mut().get_mut(index) {
        *highlighted = value;
    }
    for widget in [
        ui.list_widgets.borrow().get(index).cloned(),
        ui.grid_widgets.borrow().get(index).cloned(),
    ]
    .into_iter()
    .flatten()
    {
        if value {
            widget.add_css_class("media-selected");
        } else {
            widget.remove_css_class("media-selected");
        }
    }
}

fn select_only(ui: &Ui, index: usize) {
    let previous: Vec<usize> = ui
        .highlighted
        .borrow()
        .iter()
        .enumerate()
        .filter_map(|(position, highlighted)| highlighted.then_some(position))
        .collect();
    for position in previous {
        set_highlight(ui, position, false);
    }
    set_highlight(ui, index, true);
    ui.last_selected.set(Some(index));
}

fn select_range(ui: &Ui, from: usize, to: usize) {
    let start = from.min(to);
    let end = from.max(to);
    for index in start..=end {
        set_highlight(ui, index, true);
    }
    ui.last_selected.set(Some(to));
}

fn make_check(ui: &Ui, index: usize) -> gtk::CheckButton {
    let check = gtk::CheckButton::new();
    let active = ui.selected.borrow().get(index).copied().unwrap_or(true)
        && !ui.imported.borrow().get(index).copied().unwrap_or(false);
    check.set_active(active);
    check.set_tooltip_text(Some("Include this file in the import"));
    check.set_valign(gtk::Align::Center);
    let ui = ui.clone();
    check.connect_toggled(move |button| {
        if ui.updating_checks.get() {
            return;
        }
        let active = button.is_active();
        ui.last_selected.set(Some(index));
        let targets: Vec<usize> = if ui.highlighted.borrow().get(index).copied().unwrap_or(false) {
            ui.highlighted
                .borrow()
                .iter()
                .enumerate()
                .filter_map(|(position, highlighted)| highlighted.then_some(position))
                .collect()
        } else {
            vec![index]
        };
        let mut unmarked = Vec::new();
        ui.updating_checks.set(true);
        for target in &targets {
            if let Some(selected) = ui.selected.borrow_mut().get_mut(*target) {
                *selected = active;
            }
            if active {
                let was_imported = ui.imported.borrow().get(*target).copied().unwrap_or(false);
                if was_imported {
                    unmarked.push(*target);
                }
                if let Some(imported) = ui.imported.borrow_mut().get_mut(*target) {
                    *imported = false;
                }
                for widget in [
                    ui.list_widgets.borrow().get(*target).cloned(),
                    ui.grid_widgets.borrow().get(*target).cloned(),
                ]
                .into_iter()
                .flatten()
                {
                    widget.remove_css_class("media-imported");
                }
            }
            if let Some(check) = ui.list_checks.borrow().get(*target) {
                check.set_active(active);
            }
            if let Some(check) = ui.grid_checks.borrow().get(*target) {
                check.set_active(active);
            }
        }
        ui.updating_checks.set(false);
        for target in unmarked {
            persist_mark(&ui, target, false);
        }
        update_import_sensitivity(&ui);
        update_count_label(&ui);
    });
    check
}

fn click_hits_check(widget: &gtk::Widget, x: f64, y: f64) -> bool {
    let mut target = widget.pick(x, y, gtk::PickFlags::DEFAULT);
    while let Some(widget) = target {
        if widget.is::<gtk::CheckButton>() {
            return true;
        }
        target = widget.parent();
    }
    false
}

fn attach_range_selection<W: IsA<gtk::Widget>>(widget: &W, ui: &Ui, index: usize) {
    let gesture = gtk::GestureClick::new();
    gesture.set_button(1);
    gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
    let ui = ui.clone();
    let widget = widget.clone().upcast::<gtk::Widget>();
    let click_widget = widget.clone();
    gesture.connect_pressed(move |gesture, _, x, y| {
        let shift = gesture
            .current_event_state()
            .contains(gtk::gdk::ModifierType::SHIFT_MASK);
        if click_hits_check(&click_widget, x, y) && !shift {
            ui.last_selected.set(Some(index));
            return;
        }
        if shift {
            if let Some(anchor) = ui.last_selected.get() {
                select_range(&ui, anchor, index);
            } else {
                select_only(&ui, index);
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
        } else {
            select_only(&ui, index);
        }
    });
    widget.add_controller(gesture);
}

fn menu_item_button(label: &str) -> gtk::Button {
    let button = gtk::Button::new();
    let text = gtk::Label::new(Some(label));
    text.set_halign(gtk::Align::Start);
    text.set_xalign(0.0);
    text.set_hexpand(true);
    text.set_ellipsize(gtk::pango::EllipsizeMode::End);
    button.set_child(Some(&text));
    button.set_halign(gtk::Align::Fill);
    button.add_css_class("flat");
    button.add_css_class("context-menu-item");
    button
}

fn attach_context_menu<W: IsA<gtk::Widget>>(widget: &W, ui: &Ui, index: usize) {
    let widget = widget.clone().upcast::<gtk::Widget>();
    let popover_widget = widget.clone();
    let gesture = gtk::GestureClick::new();
    gesture.set_button(3);
    gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
    gesture.set_exclusive(true);
    let ui = ui.clone();
    gesture.connect_released(move |gesture, _, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        let popover = gtk::Popover::new();
        popover.set_parent(&popover_widget);
        popover.set_has_arrow(false);
        popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));

        let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
        content.set_size_request(230, -1);
        content.set_margin_top(6);
        content.set_margin_bottom(6);
        content.set_margin_start(6);
        content.set_margin_end(6);

        let imported = menu_item_button("Mark as already imported");
        let ui_imported = ui.clone();
        let popover_imported = popover.clone();
        imported.connect_clicked(move |_| {
            for target in context_targets(&ui_imported, index) {
                set_imported_persistent(&ui_imported, target, true);
            }
            popover_imported.popdown();
        });
        content.append(&imported);

        let not_imported = menu_item_button("Mark as not imported");
        let ui_not_imported = ui.clone();
        let popover_not_imported = popover.clone();
        not_imported.connect_clicked(move |_| {
            for target in context_targets(&ui_not_imported, index) {
                set_imported_persistent(&ui_not_imported, target, false);
                set_selected(&ui_not_imported, target, true);
            }
            popover_not_imported.popdown();
        });
        content.append(&not_imported);

        popover.set_child(Some(&content));
        popover.connect_closed(|popover| popover.unparent());
        popover.popup();
    });
    widget.add_controller(gesture);
}

fn media_row(
    media: &ScannedMedia,
    index: usize,
    ui: &Ui,
) -> (gtk::ListBoxRow, gtk::Image, gtk::Label, gtk::CheckButton) {
    let row = gtk::ListBoxRow::new();
    row.set_activatable(false);
    row.set_tooltip_text(Some(&media.path.to_string_lossy()));

    let content = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    content.set_margin_top(10);
    content.set_margin_bottom(10);
    content.set_margin_start(8);
    content.set_margin_end(8);

    let check = make_check(ui, index);
    content.append(&check);

    let icon = media_icon(media, 24);
    let icon_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    icon_box.add_css_class("media-icon");
    icon_box.set_valign(gtk::Align::Center);
    icon_box.append(&icon);
    content.append(&icon_box);

    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    let title = gtk::Label::new(Some(
        media
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Unnamed file"),
    ));
    title.add_css_class("media-title");
    title.set_halign(gtk::Align::Start);
    title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let detail = gtk::Label::new(Some(&format!(
        "{} · {}",
        match media.kind {
            MediaKind::Photo => "Photo",
            MediaKind::Video => "Video",
        },
        format_size(media.size)
    )));
    detail.add_css_class("media-meta");
    detail.set_halign(gtk::Align::Start);
    detail.set_ellipsize(gtk::pango::EllipsizeMode::End);
    text.append(&title);
    text.append(&detail);
    content.append(&text);

    if let Some(xmp) = &media.xmp {
        let badge = gtk::Label::new(Some(&format!("XMP · {:?}", xmp.style)));
        badge.add_css_class("xmp-badge");
        badge.set_valign(gtk::Align::Center);
        content.append(&badge);
    }

    let size = gtk::Label::new(Some(&format_size(media.size)));
    size.add_css_class("dim-label");
    size.add_css_class("caption");
    size.set_valign(gtk::Align::Center);
    content.append(&size);

    row.set_child(Some(&content));
    attach_context_menu(&row, ui, index);
    attach_range_selection(&row, ui, index);
    (row, icon, detail, check)
}

fn media_icon(media: &ScannedMedia, size: i32) -> gtk::Image {
    let icon = gtk::Image::from_icon_name(match media.kind {
        MediaKind::Photo => "camera-photo-symbolic",
        MediaKind::Video => "video-x-generic-symbolic",
    });
    icon.set_pixel_size(size);
    icon
}

fn media_card(
    media: &ScannedMedia,
    index: usize,
    ui: &Ui,
) -> (gtk::Box, gtk::Image, gtk::CheckButton) {
    let density = ui.grid_density.get();
    let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    card.add_css_class("media-card");
    card.set_tooltip_text(Some(&media.path.to_string_lossy()));
    card.add_css_class(match density {
        GridDensity::Compact => "density-compact",
        GridDensity::Normal => "density-normal",
        GridDensity::Large => "density-large",
    });
    card.set_size_request(density.card_width(), -1);
    // Fill the FlowBox cell so columns are distributed evenly across the
    // available width instead of leaving a gap at the right edge.
    card.set_halign(gtk::Align::Fill);
    card.set_hexpand(true);
    card.set_valign(gtk::Align::Start);

    let icon = media_icon(media, density.thumbnail_size() as i32);
    let icon_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    icon_box.add_css_class("grid-icon");
    icon_box.set_halign(gtk::Align::Center);
    icon_box.append(&icon);
    card.append(&icon_box);

    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let check = make_check(ui, index);
    footer.append(&check);
    let title = gtk::Label::new(Some(
        media
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Unnamed file"),
    ));
    title.add_css_class("media-title");
    // Fill the footer, but keep the natural request capped below so a long
    // filename cannot widen the card or change the column count.
    title.set_halign(gtk::Align::Fill);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    // Cap the label's natural width so long filenames cannot make a card
    // request more room than its grid cell. The sizes stay below the
    // thumbnail width, which determines the card's natural width.
    title.set_max_width_chars(match density {
        GridDensity::Compact => 12,
        GridDensity::Normal => 18,
        GridDensity::Large => 26,
    });
    footer.append(&title);
    card.append(&footer);

    attach_context_menu(&card, ui, index);
    attach_range_selection(&card, ui, index);
    (card, icon, check)
}

fn update_count_label(ui: &Ui) {
    let media = ui.media.borrow();
    let selected = ui.selected.borrow();
    let imported = ui.imported.borrow();
    let photos = media
        .iter()
        .filter(|item| item.kind == MediaKind::Photo)
        .count();
    let videos = media.len().saturating_sub(photos);
    let marked = media
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            selected.get(*index).copied().unwrap_or(false)
                && !imported.get(*index).copied().unwrap_or(false)
        })
        .count();
    let text = if media.is_empty() {
        "0 items".to_owned()
    } else {
        format!(
            "{} · {} · {} to import",
            item_count(photos, "photo"),
            item_count(videos, "video"),
            marked
        )
    };
    ui.count_label.set_text(&text);
    ui.count_label.set_tooltip_text(Some(&text));
}

fn item_count(count: usize, singular: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {singular}s")
    }
}

fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_columns_follow_available_width() {
        assert_eq!(grid_columns_for_width(746, GridDensity::Large), 2);
        assert_eq!(grid_columns_for_width(1180, GridDensity::Normal), 4);
        assert_eq!(grid_columns_for_width(1600, GridDensity::Large), 4);
        assert_eq!(grid_columns_for_width(1600, GridDensity::Compact), 9);
    }

    #[test]
    fn grid_columns_have_safe_bounds() {
        // Before the first allocation, use the fallback width.
        assert_eq!(grid_columns_for_width(0, GridDensity::Large), 2);
        // Very narrow windows still show one column.
        assert_eq!(grid_columns_for_width(120, GridDensity::Large), 1);
        // Extremely wide windows are capped.
        assert_eq!(
            grid_columns_for_width(100_000, GridDensity::Compact),
            MAX_GRID_COLUMNS as usize
        );
    }

    #[test]
    fn grid_columns_increase_at_card_boundaries() {
        // Five large cards plus the four gaps fit from 1758 px upward.
        assert_eq!(grid_columns_for_width(1757, GridDensity::Large), 4);
        assert_eq!(grid_columns_for_width(1758, GridDensity::Large), 5);
        // Eight compact cards plus the seven gaps fit from 1412 px upward.
        assert_eq!(grid_columns_for_width(1411, GridDensity::Compact), 7);
        assert_eq!(grid_columns_for_width(1412, GridDensity::Compact), 8);
    }

    #[test]
    fn density_slider_runs_from_low_to_high() {
        assert_eq!(density_index(GridDensity::Large), 0);
        assert_eq!(density_index(GridDensity::Normal), 1);
        assert_eq!(density_index(GridDensity::Compact), 2);
        for density in [
            GridDensity::Large,
            GridDensity::Normal,
            GridDensity::Compact,
        ] {
            assert_eq!(density_from_index(density_index(density)), density);
        }
    }

    #[test]
    fn custom_accent_palette_is_derived_from_the_chosen_color() {
        assert_eq!(normalize_hex("#ABC").as_deref(), Some("#aabbcc"));
        assert_eq!(normalize_hex("336699").as_deref(), Some("#336699"));
        assert!(normalize_hex("not-a-color").is_none());

        let (base, hover, active, foreground) = accent_palette(AccentColor::Custom, "#336699");
        assert_eq!(base, "#336699");
        assert_ne!(hover, base);
        assert_ne!(active, base);
        assert_eq!(foreground, "#ffffff");

        let (_, _, _, light_foreground) = accent_palette(AccentColor::Custom, "#ffee88");
        assert_eq!(light_foreground, "#1f1f1f");
    }
}
