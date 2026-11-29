use std::cell::RefCell;

use gtk::gdk;
use gtk::prelude::*;

use crate::config::{ThemeMode, UiScale};

/// Shared compact Fluent layout CSS matched pixel-for-pixel to MS Paint 2026 (Windows 11).
/// Total top chrome targets ~124-130 px (titlebar ~28 + menubar ~26 + ribbon ~74) and statusbar ~26 px.
const BASE_CSS: &str = r#"
headerbar.paint-headerbar {
    min-height: 26px;
    padding: 0 6px;
    box-shadow: none;
    border: none;
}

headerbar.paint-headerbar windowcontrols > button {
    min-height: 22px;
    min-width: 24px;
    padding: 0 4px;
}

.paint-title-text {
    font-size: 12px;
    font-weight: 400;
}

.paint-menubar {
    padding: 1px 6px 2px 6px;
    min-height: 26px;
}

/* CRITICAL: Reset outer GtkMenuButton wrapper so only the inner button draws hover/active fill */
menubutton.paint-menu-btn,
menubutton.paint-quick-btn,
menubutton.ribbon-small-btn,
menubutton.ribbon-arrow-btn,
menubutton.ribbon-split-arrow,
menubutton.ribbon-tool-btn,
menubutton.status-zoom-btn {
    background: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    padding: 0;
    margin: 0;
    min-height: 0;
    min-width: 0;
}

menubutton.paint-menu-btn > button {
    padding: 2px 9px;
    min-height: 24px;
    min-width: 0;
    border-radius: 4px;
    font-size: 12.5px;
    font-weight: 400;
    border: none;
    box-shadow: none;
    background-image: none;
}

button.paint-quick-btn,
menubutton.paint-quick-btn > button {
    padding: 2px 6px;
    min-height: 24px;
    min-width: 26px;
    border-radius: 4px;
    border: none;
    box-shadow: none;
    background-image: none;
}

/* Windows 11 Fluent Popover Menus (no GNOME arrow beak, crisp card elevation) */
popover.fluent-menu > contents {
    padding: 4px;
    border-radius: 8px;
    background-image: none;
}

.fluent-menu-item {
    padding: 4px 10px;
    min-height: 26px;
    border-radius: 5px;
    font-size: 12.5px;
    font-weight: 400;
    border: none;
    box-shadow: none;
    background-image: none;
}

.fluent-menu-header {
    font-size: 11px;
    font-weight: 600;
    opacity: 0.65;
    padding: 4px 10px 2px 10px;
}

.fluent-menu-shortcut {
    font-size: 11px;
    opacity: 0.58;
    margin-left: 16px;
}

.fluent-menu-sep {
    margin: 3px 6px;
    min-height: 1px;
}

/* ======================= COMPACT 2026 FLUENT RIBBON ======================= */
.ribbon-bar {
    padding: 2px 4px 1px 4px;
}

.ribbon-group {
    padding: 2px 7px 1px 7px;
}

.ribbon-group:last-child {
    border-right: none;
}

.ribbon-group-caption {
    font-size: 10px;
    opacity: 0.68;
    margin-top: 1px;
}

button.ribbon-small-btn,
menubutton.ribbon-small-btn > button {
    padding: 1px 5px;
    min-height: 22px;
    min-width: 22px;
    border-radius: 4px;
    font-size: 11.5px;
    border: none;
    box-shadow: none;
    background-image: none;
}

menubutton.ribbon-arrow-btn > button,
menubutton.ribbon-split-arrow > button {
    padding: 0 4px;
    min-height: 13px;
    min-width: 22px;
    border-radius: 3px;
    border: none;
    box-shadow: none;
    background-image: none;
}

button.ribbon-tool-btn,
button.toggle.ribbon-tool-btn,
menubutton.ribbon-tool-btn > button {
    padding: 2px;
    min-width: 26px;
    min-height: 23px;
    border-radius: 4px;
    border: 1px solid transparent;
    box-shadow: none;
    background-image: none;
}

button.ribbon-icon-split,
button.toggle.ribbon-icon-split {
    padding: 3px 6px;
    min-width: 30px;
    min-height: 28px;
    border-radius: 5px;
    border: 1px solid transparent;
    box-shadow: none;
    background-image: none;
}

