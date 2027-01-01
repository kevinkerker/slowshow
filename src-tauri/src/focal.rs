//! Intelligenter Bildausschnitt / Smart Crop (E-92).
//!
//! Bestimmt einen normierten Fokuspunkt `(x, y)` in `0.0..=1.0` fuer jedes Foto:
//! 1. Primaer: Offline-Gesichtserkennung mit UltraFace-320 (ONNX via `tract-onnx`,
//!    reines Rust, MIT-lizenziertes Modell). Bei einem oder mehreren Gesichtern
//!    wird deren gewichtete Union-Bounding-Box samt leichtem Kopfraum nach oben
//!    (`-0.10 * box_h`) als Fokuspunkt verwendet.
//! 2. Fallback: Rust-Smartcrop-Saliency auf einer ~160-px-Arbeitskopie
//!    (Sobel-Kanten + Farbsaettigung + Hautton-Bonus + sanfter Drittelregel-Prior).
//!
//! Der Punkt wird einmalig beim Sync (oder lazy fuer Bestandsbilder) berechnet
//! und im Cache-Index abgelegt — beim Ueberblenden entsteht 0 ms Rechenzeit (NF-16).

use image::imageops::FilterType;
use image::DynamicImage;
use std::io::Cursor;
use std::sync::OnceLock;
use tract_onnx::prelude::*;

/// Eingebettetes UltraFace-320-ONNX-Modell (MIT-Lizenz, ~1,2 MB).
const ULTRAFACE_MODEL: &[u8] = include_bytes!("../assets/ultraface-320.onnx");

const MODEL_W: u32 = 320;
const MODEL_H: u32 = 240;
/// Mindest-Konfidenz fuer ein erkanntes Gesicht.
const FACE_SCORE_THRESHOLD: f32 = 0.70;
/// Kopfraum-Versatz nach oben als Anteil der Box-Hoehe.
const HEADROOM_FACTOR: f32 = 0.10;
/// Lange Kante der Arbeitskopie fuer den Saliency-Fallback.
const SALIENCY_MAX_EDGE: u32 = 160;

type FaceModel = std::sync::Arc<RunnableModel<TypedFact, Box<dyn TypedOp>>>;

/// Normierter Fokuspunkt eines Fotos im Bereich `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FocalPoint {
    pub x: f32,
    pub y: f32,
}

impl Default for FocalPoint {
    fn default() -> Self {
        Self { x: 0.5, y: 0.5 }
    }
}

impl FocalPoint {
    fn clamped(x: f32, y: f32) -> Self {
        if !x.is_finite() || !y.is_finite() {
            return Self::default();
        }
        Self {
            x: x.clamp(0.0, 1.0),
            y: y.clamp(0.0, 1.0),
        }
    }
}

fn load_model() -> TractResult<FaceModel> {
    let mut reader = Cursor::new(ULTRAFACE_MODEL);
    tract_onnx::onnx()
        .model_for_read(&mut reader)?
        .with_input_fact(
            0,
            InferenceFact::dt_shape(
                f32::datum_type(),
                tvec!(1, 3, MODEL_H as usize, MODEL_W as usize),
            ),
        )?
        .into_optimized()?
        .into_runnable()
}

fn face_model() -> Option<&'static FaceModel> {
    static MODEL: OnceLock<Option<FaceModel>> = OnceLock::new();
    MODEL
        .get_or_init(|| match load_model() {
            Ok(m) => Some(m),
            Err(e) => {
                log::warn!("UltraFace-320 Modell konnte nicht geladen werden: {e}");
                None
            }
        })
        .as_ref()
}

/// Berechnet den Fokuspunkt fuer ein bereits ausgerichtetes Bild.
///
/// Versucht zuerst die Gesichtserkennung via UltraFace-320; findet diese kein
/// Gesicht (oder scheitert das Modell), greift der Smartcrop-Saliency-Fallback.
pub fn compute_focal(img: &DynamicImage) -> FocalPoint {
    if img.width() == 0 || img.height() == 0 {
        return FocalPoint::default();
    }
    if let Some(fp) = detect_faces_focal(img) {
        return fp;
    }
    saliency_focal(img)
}

