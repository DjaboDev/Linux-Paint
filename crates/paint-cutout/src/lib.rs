//! Local background segmentation engine in pure Rust (plus optional ONNX BiRefNet AI).
//!
//! Replaces OpenCV completely for magic selection, border detection, morphological
//! refinement, color-halo decontamination, and GrabCut.

#[cfg(feature = "ai")]
pub mod ai;
pub mod compose;
pub mod grabcut;
pub mod halo;
pub mod inpaint;
pub mod magic;
pub mod models;
pub mod morphology;
pub mod object_select;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CutoutError {
    #[error("Click inside the image.")]
    OutOfBounds,
    #[error("Image too small to refine.")]
    TooSmall,
    #[error("Mark at least one region to keep and one to remove.")]
    MissingForegroundOrBackground,
    #[error("Download the local model before using AI detection.")]
    ModelNotDownloaded,
    #[error("Download cancelled.")]
    Cancelled,
    #[error("The downloaded model failed the integrity check.")]
    IntegrityMismatch,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Processing error: {0}")]
    Runtime(String),
}

pub use compose::{compose, ComposeOptions};
pub use grabcut::grabcut_alpha;
pub use halo::reduce_color_halo;
pub use inpaint::{composite_inpainted_roi, compute_inpaint_roi, fast_diffusion_inpaint};
pub use magic::{border_alpha, magic_region};
pub use models::{
    delete_group, format_bytes, group_disk_bytes, group_ready, model_exists, model_path,
    models_dir, total_cache_bytes, ModelGroup, ModelId,
};
pub use morphology::{dilate_ellipse, erode_ellipse, gaussian_blur_u8, paint_mask_line};
pub use object_select::{
    fast_local_object_mask, postprocess_sam_logits, preprocess_for_mobilesam, SamPoint,
};

#[cfg(test)]
mod tests {
    use super::*;
    use paint_core::{ImageBuffer, Rect, Rgba};

    fn sample_scene() -> ImageBuffer {
        let mut img = ImageBuffer::blank(160, 120, Rgba::WHITE);
        // Purple rectangle (45..=115, 25..=95)
        for y in 25..=95 {
            for x in 45..=115 {
                img.set_pixel(x, y, Rgba::rgb(90, 40, 140));
            }
        }
        // White inner circle at (80, 60) radius 10
        for y in 48..=72 {
            for x in 68..=92 {
                let dx = x as i32 - 80;
                let dy = y as i32 - 60;
                if dx * dx + dy * dy <= 100 {
                    img.set_pixel(x, y, Rgba::WHITE);
                }
            }
        }
        img
    }

    #[test]
    fn connected_magic_preserves_disconnected_same_color() {
        let img = sample_scene();
        let w = img.width() as usize;
        let conn = magic_region(&img, (0, 0), 0, true).unwrap();
        assert_eq!(conn[0], 255);
        assert_eq!(conn[60 * w + 80], 0);

        let global = magic_region(&img, (0, 0), 0, false).unwrap();
        assert_eq!(global[60 * w + 80], 255);
    }

    #[test]
    fn edges_keep_subject_and_enclosed_detail() {
        let img = sample_scene();
        let w = img.width() as usize;
        let alpha = border_alpha(&img, 12);
        assert_eq!(alpha[0], 0);
        assert_eq!(alpha[30 * w + 50], 255);
        assert_eq!(alpha[60 * w + 80], 255);

        let composed = compose(&img, &alpha, None, None, ComposeOptions::default());
        for y in 0..img.height() {
            for x in 0..img.width() {
                let a = composed.get_pixel(x, y);
                let b = img.get_pixel(x, y);
                assert_eq!((a.r, a.g, a.b), (b.r, b.g, b.b));
            }
        }
    }

    #[test]
    fn existing_transparency_and_soft_alpha_never_become_opaque() {
        let mut img = sample_scene();
        img.set_pixel(0, 0, Rgba::new(255, 255, 255, 0));
        img.set_pixel(1, 1, Rgba::new(255, 255, 255, 70));
        let n = (img.width() * img.height()) as usize;
        let alpha = vec![128u8; n];
        let mut keep = vec![0u8; n];
        keep[0] = 255;
        keep[img.width() as usize + 1] = 255;

        let result = compose(&img, &alpha, Some(&keep), None, ComposeOptions::default());
        assert_eq!(result.get_pixel(0, 0).a, 0);
        assert_eq!(result.get_pixel(1, 1).a, 70);
        assert_eq!(result.get_pixel(5, 5).a, 128);
    }

