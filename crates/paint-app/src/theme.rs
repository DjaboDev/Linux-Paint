use std::cell::RefCell;

use gtk::gdk;
use gtk::prelude::*;

use crate::config::ThemeMode;

/// Shared Fluent Dark & Light CSS inspired by Windows 11 MS Paint.
/// Automatically switches between Fluent Dark and Fluent Light following System/Dark/Light mode.
const BASE_CSS: &str = r#"
.paint-headerbar {
    min-height: 36px;
    padding: 0 8px;
    box-shadow: none;
    border-bottom: none;
}

.paint-title-text {
    font-size: 12.5px;
    font-weight: 500;
}

.paint-menubar {
    padding: 2px 10px 3px 10px;
    min-height: 32px;
}

.paint-menu-btn,
.paint-menu-btn > button {
    padding: 3px 10px;
    min-height: 26px;
    border-radius: 5px;
    font-size: 13px;
    font-weight: 400;
}

.paint-quick-btn {
    padding: 4px 7px;
    min-height: 26px;
    min-width: 28px;
    border-radius: 5px;
}

.ribbon-bar {
    padding: 2px 6px;
}

.ribbon-group {
    padding: 4px 10px 3px 10px;
}

.ribbon-group:last-child {
    border-right: none;
}

.ribbon-group-caption {
    font-size: 10.5px;
    opacity: 0.72;
    margin-top: 3px;
}

.ribbon-small-btn,
.ribbon-small-btn > button {
    padding: 2px 7px;
    min-height: 24px;
    min-width: 24px;
    border-radius: 5px;
    font-size: 12px;
}

.ribbon-arrow-btn,
.ribbon-arrow-btn > button {
    padding: 0 4px;
    min-height: 15px;
    min-width: 26px;
    border-radius: 4px;
}

.ribbon-tool-btn {
    padding: 3px;
    min-width: 26px;
    min-height: 26px;
    border-radius: 6px;
}

.ribbon-tool-btn-lg {
    padding: 5px;
    min-width: 30px;
    min-height: 30px;
    border-radius: 6px;
}

.ribbon-icon-split {
    padding: 4px 8px;
    min-width: 42px;
    min-height: 36px;
    border-radius: 6px;
}

.ribbon-large-btn,
.ribbon-large-btn > button {
    padding: 5px 10px;
    min-height: 54px;
    min-width: 48px;
    border-radius: 7px;
    font-size: 11.5px;
}

.fluent-layers-btn {
    padding: 6px 12px;
    min-width: 44px;
    min-height: 44px;
    border-radius: 8px;
}

.swatch-circle-btn {
    padding: 2px;
    min-width: 22px;
    min-height: 22px;
    border-radius: 999px;
    border: 1.5px solid transparent;
}

.color-circle-slot {
    padding: 2px;
    min-width: 30px;
    min-height: 30px;
    border-radius: 999px;
    border: 2px solid transparent;
}

.statusbar {
    padding: 2px 12px;
    min-height: 30px;
    font-size: 11.5px;
}

.statusbar button {
    min-height: 22px;
    min-width: 22px;
    padding: 0 5px;
    border-radius: 5px;
}

.fluent-zoom-scale trough {
    min-height: 4px;
    border-radius: 999px;
}

.fluent-zoom-scale highlight {
    border-radius: 999px;
}

.fluent-zoom-scale slider {
    min-width: 14px;
    min-height: 14px;
    border-radius: 999px;
    margin: -5px 0;
}

.resize-badge {
    padding: 3px 10px;
    border-radius: 6px;
    font-weight: 600;
    font-size: 12px;
}

.text-overlay-box {
    border: 1.5px dashed #60cdff;
    border-radius: 2px;
    padding: 0;
}

.text-overlay-grip {
    min-height: 14px;
    background-color: rgba(96, 205, 255, 0.24);
    border-bottom: 1px dashed rgba(96, 205, 255, 0.70);
}

.text-overlay-grip-dots {
    font-size: 11px;
    line-height: 1;
    opacity: 0.85;
    padding: 0;
    margin: 0;
}

.text-overlay-resize {
    min-width: 10px;
    min-height: 10px;
    background-color: #60cdff;
    border: 1px solid #ffffff;
    border-radius: 1px;
}

textview.paint-text-view,
textview.paint-text-view > text {
    background-image: none;
    box-shadow: none;
}

.layers-floating-card {
    border-radius: 10px;
    padding: 8px 6px;
    margin: 14px 14px 14px 6px;
}

.layers-add-btn {
    min-width: 30px;
    min-height: 30px;
    border-radius: 999px;
    padding: 2px;
}

.layer-card-btn {
    border-radius: 8px;
    padding: 3px;
    border: 2px solid transparent;
}

.layer-thumb {
    border-radius: 5px;
}

.layer-card-badge {
    font-size: 10px;
    opacity: 0.78;
}