/// Fuehrt UltraFace-320 aus und liefert bei >= 1 Gesicht den Fokuspunkt der
/// gewichteten Union-Bounding-Box mit Kopfraum.
fn detect_faces_focal(img: &DynamicImage) -> Option<FocalPoint> {
    let model = face_model()?;

    // Seitenverhaeltnis erhalten (Letterboxing auf 320x240), damit schmale
    // Hochkant-Portraets nicht in die Breite gezogen werden (E-92).
    let (ow, oh) = (img.width() as f32, img.height() as f32);
    let scale = (MODEL_W as f32 / ow).min(MODEL_H as f32 / oh);
    let rw = ((ow * scale).round() as u32).clamp(1, MODEL_W);
    let rh = ((oh * scale).round() as u32).clamp(1, MODEL_H);
    let pad_x = (MODEL_W - rw) / 2;
    let pad_y = (MODEL_H - rh) / 2;

    let resized = img.resize_exact(rw, rh, FilterType::Triangle).to_rgb8();
    let plane = (MODEL_W * MODEL_H) as usize;

    // NCHW [1, 3, 240, 320], normalisiert: (v - 127.0) / 128.0; Rand = 0.0 (Grau 127)
    let mut input_data = vec![0f32; 3 * plane];
    for y in 0..rh {
        let dst_y = (y + pad_y) as usize;
        for x in 0..rw {
            let dst_x = (x + pad_x) as usize;
            let p = resized.get_pixel(x, y);
            let idx = dst_y * (MODEL_W as usize) + dst_x;
            input_data[idx] = (p[0] as f32 - 127.0) / 128.0;
            input_data[plane + idx] = (p[1] as f32 - 127.0) / 128.0;
            input_data[2 * plane + idx] = (p[2] as f32 - 127.0) / 128.0;
        }
    }

    let x_off = pad_x as f32 / MODEL_W as f32;
    let y_off = pad_y as f32 / MODEL_H as f32;
    let x_span = (rw as f32 / MODEL_W as f32).max(1e-4);
    let y_span = (rh as f32 / MODEL_H as f32).max(1e-4);

    let tensor = Tensor::from_shape(
        &[1, 3, MODEL_H as usize, MODEL_W as usize],
        &input_data,
    )
    .ok()?;
    let outputs = model.run(tvec!(tensor.into())).ok()?;
    if outputs.len() < 2 {
        return None;
    }

    let scores = outputs[0].to_plain_array_view::<f32>().ok()?;
    let boxes = outputs[1].to_plain_array_view::<f32>().ok()?;

    let score_shape = scores.shape();
    let box_shape = boxes.shape();
    if score_shape.len() != 3
        || box_shape.len() != 3
        || score_shape[2] < 2
        || box_shape[2] < 4
        || score_shape[1] != box_shape[1]
    {
        return None;
    }

    let count = score_shape[1];
    let mut min_x1 = 1.0f32;
    let mut min_y1 = 1.0f32;
    let mut max_x2 = 0.0f32;
    let mut max_y2 = 0.0f32;
    let mut weight_sum = 0.0f32;
    let mut wcx_sum = 0.0f32;
    let mut wcy_sum = 0.0f32;
    let mut hits = 0usize;

    for i in 0..count {
        let face_score = scores[[0, i, 1]];
        if !face_score.is_finite() || face_score <= FACE_SCORE_THRESHOLD {
            continue;
        }
        let x1 = ((boxes[[0, i, 0]] - x_off) / x_span).clamp(0.0, 1.0);
        let y1 = ((boxes[[0, i, 1]] - y_off) / y_span).clamp(0.0, 1.0);
        let x2 = ((boxes[[0, i, 2]] - x_off) / x_span).clamp(0.0, 1.0);
        let y2 = ((boxes[[0, i, 3]] - y_off) / y_span).clamp(0.0, 1.0);
        let bw = x2 - x1;
        let bh = y2 - y1;
        if !bw.is_finite() || !bh.is_finite() || bw <= 0.005 || bh <= 0.005 {
            continue;
        }

        min_x1 = min_x1.min(x1);
        min_y1 = min_y1.min(y1);
        max_x2 = max_x2.max(x2);
        max_y2 = max_y2.max(y2);

        let w = face_score * (bw * bh).sqrt().max(0.01);
        wcx_sum += w * (x1 + x2) * 0.5;
        wcy_sum += w * (y1 + y2) * 0.5;
        weight_sum += w;
        hits += 1;
    }

    if hits == 0 || weight_sum <= 0.0 {
        return None;
    }

    let ucx = (min_x1 + max_x2) * 0.5;
    let ucy = (min_y1 + max_y2) * 0.5;
    let box_h = (max_y2 - min_y1).clamp(0.0, 1.0);

    let wcx = wcx_sum / weight_sum;
    let wcy = wcy_sum / weight_sum;

    // Union-Mitte und Konfidenz-/Groessenschwerpunkt kombinieren (bei einem
    // einzelnen Gesicht sind beide identisch), plus Kopfraum nach oben.
    let cx = 0.5 * ucx + 0.5 * wcx;
    let cy = (0.5 * ucy + 0.5 * wcy) - HEADROOM_FACTOR * box_h;

    Some(FocalPoint::clamped(cx, cy))
}

