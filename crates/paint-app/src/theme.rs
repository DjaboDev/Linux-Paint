use gtk::gdk;
use gtk::prelude::*;

use crate::config::ThemeMode;

/// Universal GTK4 semantic CSS that adapts cleanly to any Linux GTK4 theme
/// (GNOME Adwaita/Default, KDE Breeze-GTK, Hyprland/Omarchy, XFCE, Cinnamon, COSMIC)
/// without depending on Libadwaita-only color variables.
const ADAPTIVE_CSS: &str = r#"
.ribbon-tabs {
    padding: 2px 10px 0 10px;
    border-bottom: 1px solid alpha(currentColor, 0.12);
    background-color: @theme_bg_color;
}

.ribbon-tab-btn {
    border-radius: 6px 6px 0 0;
    padding: 3px 14px;
    min-height: 24px;
    border: none;
    border-bottom: 2px solid transparent;
    background: transparent;
    box-shadow: none;
    font-size: 12.5px;
}

.ribbon-tab-btn:hover {
    background-color: alpha(currentColor, 0.06);
}

.ribbon-tab-btn:checked {
    border-bottom: 2px solid @theme_selected_bg_color;
    background-color: alpha(currentColor, 0.06);
    font-weight: 600;
}

.ribbon-bar {
    background-color: @theme_bg_color;
    border-bottom: 1px solid alpha(currentColor, 0.14);
}

.ribbon-group {
    padding: 4px 8px 3px 8px;
    border-right: 1px solid alpha(currentColor, 0.12);
}

.ribbon-group:last-child {
    border-right: none;
}

.ribbon-group-caption {
    font-size: 10.5px;
    opacity: 0.68;
    margin-top: 2px;
}

.ribbon-small-btn,
.ribbon-small-btn > button {
    padding: 1px 6px;
    min-height: 22px;
    min-width: 22px;
    border-radius: 5px;
    font-size: 12px;
}

.ribbon-arrow-btn,
.ribbon-arrow-btn > button {
    padding: 0 4px;
    min-height: 16px;
    min-width: 26px;
    border-radius: 4px;
}

.ribbon-tool-btn {
    padding: 2px;
    min-width: 24px;
    min-height: 24px;
    border-radius: 5px;
}

.ribbon-tool-btn-lg {
    padding: 4px;
    min-width: 28px;
    min-height: 28px;
    border-radius: 5px;
}

.ribbon-brush-btn {
    padding: 4px 8px;
    min-width: 44px;
    min-height: 44px;
    border-radius: 6px;
}

.ribbon-select-btn {
    padding: 3px 6px;
    min-width: 48px;
    min-height: 44px;
    border-radius: 6px;
    font-size: 11.5px;
}

.ribbon-large-btn,
.ribbon-large-btn > button {
    padding: 4px 8px;
    min-height: 60px;
    min-width: 46px;
    border-radius: 6px;
    font-size: 11.5px;
}

.ribbon-tool-btn:hover,
.ribbon-tool-btn-lg:hover,
.ribbon-brush-btn:hover,
.ribbon-select-btn:hover,
.ribbon-large-btn:hover,
.ribbon-large-btn > button:hover,
.ribbon-small-btn:hover,
.ribbon-small-btn > button:hover,
.ribbon-arrow-btn:hover,
.ribbon-arrow-btn > button:hover,
.color-slot-btn:hover {
    background-color: alpha(currentColor, 0.08);
}

.ribbon-tool-btn:checked,
.ribbon-tool-btn-lg:checked,
.ribbon-brush-btn:checked,
.ribbon-select-btn:checked,
.ribbon-large-btn:checked,
.ribbon-large-btn > button:checked,
.color-slot-btn:checked {
    background-color: alpha(@theme_selected_bg_color, 0.28);
    box-shadow: inset 0 0 0 1px @theme_selected_bg_color;
}

.swatch-btn {
    padding: 1px;
    min-width: 20px;
    min-height: 20px;
    border-radius: 3px;
    border: 1px solid alpha(currentColor, 0.24);
}

.swatch-btn:hover {
    border-color: @theme_selected_bg_color;
}

.swatch-btn:disabled {
    opacity: 0.45;
    border-color: alpha(currentColor, 0.14);
}

.color-slot-btn {
    padding: 4px 6px;
    min-height: 60px;
    min-width: 44px;
    border-radius: 6px;
    font-size: 11.5px;
}

.workspace-bg {
    background-color: shade(@theme_bg_color, 0.78);
}

.statusbar {
    padding: 1px 10px;
    min-height: 26px;
    border-top: 1px solid alpha(currentColor, 0.12);
    background-color: @theme_bg_color;
    font-size: 11.5px;
}

.statusbar button {
    min-height: 20px;
    min-width: 20px;
    padding: 0 5px;
}

.resize-badge {
    background-color: @theme_selected_bg_color;
    color: @theme_selected_fg_color;
    padding: 3px 10px;
    border-radius: 6px;
    font-weight: 600;
    font-size: 12px;
}

.text-overlay-box {
    border: 1.5px dashed @theme_selected_bg_color;
    border-radius: 2px;
    padding: 0;
}

.text-overlay-grip {
    min-height: 14px;
    background-color: alpha(@theme_selected_bg_color, 0.28);
    border-bottom: 1px dashed alpha(@theme_selected_bg_color, 0.65);
}

.text-overlay-grip-dots {
    font-size: 11px;
    line-height: 1;
    opacity: 0.8;
    padding: 0;
    margin: 0;
}

.text-overlay-resize {
    min-width: 10px;
    min-height: 10px;
    background-color: @theme_selected_bg_color;
    border: 1px solid white;
    border-radius: 1px;
}

textview.paint-text-view,
textview.paint-text-view > text {
    background-image: none;
    box-shadow: none;
}

.about-title {
    font-size: 22px;
    font-weight: 800;
}

.about-badge {
    background-color: alpha(@theme_selected_bg_color, 0.22);
    color: @theme_fg_color;
    border: 1px solid alpha(@theme_selected_bg_color, 0.55);
    border-radius: 999px;
    padding: 2px 10px;
    font-size: 11.5px;
    font-weight: 700;
}

.about-card {
    background-color: alpha(currentColor, 0.05);
    border: 1px solid alpha(currentColor, 0.12);
    border-radius: 10px;
    padding: 12px 14px;
}

.popover-active-item {
    background-color: alpha(@theme_selected_bg_color, 0.24);
    font-weight: 600;
}

.layers-panel {
    background-color: @theme_bg_color;
    border-left: 1px solid alpha(currentColor, 0.14);
}

.layer-row {
    border-radius: 6px;
    padding: 2px 4px;
    border: 1px solid alpha(currentColor, 0.08);
    background-color: alpha(currentColor, 0.02);
}

.layer-row-active {
    background-color: alpha(@theme_selected_bg_color, 0.22);
    border-color: @theme_selected_bg_color;
}

.layer-thumb {
    border-radius: 3px;
    border: 1px solid alpha(currentColor, 0.22);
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