button.fluent-layers-btn,
button.toggle.fluent-layers-btn,
menubutton.fluent-ai-btn > button {
    padding: 4px 8px;
    min-width: 34px;
    min-height: 36px;
    border-radius: 5px;
    border: 1px solid transparent;
    box-shadow: none;
    background-image: none;
}

menubutton.fluent-ai-btn {
    background: transparent;
    border: none;
    padding: 0;
    margin: 0;
}

/* Inline 6x3 Shapes Gallery (authentic MS Paint 2026 box) */
.shapes-gallery-box {
    border-radius: 5px;
    padding: 2px 3px;
}

button.shape-mini-btn,
button.toggle.shape-mini-btn,
button.flat.shape-mini-btn {
    padding: 0;
    margin: 0;
    min-width: 21px;
    min-height: 18px;
    border-radius: 4px;
    border: 1px solid transparent;
    box-shadow: none;
    background-image: none;
}

/* Compact Circular Color Palette */
.color-circle-slot {
    padding: 1px;
    min-width: 24px;
    min-height: 24px;
    border-radius: 999px;
    border: 1.5px solid transparent;
    box-shadow: none;
    background-image: none;
}

.swatch-circle-btn {
    padding: 1px;
    min-width: 17px;
    min-height: 17px;
    border-radius: 999px;
    border: 1px solid transparent;
    box-shadow: none;
    background-image: none;
}

button.ribbon-collapse-btn {
    padding: 2px 4px;
    min-width: 18px;
    min-height: 18px;
    border-radius: 4px;
    border: none;
    box-shadow: none;
    background-image: none;
}

.ribbon-reveal-strip {
    min-height: 18px;
    padding: 0 8px;
}

/* ======================= LEFT VERTICAL FLOATING SLIDERS ======================= */
.left-slider-pill {
    border-radius: 8px;
    padding: 9px 5px;
    margin: 8px 0 8px 10px;
}

scale.left-slider-scale {
    min-height: 186px;
    min-width: 24px;
    padding: 4px 0;
}

scale.left-slider-scale > contents > trough {
    min-width: 4px;
    border-radius: 999px;
}

scale.left-slider-scale > contents > trough > highlight {
    min-width: 4px;
    border-radius: 999px;
}

scale.left-slider-scale > contents > trough > slider {
    min-width: 14px;
    min-height: 14px;
    border-radius: 999px;
    margin: -5px;
}

.left-slider-badge {
    font-size: 11px;
    font-weight: 500;
    padding: 2px 7px;
    border-radius: 5px;
}

.brush-menu-item {
    padding: 4px 10px;
    min-height: 36px;
    border-radius: 5px;
    font-size: 13px;
    border: none;
    box-shadow: none;
    background-image: none;
}

.brush-active-pill {
    min-width: 3px;
    min-height: 18px;
    border-radius: 999px;
    background-color: #60cdff;
}

/* ======================= FLOATING CONTEXTUAL TEXT PILL ======================= */
.text-floating-pill {
    border-radius: 8px;
    padding: 4px 8px;
    margin-top: 8px;
}

/* ======================= FLOATING THUMBNAIL OVERVIEW ======================= */
.thumbnail-floating-card {
    border-radius: 8px;
    padding: 6px;
    margin: 12px;
}

.thumbnail-header-lbl {
    font-size: 10.5px;
    font-weight: 500;
    opacity: 0.78;
}

/* ======================= SLIM FLOATING LAYERS CARD ======================= */
.layers-floating-card {
    border-radius: 8px;
    padding: 6px 5px;
    margin: 10px 10px 10px 4px;
}

.layers-add-btn {
    min-width: 26px;
    min-height: 26px;
    border-radius: 999px;
    padding: 2px;
}

.layer-card-btn {
    border-radius: 6px;
    padding: 2px;
    border: 2px solid transparent;
    background-image: none;
    box-shadow: none;
}

.layer-thumb {
    border-radius: 4px;
}

.layer-card-menu-btn {
    padding: 1px;
    min-width: 16px;
    min-height: 16px;
    border-radius: 4px;
    background-color: rgba(24, 24, 24, 0.65);
    color: #f2f2f2;
}