/// Rust-Smartcrop-Saliency-Fallback fuer Fotos ohne erkannte Gesichter.
///
/// Arbeitet auf einer verkleinerten Kopie (lange Kante <= 160 px):
/// - Sobel-Kantenstaerke auf der Luminanz
/// - Farbsaettigung (gewichtet nach Helligkeit)
/// - Hautton-Bonus (YCbCr + RGB-Heuristik)
/// - sanfter Drittelregel-Prior (multiplikativ, damit flache Hintergruende
///   Gewicht 0 behalten und ein kontrastreiches Motiv in einer Ecke sauber
///   getroffen wird)
pub fn saliency_focal(img: &DynamicImage) -> FocalPoint {
    let (ow, oh) = (img.width(), img.height());
    if ow == 0 || oh == 0 {
        return FocalPoint::default();
    }

    let (sw, sh) = crate::decode::fit_within(ow, oh, SALIENCY_MAX_EDGE, SALIENCY_MAX_EDGE);
    let sw = sw.max(1);
    let sh = sh.max(1);
    let rgb = if (sw, sh) == (ow, oh) {
        img.to_rgb8()
    } else {
        img.resize_exact(sw, sh, FilterType::Triangle).to_rgb8()
    };

    let w = sw as usize;
    let h = sh as usize;
    let raw = rgb.as_raw();

    // Luminanzpuffer 0.0..=1.0
    let mut lum = vec![0.0f32; w * h];
    for (slot, px) in lum.iter_mut().zip(raw.chunks_exact(3)) {
        let r = px[0] as f32 / 255.0;
        let g = px[1] as f32 / 255.0;
        let bl = px[2] as f32 / 255.0;
        *slot = 0.299 * r + 0.587 * g + 0.114 * bl;
    }

    let mut sum_w = 0.0f64;
    let mut sum_x = 0.0f64;
    let mut sum_y = 0.0f64;

    for y in 0..h {
        let ny = (y as f32 + 0.5) / h as f32;
        let y_prev = y.saturating_sub(1);
        let y_next = (y + 1).min(h - 1);

        // Sanfter Drittelregel-Prior entlang Y (Peaks bei 1/3 und 2/3)
        let ty = third_prior(ny);

        for x in 0..w {
            let nx = (x as f32 + 0.5) / w as f32;
            let x_prev = x.saturating_sub(1);
            let x_next = (x + 1).min(w - 1);

            // Sobel-Kantenstaerke
            let tl = lum[y_prev * w + x_prev];
            let tc = lum[y_prev * w + x];
            let tr = lum[y_prev * w + x_next];
            let ml = lum[y * w + x_prev];
            let mr = lum[y * w + x_next];
            let bl_l = lum[y_next * w + x_prev];
            let bc = lum[y_next * w + x];
            let br = lum[y_next * w + x_next];

            let gx = -tl + tr - 2.0 * ml + 2.0 * mr - bl_l + br;
            let gy = -tl - 2.0 * tc - tr + bl_l + 2.0 * bc + br;
            let edge = (gx * gx + gy * gy).sqrt().min(2.0) * 0.5;

            // Farbsaettigung + Hautton
            let idx = (y * w + x) * 3;
            let r_u8 = raw[idx];
            let g_u8 = raw[idx + 1];
            let b_u8 = raw[idx + 2];
            let r = r_u8 as f32 / 255.0;
            let g = g_u8 as f32 / 255.0;
            let b = b_u8 as f32 / 255.0;

            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let chroma = max_c - min_c;
            // Saettigung leicht gedaempft bei sehr dunklen/ueberstrahlten Pixeln
            let sat = if max_c > 0.05 && lum[y * w + x] < 0.96 {
                chroma / max_c
            } else {
                0.0
            };

            let skin = skin_score(r_u8, g_u8, b_u8);

            let base_saliency = edge * 1.6 + sat * 0.45 + skin * 0.75;
            if base_saliency <= 0.01 {
                continue;
            }

            let tx = third_prior(nx);
            let prior = 1.0 + 0.20 * (tx * ty);
            // Quadratische Betonung hebt echte Motiv-Cluster gegen leichtes
            // Hintergrundrauschen ab.
            let weight = (base_saliency * base_saliency * prior) as f64;

            sum_w += weight;
            sum_x += weight * nx as f64;
            sum_y += weight * ny as f64;
        }
    }

    if sum_w <= 1e-9 {
        return FocalPoint::default();
    }

    FocalPoint::clamped((sum_x / sum_w) as f32, (sum_y / sum_w) as f32)
}