    #[test]
    fn manual_corrections_override_feather_and_are_reversible() {
        let img = sample_scene();
        let w = img.width() as usize;
        let alpha = border_alpha(&img, 12);
        let mut keep = vec![0u8; alpha.len()];
        let mut erase = vec![0u8; alpha.len()];
        keep[2 * w + 2] = 255;
        erase[30 * w + 50] = 255;

        let result = compose(
            &img,
            &alpha,
            Some(&keep),
            Some(&erase),
            ComposeOptions {
                feather: 3,
                shift: 2,
                decontaminate: false,
            },
        );
        assert_eq!(result.get_pixel(2, 2).a, 255);
        assert_eq!(result.get_pixel(50, 30).a, 0);
        let has_soft = result.data().chunks_exact(4).any(|p| p[3] > 0 && p[3] < 255);
        assert!(has_soft);
    }

    #[test]
    fn grabcut_respects_keep_and_erase_marks() {
        let img = sample_scene();
        let w = img.width() as usize;
        let alpha = border_alpha(&img, 12);
        let mut keep = vec![0u8; alpha.len()];
        let mut erase = vec![0u8; alpha.len()];
        keep[60 * w + 80] = 255;
        for y in 0..5 {
            for x in 0..w {
                erase[y * w + x] = 255;
            }
        }
        let refined = grabcut_alpha(&img, Some(&alpha), Some(&keep), Some(&erase)).unwrap();
        assert_eq!(refined[60 * w + 80], 255);
        assert_eq!(refined[w + 1], 0);

        let mut fg_count = 0usize;
        let mut total = 0usize;
        for y in 30..90 {
            for x in 50..110 {
                total += 1;
                if refined[y * w + x] > 128 {
                    fg_count += 1;
                }
            }
        }
        assert!(
            (fg_count as f32 / total as f32) > 0.90,
            "expected >90% subject retained, got {:.2}%",
            (fg_count as f32 / total as f32) * 100.0
        );
    }

    #[test]
    fn halo_removal_keeps_rgb_interior_and_transparent_input() {
        let mut source = ImageBuffer::blank(5, 5, Rgba::WHITE);
        source.set_pixel(2, 2, Rgba::rgb(177, 127, 127));
        let mut mask = vec![0u8; 25];
        mask[2 * 5 + 2] = 128;

        let result = compose(
            &source,
            &mask,
            None,
            None,
            ComposeOptions {
                feather: 0,
                shift: 0,
                decontaminate: true,
            },
        );
        let px = result.get_pixel(2, 2);
        assert!(px.g < 5 && px.b < 5 && px.r > 95, "got {:?}", px);

        source.set_pixel(2, 2, Rgba::new(177, 127, 127, 128));
        let result2 = compose(
            &source,
            &mask,
            None,
            None,
            ComposeOptions {
                feather: 0,
                shift: 0,
                decontaminate: true,
            },
        );
        let px2 = result2.get_pixel(2, 2);
        assert_eq!((px2.r, px2.g, px2.b), (177, 127, 127));
    }

    #[test]
    fn edges_preserve_subject_touching_image_boundary() {
        let mut source = ImageBuffer::blank(160, 120, Rgba::WHITE);
        for y in 0..90 {
            for x in 60..100 {
                source.set_pixel(x, y, Rgba::rgb(90, 40, 140));
            }
        }
        let w = source.width() as usize;
        let alpha = border_alpha(&source, 12);
        assert_eq!(alpha[80], 255);
        assert_eq!(alpha[60 * w + 80], 255);
        assert_eq!(alpha[0], 0);
    }