.layer-card-menu-btn {
    padding: 2px;
    min-width: 18px;
    min-height: 18px;
    border-radius: 5px;
    background-color: rgba(24, 27, 34, 0.62);
    color: #f0f4fa;
}

.layer-card-menu-btn:hover {
    background-color: rgba(24, 27, 34, 0.88);
}

.about-title {
    font-size: 22px;
    font-weight: 800;
}

.about-badge {
    border-radius: 999px;
    padding: 2px 10px;
    font-size: 11.5px;
    font-weight: 700;
}

.about-card {
    border-radius: 10px;
    padding: 12px 14px;
}
"#;

const FLUENT_DARK_CSS: &str = r#"
window.paint-window {
    background-color: #1c1f26;
    color: #f3f4f6;
}

.paint-headerbar,
.paint-menubar {
    background-color: #20232a;
    color: #eef1f6;
}

.paint-menubar {
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
}

.ribbon-bar {
    background-color: #272b33;
    border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    color: #eef1f6;
}

.ribbon-group {
    border-right: 1px solid rgba(255, 255, 255, 0.08);
}

.paint-menu-btn:hover,
.paint-menu-btn > button:hover,
.paint-quick-btn:hover,
.ribbon-tool-btn:hover,
.ribbon-tool-btn-lg:hover,
.ribbon-icon-split:hover,
.ribbon-large-btn:hover,
.ribbon-large-btn > button:hover,
.ribbon-small-btn:hover,
.ribbon-small-btn > button:hover,
.ribbon-arrow-btn:hover,
.ribbon-arrow-btn > button:hover,
.fluent-layers-btn:hover {
    background-color: rgba(255, 255, 255, 0.08);
}

.ribbon-tool-btn:checked,
.ribbon-tool-btn-lg:checked,
.ribbon-icon-split:checked,
.ribbon-large-btn:checked,
.ribbon-large-btn > button:checked {
    background-color: rgba(96, 205, 255, 0.16);
    box-shadow: inset 0 0 0 1px rgba(96, 205, 255, 0.72);
}

.fluent-layers-btn {
    border: 1px solid rgba(255, 255, 255, 0.10);
    background-color: rgba(255, 255, 255, 0.03);
}

.fluent-layers-btn:checked {
    background-color: rgba(96, 205, 255, 0.16);
    border-color: #60cdff;
}

.color-circle-slot:checked {
    border-color: #60cdff;
    background-color: rgba(96, 205, 255, 0.14);
}

.swatch-circle-btn:hover {
    border-color: rgba(255, 255, 255, 0.55);
}

.workspace-bg {
    background-color: #1c1f26;
}

.statusbar {
    background-color: #20232a;
    border-top: 1px solid rgba(255, 255, 255, 0.07);
    color: #c8ceda;
}

.fluent-zoom-scale trough {
    background-color: rgba(255, 255, 255, 0.16);
}

.fluent-zoom-scale highlight {
    background-color: #60cdff;
}

.fluent-zoom-scale slider {
    background-color: #60cdff;
    border: 2px solid #2b303b;
}

.resize-badge {
    background-color: #60cdff;
    color: #0e141b;
}

.layers-floating-card {
    background-color: #252932;
    border: 1px solid rgba(255, 255, 255, 0.09);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.42);
}

.layers-add-btn {
    background-color: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(255, 255, 255, 0.10);
}

.layers-add-btn:hover {
    background-color: rgba(96, 205, 255, 0.16);
    border-color: rgba(96, 205, 255, 0.6);
}

.layer-card-btn {
    background-color: rgba(255, 255, 255, 0.03);
}

.layer-card-btn:hover {
    background-color: rgba(255, 255, 255, 0.08);
}

.layer-card-active {
    border-color: #60cdff;
    background-color: rgba(96, 205, 255, 0.14);
}

.about-badge {
    background-color: rgba(96, 205, 255, 0.18);
    color: #8ee0ff;
    border: 1px solid rgba(96, 205, 255, 0.50);
}

.about-card {
    background-color: rgba(255, 255, 255, 0.04);
    border: 1px solid rgba(255, 255, 255, 0.09);
}
"#;

const FLUENT_LIGHT_CSS: &str = r#"
window.paint-window {
    background-color: #eaedf3;
    color: #1a1d24;
}

.paint-headerbar,
.paint-menubar {
    background-color: #f3f5f9;
    color: #1a1d24;
}

.paint-menubar {
    border-bottom: 1px solid rgba(0, 0, 0, 0.07);
}

.ribbon-bar {
    background-color: #f9fafc;
    border-bottom: 1px solid rgba(0, 0, 0, 0.09);
    color: #1a1d24;
}

.ribbon-group {
    border-right: 1px solid rgba(0, 0, 0, 0.09);
}