/// Sanfte Drittelregel-Glockenfunktion mit Maxima bei 1/3 und 2/3 (`0.0..=1.0`).
fn third_prior(t: f32) -> f32 {
    let d1 = t - (1.0 / 3.0);
    let d2 = t - (2.0 / 3.0);
    let sigma2 = 0.035; // ~0.187 Standardabweichung
    let g1 = (-d1 * d1 / sigma2).exp();
    let g2 = (-d2 * d2 / sigma2).exp();
    g1.max(g2)
}

/// Einfache Hautton-Heuristik im RGB/YCbCr-Raum (`0.0..=1.0`).
fn skin_score(r: u8, g: u8, b: u8) -> f32 {
    if r <= 95 || g <= 40 || b <= 20 || r <= g || r <= b {
        return 0.0;
    }
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    if max_c - min_c <= 15 || r.abs_diff(g) <= 15 {
        return 0.0;
    }
    let rf = r as f32;
    let gf = g as f32;
    let bf = b as f32;
    let cb = 128.0 - 0.168736 * rf - 0.331264 * gf + 0.5 * bf;
    let cr = 128.0 + 0.5 * rf - 0.418688 * gf - 0.081312 * bf;
    if (77.0..=127.0).contains(&cb) && (133.0..=173.0).contains(&cr) {
        1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn ultraface_modell_laedt_fehlerfrei_e_92() {
        assert!(
            face_model().is_some(),
            "eingebettetes UltraFace-320 ONNX-Modell muss fehlerfrei laden"
        );
    }

    #[test]
    fn smartcrop_fallback_trifft_kontrastreiches_motiv_in_ecke_e_92() {
        // Gleichmaessig dunkler Hintergrund, kontrastreiches Schachbrett-Motiv
        // im unteren rechten Quadranten (x ~ 0.80, y ~ 0.80).
        let mut img = RgbImage::from_pixel(320, 240, Rgb([24, 24, 28]));
        for y in 160..224 {
            for x in 224..288 {
                let bright = ((x / 4) + (y / 4)) % 2 == 0;
                let color = if bright {
                    Rgb([245, 210, 60])
                } else {
                    Rgb([15, 25, 45])
                };
                img.put_pixel(x, y, color);
            }
        }
        let dyn_img = DynamicImage::ImageRgb8(img);
        let fp = compute_focal(&dyn_img);
        assert!(fp.x.is_finite() && fp.y.is_finite());
        assert!((0.0..=1.0).contains(&fp.x) && (0.0..=1.0).contains(&fp.y));
        assert!(
            fp.x > 0.65 && fp.y > 0.65,
            "Fokuspunkt muss das Motiv unten rechts treffen statt 0.5/0.5, war ({:.3}, {:.3})",
            fp.x,
            fp.y
        );
    }

    #[test]
    fn einfarbiges_bild_liefert_endliche_mitte_e_92() {
        let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(120, 80, Rgb([128, 128, 128])));
        let fp = compute_focal(&img);
        assert!(fp.x.is_finite() && fp.y.is_finite());
        assert!((fp.x - 0.5).abs() < 1e-4 && (fp.y - 0.5).abs() < 1e-4);
    }

    #[test]
    fn kleine_und_extreme_seitenverhaeltnisse_bleiben_in_grenzen_e_92() {
        for (w, h) in [(1, 1), (4, 200), (200, 4), (16, 16)] {
            let mut img = RgbImage::new(w, h);
            for (x, y, p) in img.enumerate_pixels_mut() {
                *p = Rgb([((x * 37) % 256) as u8, ((y * 53) % 256) as u8, 100]);
            }
            let fp = compute_focal(&DynamicImage::ImageRgb8(img));
            assert!(fp.x.is_finite() && fp.y.is_finite());
            assert!((0.0..=1.0).contains(&fp.x) && (0.0..=1.0).contains(&fp.y));
        }
    }
}