    #[test]
    fn transparent_border_never_removes_opaque_subject() {
        let mut source = ImageBuffer::blank(80, 60, Rgba::TRANSPARENT);
        for y in 10..50 {
            for x in 20..60 {
                source.set_pixel(x, y, Rgba::rgb(100, 30, 150));
            }
        }
        let w = source.width() as usize;
        let alpha = border_alpha(&source, 12);
        assert_eq!(alpha[30 * w + 40], 255);
        let comp = compose(&source, &alpha, None, None, ComposeOptions::default());
        assert_eq!(comp.get_pixel(0, 0).a, 0);
    }

    #[test]
    fn shift_expands_and_contracts_in_expected_direction() {
        let source = ImageBuffer::blank(30, 30, Rgba::WHITE);
        let mut alpha = vec![0u8; 900];
        for y in 10..20 {
            for x in 10..20 {
                alpha[y * 30 + x] = 255;
            }
        }
        let area = |shift: i32| {
            compose(
                &source,
                &alpha,
                None,
                None,
                ComposeOptions {
                    feather: 0,
                    shift,
                    decontaminate: false,
                },
            )
            .data()
            .chunks_exact(4)
            .filter(|p| p[3] > 0)
            .count()
        };
        assert!(area(-2) < area(0));
        assert!(area(2) > area(0));
    }

    #[test]
    fn invalid_click_returns_clear_error() {
        let img = sample_scene();
        assert!(matches!(
            magic_region(&img, (-1, 4), 20, true),
            Err(CutoutError::OutOfBounds)
        ));
    }

    #[test]
    fn mobilesam_preprocess_and_postprocess_preserve_geometry() {
        let img = sample_scene(); // 160x120
        let prep = preprocess_for_mobilesam(&img).unwrap();
        assert_eq!(prep.orig_w, 160);
        assert_eq!(prep.orig_h, 120);
        assert_eq!(prep.scaled_w, 1024);
        assert_eq!(prep.scaled_h, 768);
        assert_eq!(prep.tensor.len(), 3 * 1024 * 1024);

        // Build synthetic 256x256 logits where valid region is 256x192; mark center box positive
        let mut logits = vec![-5.0f32; 256 * 256];
        for y in 48..144 {
            for x in 64..192 {
                logits[y * 256 + x] = 5.0;
            }
        }
        let mask = postprocess_sam_logits(
            &logits,
            256,
            256,
            prep.scaled_w,
            prep.scaled_h,
            prep.orig_w,
            prep.orig_h,
        )
        .unwrap();
        assert_eq!(mask.len(), 160 * 120);
        assert_eq!(mask[60 * 160 + 80], 255);
        assert_eq!(mask[2 * 160 + 2], 0);
    }

    #[test]
    fn fast_local_object_select_isolates_clicked_subject() {
        let img = sample_scene();
        let mask = fast_local_object_mask(
            &img,
            &[
                SamPoint {
                    x: 60.0,
                    y: 60.0,
                    positive: true,
                },
                SamPoint {
                    x: 5.0,
                    y: 5.0,
                    positive: false,
                },
            ],
        )
        .unwrap();
        assert_eq!(mask.len(), 160 * 120);
        assert_eq!(mask[60 * 160 + 60], 255);
        assert_eq!(mask[5 * 160 + 5], 0);
    }

    #[test]
    fn inpaint_roi_and_diffusion_erase_object_and_preserve_unmasked_pixels() {
        // Uniform blue background with a bright red square blemish in the middle
        let bg = Rgba::rgb(40, 120, 210);
        let mut img = ImageBuffer::blank(120, 100, bg);
        let mut mask = vec![0u8; 120 * 100];
        for y in 42..58 {
            for x in 52..68 {
                img.set_pixel(x, y, Rgba::rgb(240, 20, 20));
                mask[y as usize * 120 + x as usize] = 255;
            }
        }
        // Unmasked corner landmark must remain bit-for-bit identical
        let landmark = Rgba::rgb(12, 234, 56);
        img.set_pixel(3, 3, landmark);

        let roi = compute_inpaint_roi(120, 100, &mask).unwrap();
        assert_eq!(roi, Rect::new(0, 0, 120, 100));

        let erased = fast_diffusion_inpaint(&img, &mask).unwrap();
        assert_eq!(erased.get_pixel(3, 3), landmark);
        let center = erased.get_pixel(60, 50);
        assert!(
            (center.r as i32 - bg.r as i32).abs() < 15
                && (center.g as i32 - bg.g as i32).abs() < 15
                && (center.b as i32 - bg.b as i32).abs() < 15,
            "expected center to blend back to blue background, got {:?}",
            center
        );

        // Transparent canvas erase must leave alpha == 0, never opaque gray!
        let mut trans = ImageBuffer::blank(80, 80, Rgba::TRANSPARENT);
        let mut tmask = vec![0u8; 80 * 80];
        for y in 30..50 {
            for x in 30..50 {
                trans.set_pixel(x, y, Rgba::BLACK);
                tmask[y as usize * 80 + x as usize] = 255;
            }
        }
        let terased = fast_diffusion_inpaint(&trans, &tmask).unwrap();
        assert_eq!(terased.get_pixel(40, 40).a, 0);
    }