.layer-card-menu-btn:hover {
    background-color: rgba(24, 24, 24, 0.90);
}

.layer-bg-tile-btn {
    border-radius: 6px;
    padding: 2px;
    border: 1px solid transparent;
}

/* ======================= COMPACT STATUS BAR ======================= */
.statusbar {
    padding: 1px 10px;
    min-height: 26px;
    font-size: 11.5px;
}

menubutton.status-zoom-btn > button {
    padding: 1px 6px;
    min-height: 20px;
    min-width: 48px;
    border-radius: 4px;
    font-size: 11.5px;
    border: 1px solid transparent;
    box-shadow: none;
    background-image: none;
}

scale.fluent-zoom-scale {
    padding: 0 4px;
    min-height: 18px;
}

scale.fluent-zoom-scale trough {
    min-height: 3px;
    border-radius: 999px;
}

scale.fluent-zoom-scale highlight {
    min-height: 3px;
    border-radius: 999px;
}

scale.fluent-zoom-scale slider {
    min-width: 11px;
    min-height: 11px;
    border-radius: 999px;
    margin: -4px 0;
}

/* ======================= CANVAS OVERLAYS & DIALOGS ======================= */
.resize-badge {
    font-size: 11.5px;
    font-weight: 600;
    padding: 3px 9px;
    border-radius: 6px;
    background-color: rgba(24, 24, 24, 0.90);
    color: #ffffff;
    border: 1px solid rgba(96, 205, 255, 0.45);
}

.text-overlay-box {
    border: 1.5px dashed #60cdff;
    background: transparent;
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

.about-title {
    font-size: 20px;
    font-weight: 700;
}

.about-badge {
    font-size: 11px;
    font-weight: 600;
    padding: 2px 9px;
    border-radius: 999px;
}

.about-card {
    border-radius: 8px;
    padding: 12px 14px;
}

.ai-hub-card {
    border-radius: 8px;
    padding: 10px 12px;
}

.resize-link-btn {
    min-width: 30px;
    min-height: 30px;
    border-radius: 6px;
    padding: 4px;
}
"#;

/// Official Microsoft Paint 2026 Dark Mode neutral charcoal palette (sampled directly from `Town - Paint`):
/// Header/Menu/Workspace/Statusbar #1f1f1f | Ribbon #262626 | Floating Cards & Menus #2c2c2c | Accent #60cdff.
const FLUENT_DARK_CSS: &str = r#"
window.paint-window {
    background-color: #1f1f1f;
    color: #f3f3f3;
}

headerbar.paint-headerbar {
    background-color: #1f1f1f;
    color: #e6e6e6;
}

.paint-menubar {
    background-color: #1f1f1f;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
}

menubutton.paint-menu-btn > button {
    color: #eaeaea;
    background-color: transparent;
}

menubutton.paint-menu-btn > button:hover,
menubutton.paint-menu-btn > button:checked,
button.paint-quick-btn:hover,
menubutton.paint-quick-btn > button:hover,
menubutton.paint-quick-btn > button:checked {
    background-color: rgba(255, 255, 255, 0.08);
}

popover.fluent-menu > contents {
    background-color: #2c2c2c;
    color: #f3f3f3;
    border: 1px solid rgba(255, 255, 255, 0.09);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.52);
}

.fluent-menu-item {
    color: #f0f0f0;
    background-color: transparent;
}

.fluent-menu-item:hover {
    background-color: rgba(255, 255, 255, 0.08);
}

.fluent-menu-sep {
    background-color: rgba(255, 255, 255, 0.08);
}

.ribbon-bar {
    background-color: #262626;
    border-bottom: 1px solid rgba(255, 255, 255, 0.07);
}

.ribbon-group {
    border-right: 1px solid rgba(255, 255, 255, 0.07);
}

.ribbon-group-caption {
    color: #c8c8c8;
}

.ribbon-reveal-strip {
    background-color: #262626;
    border-bottom: 1px solid rgba(255, 255, 255, 0.07);
}