.paint-menu-btn:hover,
.paint-menu-btn > button:hover,
.paint-quick-btn:hover,
.ribbon-tool-btn:hover,
.ribbon-tool-btn-lg:hover,
.ribbon-icon-split:hover,
.ribbon-large-btn:hover,
.ribbon-large-btn > button:hover,
.ribbon-small-btn:hover,
.ribbon-small-btn > button:hover,
.ribbon-arrow-btn:hover,
.ribbon-arrow-btn > button:hover,
.fluent-layers-btn:hover {
    background-color: rgba(0, 0, 0, 0.06);
}

.ribbon-tool-btn:checked,
.ribbon-tool-btn-lg:checked,
.ribbon-icon-split:checked,
.ribbon-large-btn:checked,
.ribbon-large-btn > button:checked {
    background-color: rgba(0, 103, 192, 0.12);
    box-shadow: inset 0 0 0 1px rgba(0, 103, 192, 0.72);
}

.fluent-layers-btn {
    border: 1px solid rgba(0, 0, 0, 0.10);
    background-color: rgba(0, 0, 0, 0.02);
}

.fluent-layers-btn:checked {
    background-color: rgba(0, 103, 192, 0.12);
    border-color: #0067c0;
}

.color-circle-slot:checked {
    border-color: #0067c0;
    background-color: rgba(0, 103, 192, 0.10);
}

.swatch-circle-btn:hover {
    border-color: rgba(0, 0, 0, 0.45);
}

.workspace-bg {
    background-color: #eaedf3;
}

.statusbar {
    background-color: #f3f5f9;
    border-top: 1px solid rgba(0, 0, 0, 0.08);
    color: #3f4756;
}

.fluent-zoom-scale trough {
    background-color: rgba(0, 0, 0, 0.16);
}

.fluent-zoom-scale highlight {
    background-color: #0067c0;
}

.fluent-zoom-scale slider {
    background-color: #0067c0;
    border: 2px solid #ffffff;
}

.resize-badge {
    background-color: #0067c0;
    color: #ffffff;
}

.layers-floating-card {
    background-color: #ffffff;
    border: 1px solid rgba(0, 0, 0, 0.10);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.14);
}

.layers-add-btn {
    background-color: rgba(0, 0, 0, 0.04);
    border: 1px solid rgba(0, 0, 0, 0.10);
}

.layers-add-btn:hover {
    background-color: rgba(0, 103, 192, 0.10);
    border-color: rgba(0, 103, 192, 0.55);
}

.layer-card-btn {
    background-color: rgba(0, 0, 0, 0.02);
}

.layer-card-btn:hover {
    background-color: rgba(0, 0, 0, 0.06);
}

.layer-card-active {
    border-color: #0067c0;
    background-color: rgba(0, 103, 192, 0.10);
}

.about-badge {
    background-color: rgba(0, 103, 192, 0.12);
    color: #005299;
    border: 1px solid rgba(0, 103, 192, 0.40);
}

.about-card {
    background-color: rgba(0, 0, 0, 0.03);
    border: 1px solid rgba(0, 0, 0, 0.08);
}
"#;

thread_local! {
    static THEME_PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
}

pub fn install_css() {
    if let Some(display) = gdk::Display::default() {
        let base = gtk::CssProvider::new();
        base.load_from_string(BASE_CSS);
        gtk::style_context_add_provider_for_display(
            &display,
            &base,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        let palette = gtk::CssProvider::new();
        palette.load_from_string(FLUENT_DARK_CSS);
        gtk::style_context_add_provider_for_display(
            &display,
            &palette,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );
        THEME_PROVIDER.with(|slot| *slot.borrow_mut() = Some(palette));
    }
}

/// Switches the active Fluent Dark/Light CSS layer to match `dark`.
pub fn sync_fluent_palette(dark: bool) {
    THEME_PROVIDER.with(|slot| {
        if let Some(provider) = slot.borrow().as_ref() {
            provider.load_from_string(if dark {
                FLUENT_DARK_CSS
            } else {
                FLUENT_LIGHT_CSS
            });
        }
    });
}

pub fn apply_theme_mode(mode: ThemeMode) {
    if let Some(settings) = gtk::Settings::default() {
        match mode {
            ThemeMode::System => {
                settings.reset_property("gtk-application-prefer-dark-theme");
            }
            ThemeMode::Dark => {
                settings.set_gtk_application_prefer_dark_theme(true);
                sync_fluent_palette(true);
            }
            ThemeMode::Light => {
                settings.set_gtk_application_prefer_dark_theme(false);
                sync_fluent_palette(false);
            }
        }
    }
}

/// Best-effort detection of whether the current GTK theme renders dark surfaces,
/// used to pick contrasting stroke colors for custom SVG glyphs, rulers, and Fluent palette.
pub fn is_dark_theme(widget: &impl IsA<gtk::Widget>) -> bool {
    let fg = widget.color();
    let lum = 0.2126 * fg.red() + 0.7152 * fg.green() + 0.0722 * fg.blue();
    lum > 0.5
}