    #[test]
    fn model_registry_paths_and_formatting_are_consistent() {
        let p = model_path(ModelId::BiRefNet);
        assert!(p.ends_with("birefnet-general-lite.onnx"));
        assert_eq!(ModelGroup::ObjectSelect.models().len(), 2);
        assert!(ModelGroup::SmartErase.approx_mb() > 150);
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2 * 1024 * 1024), "2.0 MB");
    }

    #[cfg(feature = "ai")]
    #[test]
    #[ignore = "exercises real 220 MB local BiRefNet ONNX model if cached"]
    fn ai_birefnet_real_inference_separates_foreground_from_background() {
        if !ai::model_exists() {
            return;
        }
        let img = sample_scene();
        let alpha = ai::ai_alpha(&img).expect("BiRefNet inference succeeded");
        assert_eq!(alpha.len(), (img.width() * img.height()) as usize);
        let w = img.width() as usize;
        assert!(
            alpha[0] < 64,
            "expected corner background alpha < 64, got {}",
            alpha[0]
        );
        assert!(
            alpha[35 * w + 60] > 180,
            "expected subject alpha > 180, got {}",
            alpha[35 * w + 60]
        );
    }

    #[cfg(feature = "ai")]
    #[test]
    #[ignore = "exercises real local LaMa ONNX model if cached"]
    fn ai_lama_real_inference_erases_masked_object() {
        if !group_ready(ModelGroup::SmartErase) {
            return;
        }
        let bg = Rgba::rgb(40, 120, 210);
        let mut img = ImageBuffer::blank(200, 200, bg);
        let mut mask = vec![0u8; 200 * 200];
        for y in 80..120 {
            for x in 80..120 {
                img.set_pixel(x, y, Rgba::rgb(240, 20, 20));
                mask[y as usize * 200 + x as usize] = 255;
            }
        }
        let erased = inpaint::lama_inpaint(&img, &mask).expect("LaMa inference succeeded");
        let center = erased.get_pixel(100, 100);
        eprintln!("LaMa erased center pixel: {:?} (expected near {:?})", center, bg);
        assert!(
            (center.r as i32 - bg.r as i32).abs() < 45
                && (center.g as i32 - bg.g as i32).abs() < 45
                && (center.b as i32 - bg.b as i32).abs() < 45,
            "expected LaMa center to blend back to blue background, got {:?}",
            center
        );

        // Also verify LaMa on a transparent canvas erases to TRUE transparency (alpha == 0), NOT gray!
        let mut timg = ImageBuffer::blank(160, 160, Rgba::TRANSPARENT);
        let mut tmask = vec![0u8; 160 * 160];
        for y in 65..95 {
            for x in 65..95 {
                timg.set_pixel(x, y, Rgba::BLACK);
            }
        }
        for y in 60..100 {
            for x in 60..100 {
                tmask[y as usize * 160 + x as usize] = 255;
            }
        }
        let terased = inpaint::lama_inpaint(&timg, &tmask).expect("LaMa transparent erase");
        assert_eq!(
            terased.get_pixel(80, 80).a,
            0,
            "expected masked object on transparent canvas to erase to alpha=0, got {:?}",
            terased.get_pixel(80, 80)
        );
    }

    #[cfg(feature = "ai")]
    #[test]
    #[ignore = "exercises real local MobileSAM ONNX encoder+decoder if cached"]
    fn ai_mobilesam_real_inference_selects_clicked_object() {
        if !group_ready(ModelGroup::ObjectSelect) {
            return;
        }
        let img = sample_scene();
        let emb = object_select::encode_image_mobilesam(&img).expect("MobileSAM encoder succeeded");
        let mask = object_select::decode_points_mobilesam(
            &emb,
            &[SamPoint {
                x: 80.0,
                y: 45.0,
                positive: true,
            }],
        )
        .expect("MobileSAM decoder succeeded");
        assert_eq!(mask.len(), (img.width() * img.height()) as usize);
        let w = img.width() as usize;
        assert!(
            mask[45 * w + 80] > 127,
            "expected clicked purple object to be selected"
        );
        assert!(
            mask[2 * w + 2] < 128,
            "expected white corner background not to be selected"
        );

        // Reproduce user's exact filled Diamond + MobileSAM select + lift & move test:
        // zero ghost rim pixels should be left behind on the white canvas!
        let mut doc = paint_core::Document::new_blank(500, 300, Rgba::WHITE);
        doc.primary = Rgba::BLACK;
        doc.set_width(3);
        doc.antialias = true;
        doc.update_shape_preview(paint_core::ShapeKind::Diamond, (60, 60), (200, 200), false, false);
        doc.commit_active_shape();
        assert!(doc.bucket_fill_at(130, 130, false));

        let d_emb = object_select::encode_image_mobilesam(doc.active_image())
            .expect("MobileSAM diamond encode");
        let d_mask = object_select::decode_points_mobilesam(
            &d_emb,
            &[SamPoint {
                x: 130.0,
                y: 130.0,
                positive: true,
            }],
        )
        .expect("MobileSAM diamond decode");
        assert!(doc.select_from_mask(&d_mask));
        doc.move_selection(220, 0);
        doc.commit_selection();

        // Check entire original diamond region [50..210, 50..210]: must be 100% clean white!
        let mut ghost_pixels = 0usize;
        for y in 50..210 {
            for x in 50..210 {
                let p = doc.active_image().get_pixel(x, y);
                if p.r < 250 || p.g < 250 || p.b < 250 {
                    ghost_pixels += 1;
                }
            }
        }
        assert_eq!(
            ghost_pixels, 0,
            "expected zero leftover ghost trail pixels after moving MobileSAM diamond, found {}",
            ghost_pixels
        );
    }

    #[test]
    fn refine_object_mask_edges_absorbs_antialiased_rim_without_bleeding_background() {
        let mut doc = paint_core::Document::new_blank(120, 120, Rgba::WHITE);
        doc.primary = Rgba::BLACK;
        doc.set_width(3);
        doc.antialias = true;
        doc.update_shape_preview(paint_core::ShapeKind::Diamond, (25, 25), (95, 95), false, false);
        doc.commit_active_shape();
        assert!(doc.bucket_fill_at(60, 60, false));

        // Simulate a coarse 1px-eroded SAM mask that missed the outer anti-aliased rim
        let img = doc.active_image();
        let w = img.width() as usize;
        let h = img.height() as usize;
        let mut raw = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                if img.get_pixel(x as u32, y as u32).r < 128 {
                    raw[y * w + x] = 255;
                }
            }
        }
        let mut coarse = erode_ellipse(&raw, w, h, 1);
        object_select::refine_object_mask_edges(img, &mut coarse);

        assert!(doc.select_from_mask(&coarse));
        doc.move_selection(0, 0);
        doc.lift_selection();
        // After lifting, zero dark/gray rim pixels should remain in the vacated area!
        let mut leftover = 0usize;
        for y in 20..100 {
            for x in 20..100 {
                let p = doc.active_image().get_pixel(x, y);
                if p.r < 250 || p.g < 250 || p.b < 250 {
                    leftover += 1;
                }
            }
        }
        assert_eq!(leftover, 0, "expected zero leftover AA rim pixels, got {leftover}");
        // Pure background far corner must stay unselected
        assert_eq!(coarse[5 * w + 5], 0);
    }
}