button.ribbon-tool-btn:hover,
button.toggle.ribbon-tool-btn:hover,
menubutton.ribbon-tool-btn > button:hover,
button.ribbon-icon-split:hover,
button.toggle.ribbon-icon-split:hover,
button.ribbon-small-btn:hover,
menubutton.ribbon-small-btn > button:hover,
menubutton.ribbon-arrow-btn > button:hover,
menubutton.ribbon-split-arrow > button:hover,
button.fluent-layers-btn:hover,
menubutton.fluent-ai-btn > button:hover,
button.shape-mini-btn:hover,
button.ribbon-collapse-btn:hover {
    background-color: rgba(255, 255, 255, 0.08);
}

button.ribbon-tool-btn:checked,
button.toggle.ribbon-tool-btn:checked,
button.flat.ribbon-tool-btn:checked,
button.ribbon-icon-split:checked,
button.toggle.ribbon-icon-split:checked,
button.flat.ribbon-icon-split:checked,
button.fluent-layers-btn:checked,
button.toggle.fluent-layers-btn:checked,
button.flat.fluent-layers-btn:checked,
button.shape-mini-btn:checked,
button.toggle.shape-mini-btn:checked,
button.flat.shape-mini-btn:checked,
button.flat.ribbon-small-btn:checked {
    background-color: rgba(96, 205, 255, 0.20);
    border: 1px solid rgba(96, 205, 255, 0.78);
    color: #ffffff;
}

.shapes-gallery-box {
    background-color: rgba(255, 255, 255, 0.03);
    border: 1px solid rgba(255, 255, 255, 0.08);
}

.color-circle-slot {
    border-color: rgba(255, 255, 255, 0.24);
    background-color: transparent;
}

.color-circle-slot:hover {
    border-color: rgba(255, 255, 255, 0.55);
}

.color-circle-slot:checked {
    border-color: #60cdff;
    background-color: rgba(96, 205, 255, 0.14);
}

.swatch-circle-btn:hover {
    background-color: rgba(255, 255, 255, 0.14);
    border-color: rgba(255, 255, 255, 0.45);
}

.workspace-bg {
    background-color: #1f1f1f;
}

.left-slider-pill,
.text-floating-pill,
.thumbnail-floating-card,
.layers-floating-card {
    background-color: #2c2c2c;
    border: 1px solid rgba(255, 255, 255, 0.09);
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.45);
}

.left-slider-badge {
    background-color: #383838;
    color: #f3f3f3;
    border: 1px solid rgba(255, 255, 255, 0.10);
}

scale.left-slider-scale > contents > trough,
scale.vertical.left-slider-scale > contents > trough,
scale.fluent-zoom-scale > contents > trough,
scale.horizontal.fluent-zoom-scale > contents > trough {
    background-color: rgba(255, 255, 255, 0.22);
    background-image: none;
    border: none;
    box-shadow: none;
}

scale.left-slider-scale > contents > trough > highlight,
scale.vertical.left-slider-scale > contents > trough > highlight,
scale.fluent-zoom-scale > contents > trough > highlight,
scale.horizontal.fluent-zoom-scale > contents > trough > highlight {
    background-color: #60cdff;
    background-image: none;
    border: none;
}

scale.left-slider-scale > contents > trough > slider,
scale.vertical.left-slider-scale > contents > trough > slider,
scale.fluent-zoom-scale > contents > trough > slider,
scale.horizontal.fluent-zoom-scale > contents > trough > slider {
    background: #60cdff;
    background-color: #60cdff;
    background-image: none;
    border: 3px solid #3c3c3c;
    box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.22);
}

.brush-menu-item {
    color: #f0f0f0;
    background-color: transparent;
}

.brush-menu-item:hover {
    background-color: rgba(255, 255, 255, 0.08);
}

.brush-menu-item-active {
    background-color: rgba(255, 255, 255, 0.06);
}

.layers-add-btn {
    background-color: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(255, 255, 255, 0.10);
    color: #f0f0f0;
}

.layers-add-btn:hover {
    background-color: rgba(255, 255, 255, 0.13);
}

.layer-card-btn {
    background-color: rgba(255, 255, 255, 0.03);
    border-color: rgba(255, 255, 255, 0.08);
}

.layer-card-btn:hover {
    background-color: rgba(255, 255, 255, 0.07);
}

.layer-card-active {
    border-color: #60cdff;
    background-color: rgba(96, 205, 255, 0.10);
}

