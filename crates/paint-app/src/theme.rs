use gtk::gdk;
use gtk::prelude::*;

use crate::config::ThemeMode;

/// Minimal semantic CSS that adapts cleanly to any Linux GTK4 theme
/// (GNOME Adwaita, KDE Breeze-GTK, Hyprland/Omarchy, XFCE, Cinnamon, COSMIC).
const ADAPTIVE_CSS: &str = r#"
.ribbon-tabs {
    padding: 2px 10px 0 10px;
    border-bottom: 1px solid alpha(currentColor, 0.12);
    background-color: @window_bg_color;
}

.ribbon-tab-btn {
    border-radius: 6px 6px 0 0;
    padding: 4px 14px;
    min-height: 26px;
    border-bottom: 2px solid transparent;
    background: transparent;
}

.ribbon-tab-btn:checked {
    border-bottom: 2px solid @accent_bg_color;
    font-weight: 600;
}

.ribbon-bar {
    background-color: @window_bg_color;
    border-bottom: 1px solid alpha(currentColor, 0.14);
}

.ribbon-group {
    padding: 4px 8px 2px 8px;
    border-right: 1px solid alpha(currentColor, 0.12);
}

.ribbon-group-caption {
    font-size: 11px;
    opacity: 0.72;
    margin-top: 2px;
}

.ribbon-tool-btn {
    padding: 3px;
    min-width: 26px;
    min-height: 26px;
    border-radius: 6px;
}

.ribbon-tool-btn:checked {
    background-color: alpha(@accent_bg_color, 0.24);
    box-shadow: inset 0 0 0 1px @accent_bg_color;
}

.ribbon-large-btn {
    padding: 4px 8px;
    min-height: 62px;
    border-radius: 6px;
}

.ribbon-large-btn:checked {
    background-color: alpha(@accent_bg_color, 0.24);
    box-shadow: inset 0 0 0 1px @accent_bg_color;
}

.swatch-btn {
    padding: 1px;
    min-width: 20px;
    min-height: 20px;
    border-radius: 4px;
    border: 1px solid alpha(currentColor, 0.25);
}

.swatch-btn:hover {
    border-color: @accent_bg_color;
}

.color-slot-btn {
    padding: 4px 6px;
    min-height: 62px;
    border-radius: 6px;
}

.color-slot-btn:checked {
    background-color: alpha(@accent_bg_color, 0.22);
    box-shadow: inset 0 0 0 1px @accent_bg_color;
}

.workspace-bg {
    background-color: shade(@window_bg_color, 0.90);
}

.statusbar {
    padding: 2px 10px;
    min-height: 28px;
    border-top: 1px solid alpha(currentColor, 0.12);
    background-color: @window_bg_color;
    font-size: 12px;
}

.resize-badge {
    background-color: @accent_bg_color;
    color: @accent_fg_color;
    padding: 3px 10px;
    border-radius: 6px;
    font-weight: 600;
    font-size: 12px;
}

.text-overlay-box {
    border: 1px dashed @accent_bg_color;
}

.text-overlay-transparent textview,
.text-overlay-transparent textview text {
    background-color: transparent;
}
"#;

pub fn install_css() {
    if let Some(display) = gdk::Display::default() {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(ADAPTIVE_CSS);
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

pub fn apply_theme_mode(mode: ThemeMode) {
    if let Some(settings) = gtk::Settings::default() {
        match mode {
            ThemeMode::System => {
                // Reset override so GTK4 follows xdg-desktop-portal / DE preference
                settings.reset_property("gtk-application-prefer-dark-theme");
            }
            ThemeMode::Dark => {
                settings.set_gtk_application_prefer_dark_theme(true);
            }
            ThemeMode::Light => {
                settings.set_gtk_application_prefer_dark_theme(false);
            }
        }
    }
}

/// Best-effort detection of whether the current GTK theme renders dark surfaces,
/// used to pick contrasting stroke colors for custom SVG ribbon glyphs and rulers.
pub fn is_dark_theme(widget: &impl IsA<gtk::Widget>) -> bool {
    let fg = widget.color();
    let lum = 0.2126 * fg.red() + 0.7152 * fg.green() + 0.0722 * fg.blue();
    lum > 0.5
}