.layer-bg-tile-btn {
    background-color: rgba(255, 255, 255, 0.04);
    border-color: rgba(255, 255, 255, 0.12);
}

.layer-bg-tile-btn:hover {
    border-color: rgba(255, 255, 255, 0.35);
}

.statusbar {
    background-color: #1f1f1f;
    border-top: 1px solid rgba(255, 255, 255, 0.06);
    color: #cfcfcf;
}

menubutton.status-zoom-btn > button {
    background-color: rgba(255, 255, 255, 0.05);
    border-color: rgba(255, 255, 255, 0.08);
    color: #e6e6e6;
}

menubutton.status-zoom-btn > button:hover {
    background-color: rgba(255, 255, 255, 0.10);
}

.about-badge {
    background-color: rgba(96, 205, 255, 0.16);
    color: #60cdff;
    border: 1px solid rgba(96, 205, 255, 0.42);
}

.about-card,
.ai-hub-card {
    background-color: rgba(255, 255, 255, 0.04);
    border: 1px solid rgba(255, 255, 255, 0.08);
}
"#;

/// Official Microsoft Paint 2026 Light Mode Mica palette (sampled from reference videos):
/// Header/Menu/Statusbar #f3f3f3 | Ribbon #fafafa | Workspace #eef2f6 | Floating Cards #ffffff | Accent #0067c0.
const FLUENT_LIGHT_CSS: &str = r#"
window.paint-window {
    background-color: #f3f3f3;
    color: #1f1f1f;
}

headerbar.paint-headerbar {
    background-color: #f3f3f3;
    color: #1f1f1f;
}

.paint-menubar {
    background-color: #f3f3f3;
    border-bottom: 1px solid rgba(0, 0, 0, 0.06);
}

menubutton.paint-menu-btn > button {
    color: #1f1f1f;
    background-color: transparent;
}

menubutton.paint-menu-btn > button:hover,
menubutton.paint-menu-btn > button:checked,
button.paint-quick-btn:hover,
menubutton.paint-quick-btn > button:hover,
menubutton.paint-quick-btn > button:checked {
    background-color: rgba(0, 0, 0, 0.06);
}

popover.fluent-menu > contents {
    background-color: #ffffff;
    color: #1f1f1f;
    border: 1px solid rgba(0, 0, 0, 0.09);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.14);
}

.fluent-menu-item {
    color: #1f1f1f;
    background-color: transparent;
}

.fluent-menu-item:hover {
    background-color: rgba(0, 0, 0, 0.05);
}

.fluent-menu-sep {
    background-color: rgba(0, 0, 0, 0.08);
}

.ribbon-bar {
    background-color: #fafafa;
    border-bottom: 1px solid rgba(0, 0, 0, 0.07);
}

.ribbon-group {
    border-right: 1px solid rgba(0, 0, 0, 0.07);
}

.ribbon-group-caption {
    color: #555555;
}

.ribbon-reveal-strip {
    background-color: #fafafa;
    border-bottom: 1px solid rgba(0, 0, 0, 0.07);
}

button.ribbon-tool-btn:hover,
button.toggle.ribbon-tool-btn:hover,
menubutton.ribbon-tool-btn > button:hover,
button.ribbon-icon-split:hover,
button.toggle.ribbon-icon-split:hover,
button.ribbon-small-btn:hover,
menubutton.ribbon-small-btn > button:hover,
menubutton.ribbon-arrow-btn > button:hover,
menubutton.ribbon-split-arrow > button:hover,
button.fluent-layers-btn:hover,
menubutton.fluent-ai-btn > button:hover,
button.shape-mini-btn:hover,
button.ribbon-collapse-btn:hover {
    background-color: rgba(0, 0, 0, 0.05);
}

button.ribbon-tool-btn:checked,
button.toggle.ribbon-tool-btn:checked,
button.flat.ribbon-tool-btn:checked,
button.ribbon-icon-split:checked,
button.toggle.ribbon-icon-split:checked,
button.flat.ribbon-icon-split:checked,
button.fluent-layers-btn:checked,
button.toggle.fluent-layers-btn:checked,
button.flat.fluent-layers-btn:checked,
button.shape-mini-btn:checked,
button.toggle.shape-mini-btn:checked,
button.flat.shape-mini-btn:checked,
button.flat.ribbon-small-btn:checked {
    background-color: rgba(0, 103, 192, 0.14);
    border: 1px solid rgba(0, 103, 192, 0.68);
    color: #005299;
}

.shapes-gallery-box {
    background-color: rgba(0, 0, 0, 0.02);
    border: 1px solid rgba(0, 0, 0, 0.09);
}

.color-circle-slot {
    border-color: rgba(0, 0, 0, 0.22);
    background-color: transparent;
}

.color-circle-slot:hover {
    border-color: rgba(0, 0, 0, 0.45);
}

.color-circle-slot:checked {
    border-color: #0067c0;
    background-color: rgba(0, 103, 192, 0.10);
}

.swatch-circle-btn:hover {
    background-color: rgba(0, 0, 0, 0.08);
    border-color: rgba(0, 0, 0, 0.32);
}

.workspace-bg {
    background-color: #eef2f6;
}

.left-slider-pill,
.text-floating-pill,
.thumbnail-floating-card,
.layers-floating-card {
    background-color: #ffffff;
    border: 1px solid rgba(0, 0, 0, 0.09);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.10);
}

.left-slider-badge {
    background-color: #f3f3f3;
    color: #1f1f1f;
    border: 1px solid rgba(0, 0, 0, 0.10);
}

scale.left-slider-scale > contents > trough,
scale.vertical.left-slider-scale > contents > trough,
scale.fluent-zoom-scale > contents > trough,
scale.horizontal.fluent-zoom-scale > contents > trough {
    background-color: rgba(0, 0, 0, 0.18);
    background-image: none;
    border: none;
    box-shadow: none;
}

scale.left-slider-scale > contents > trough > highlight,
scale.vertical.left-slider-scale > contents > trough > highlight,
scale.fluent-zoom-scale > contents > trough > highlight,
scale.horizontal.fluent-zoom-scale > contents > trough > highlight {
    background-color: #0067c0;
    background-image: none;
    border: none;
}

scale.left-slider-scale > contents > trough > slider,
scale.vertical.left-slider-scale > contents > trough > slider,
scale.fluent-zoom-scale > contents > trough > slider,
scale.horizontal.fluent-zoom-scale > contents > trough > slider {
    background: #0067c0;
    background-color: #0067c0;
    background-image: none;
    border: 3px solid #ffffff;
    box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.22);
}

.brush-active-pill {
    background-color: #0067c0;
}

.brush-menu-item {
    color: #1f1f1f;
    background-color: transparent;
}

.brush-menu-item:hover {
    background-color: rgba(0, 0, 0, 0.05);
}

.brush-menu-item-active {
    background-color: rgba(0, 0, 0, 0.04);
}

.layers-add-btn {
    background-color: rgba(0, 0, 0, 0.04);
    border: 1px solid rgba(0, 0, 0, 0.10);
    color: #1f1f1f;
}

.layers-add-btn:hover {
    background-color: rgba(0, 0, 0, 0.08);
}

.layer-card-btn {
    background-color: rgba(0, 0, 0, 0.02);
    border-color: rgba(0, 0, 0, 0.09);
}

.layer-card-btn:hover {
    background-color: rgba(0, 0, 0, 0.05);
}

.layer-card-active {
    border-color: #0067c0;
    background-color: rgba(0, 103, 192, 0.08);
}

.layer-bg-tile-btn {
    background-color: rgba(0, 0, 0, 0.02);
    border-color: rgba(0, 0, 0, 0.12);
}

.layer-bg-tile-btn:hover {
    border-color: rgba(0, 0, 0, 0.35);
}

.statusbar {
    background-color: #f3f3f3;
    border-top: 1px solid rgba(0, 0, 0, 0.07);
    color: #444444;
}

menubutton.status-zoom-btn > button {
    background-color: #ffffff;
    border-color: rgba(0, 0, 0, 0.10);
    color: #1f1f1f;
}

menubutton.status-zoom-btn > button:hover {
    background-color: rgba(0, 0, 0, 0.04);
}

.about-badge {
    background-color: rgba(0, 103, 192, 0.12);
    color: #005299;
    border: 1px solid rgba(0, 103, 192, 0.40);
}

.about-card,
.ai-hub-card {
    background-color: rgba(0, 0, 0, 0.03);
    border: 1px solid rgba(0, 0, 0, 0.08);
}
"#;

const UI_SCALE_MEDIUM_CSS: &str = r#"
headerbar.paint-headerbar { min-height: 32px; }
.paint-title-text { font-size: 13.5px; }
.paint-menubar { min-height: 32px; padding: 2px 8px; }
menubutton.paint-menu-btn > button { min-height: 28px; padding: 3px 11px; font-size: 14px; }
button.paint-quick-btn, menubutton.paint-quick-btn > button { min-height: 28px; min-width: 30px; }
.fluent-menu-item { min-height: 30px; font-size: 14px; padding: 5px 12px; }
.ribbon-group { padding: 3px 9px 2px 9px; }
.ribbon-group-caption { font-size: 11.5px; }
button.ribbon-tool-btn, button.toggle.ribbon-tool-btn, menubutton.ribbon-tool-btn > button { min-width: 30px; min-height: 27px; }
button.ribbon-icon-split, button.toggle.ribbon-icon-split { min-width: 36px; min-height: 33px; }
button.fluent-layers-btn, menubutton.fluent-ai-btn > button { min-width: 40px; min-height: 42px; }
button.shape-mini-btn, button.flat.shape-mini-btn { min-width: 24px; min-height: 20px; }
.color-circle-slot { min-width: 28px; min-height: 28px; }
.swatch-circle-btn { min-width: 20px; min-height: 20px; }
.statusbar { min-height: 30px; font-size: 13px; }
menubutton.status-zoom-btn > button { min-height: 24px; font-size: 13px; }
"#;

const UI_SCALE_LARGE_CSS: &str = r#"
headerbar.paint-headerbar { min-height: 36px; }
.paint-title-text { font-size: 15px; }
.paint-menubar { min-height: 36px; padding: 2px 10px; }
menubutton.paint-menu-btn > button { min-height: 32px; padding: 4px 13px; font-size: 15.5px; }
button.paint-quick-btn, menubutton.paint-quick-btn > button { min-height: 32px; min-width: 34px; }
.fluent-menu-item { min-height: 34px; font-size: 15.5px; padding: 6px 14px; }
.ribbon-group { padding: 4px 11px 3px 11px; }
.ribbon-group-caption { font-size: 12.5px; }
button.ribbon-tool-btn, button.toggle.ribbon-tool-btn, menubutton.ribbon-tool-btn > button { min-width: 35px; min-height: 31px; }
button.ribbon-icon-split, button.toggle.ribbon-icon-split { min-width: 42px; min-height: 38px; }
button.fluent-layers-btn, menubutton.fluent-ai-btn > button { min-width: 46px; min-height: 48px; }
button.shape-mini-btn, button.flat.shape-mini-btn { min-width: 27px; min-height: 23px; }
.color-circle-slot { min-width: 32px; min-height: 32px; }
.swatch-circle-btn { min-width: 23px; min-height: 23px; }
.statusbar { min-height: 34px; font-size: 14px; }
menubutton.status-zoom-btn > button { min-height: 27px; font-size: 14px; }
"#;

thread_local! {
    static THEME_PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
    static SCALE_PROVIDER: RefCell<Option<gtk::CssProvider>> = const { RefCell::new(None) };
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

        let scale = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &display,
            &scale,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 2,
        );
        SCALE_PROVIDER.with(|slot| *slot.borrow_mut() = Some(scale));
    }
}

/// Applies the user-selected interface scale (`Default`, `Medium`, `Large`) live with zero restart.
pub fn apply_ui_scale(scale: UiScale) {
    SCALE_PROVIDER.with(|slot| {
        if let Some(provider) = slot.borrow().as_ref() {
            provider.load_from_string(match scale {
                UiScale::Default => "",
                UiScale::Medium => UI_SCALE_MEDIUM_CSS,
                UiScale::Large => UI_SCALE_LARGE_CSS,
            });
        }
    });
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
    (0.2126 * fg.red() + 0.7152 * fg.green() + 0.0722 * fg.blue()) > 0.5
}
