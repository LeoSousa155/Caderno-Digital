use core_model::{ColorRgba, ShelfTheme};
use eframe::egui;

#[inline]
fn hash2d(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xFFFF) as f32 / 65535.0
}

#[inline]
fn smooth_value_noise_tiled(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);

    let px0 = x0.rem_euclid(period);
    let py0 = y0.rem_euclid(period);
    let px1 = (x0 + 1).rem_euclid(period);
    let py1 = (y0 + 1).rem_euclid(period);

    let v00 = hash2d(px0, py0, seed);
    let v10 = hash2d(px1, py0, seed);
    let v01 = hash2d(px0, py1, seed);
    let v11 = hash2d(px1, py1, seed);

    let ix0 = v00 + (v10 - v00) * ux;
    let ix1 = v01 + (v11 - v01) * ux;
    ix0 + (ix1 - ix0) * uy
}

/// Gera uma textura procedural de papel combinando 3 camadas monocromáticas:
/// 1. Base Pulp (baixa frequência / fBm suave)
/// 2. Fibers (frequência média direcional imitando fibras de celulose)
/// 3. Surface Tooth (alta frequência suavizada para granulação orgânica)
pub fn generate_paper_texture_image(base: ColorRgba, noise_intensity: f32) -> egui::ColorImage {
    let w = 256usize;
    let h = 256usize;
    let intensity = noise_intensity.clamp(0.0, 1.0);
    let mut pixels = vec![egui::Color32::from_rgb(base.r, base.g, base.b); w * h];

    if intensity <= 0.005 {
        return egui::ColorImage {
            size: [w, h],
            pixels,
        };
    }

    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / w as f32;
            let v = y as f32 / h as f32;

            // 1. Base Pulp (baixa frequência periódica: zero costuras nas bordas)
            let pulp = 0.65 * smooth_value_noise_tiled(u * 6.0, v * 6.0, 6, 11)
                + 0.35 * smooth_value_noise_tiled(u * 12.0, v * 12.0, 12, 23);
            let pulp_delta = (pulp - 0.5) * 0.09;

            // 2. Fibers (frequência média direcional periódica)
            let fiber_a = smooth_value_noise_tiled(u * 10.0, v * 64.0, 64, 37);
            let fiber_b = smooth_value_noise_tiled(u * 56.0, v * 12.0, 56, 53);
            let fibers_delta = ((fiber_a * 0.55 + fiber_b * 0.45) - 0.5) * 0.07;

            // 3. Surface Tooth (alta frequência suavizada periódica)
            let tooth = smooth_value_noise_tiled(u * 128.0, v * 128.0, 128, 79);
            let tooth_delta = (tooth - 0.5) * 0.06;

            let delta = (pulp_delta + fibers_delta + tooth_delta) * intensity * 255.0;
            let r = (base.r as f32 + delta).round().clamp(0.0, 255.0) as u8;
            let g = (base.g as f32 + delta * 0.96).round().clamp(0.0, 255.0) as u8;
            let b = (base.b as f32 + delta * 0.90).round().clamp(0.0, 255.0) as u8;

            pixels[y * w + x] = egui::Color32::from_rgb(r, g, b);
        }
    }

    egui::ColorImage {
        size: [w, h],
        pixels,
    }
}

/// Paleta de cores para cada tema de estante.
#[derive(Debug, Clone, Copy)]
pub struct ShelfPalette {
    pub back_base: egui::Color32,
    pub back_alt: egui::Color32,
    pub seam: egui::Color32,
    pub plank_fill: egui::Color32,
    pub plank_top_highlight: egui::Color32,
    pub plank_bottom_edge: egui::Color32,
    pub title_color: egui::Color32,
}

pub fn shelf_palette(theme: ShelfTheme) -> ShelfPalette {
    match theme {
        ShelfTheme::ClassicWood => ShelfPalette {
            back_base: egui::Color32::from_rgb(56, 38, 26),
            back_alt: egui::Color32::from_rgb(62, 43, 30),
            seam: egui::Color32::from_rgb(36, 24, 16),
            plank_fill: egui::Color32::from_rgb(96, 65, 42),
            plank_top_highlight: egui::Color32::from_rgb(138, 96, 62),
            plank_bottom_edge: egui::Color32::from_rgb(58, 38, 24),
            title_color: egui::Color32::from_rgb(248, 238, 218),
        },
        ShelfTheme::DarkWalnut => ShelfPalette {
            back_base: egui::Color32::from_rgb(30, 22, 18),
            back_alt: egui::Color32::from_rgb(36, 26, 21),
            seam: egui::Color32::from_rgb(18, 13, 10),
            plank_fill: egui::Color32::from_rgb(56, 38, 28),
            plank_top_highlight: egui::Color32::from_rgb(92, 66, 48),
            plank_bottom_edge: egui::Color32::from_rgb(28, 19, 14),
            title_color: egui::Color32::from_rgb(240, 228, 208),
        },
        ShelfTheme::LightOak => ShelfPalette {
            back_base: egui::Color32::from_rgb(142, 108, 76),
            back_alt: egui::Color32::from_rgb(152, 116, 82),
            seam: egui::Color32::from_rgb(112, 82, 56),
            plank_fill: egui::Color32::from_rgb(176, 138, 96),
            plank_top_highlight: egui::Color32::from_rgb(208, 174, 130),
            plank_bottom_edge: egui::Color32::from_rgb(122, 90, 58),
            title_color: egui::Color32::from_rgb(44, 30, 18),
        },
        ShelfTheme::Slate => ShelfPalette {
            back_base: egui::Color32::from_rgb(34, 40, 48),
            back_alt: egui::Color32::from_rgb(40, 47, 56),
            seam: egui::Color32::from_rgb(22, 26, 32),
            plank_fill: egui::Color32::from_rgb(58, 66, 78),
            plank_top_highlight: egui::Color32::from_rgb(92, 104, 120),
            plank_bottom_edge: egui::Color32::from_rgb(30, 35, 42),
            title_color: egui::Color32::from_rgb(232, 238, 246),
        },
    }
}

/// Desenha o fundo de madeira/ardósia da estante (as prateleiras são desenhadas por linha
/// para que cada título fique sempre por cima da tábua de suporte).
pub fn draw_bookshelf_wood_background(
    painter: &egui::Painter,
    rect: egui::Rect,
    theme: ShelfTheme,
) {
    let pal = shelf_palette(theme);
    painter.rect_filled(rect, 0.0, pal.back_base);

    let plank_w = 140.0;
    let mut x = rect.left();
    let mut idx = 0usize;
    while x < rect.right() {
        let next_x = (x + plank_w).min(rect.right());
        let color = if idx % 2 == 0 {
            pal.back_base
        } else {
            pal.back_alt
        };
        let plank_rect = egui::Rect::from_min_max(
            egui::pos2(x, rect.top()),
            egui::pos2(next_x, rect.bottom()),
        );
        painter.rect_filled(plank_rect, 0.0, color);
        painter.line_segment(
            [egui::pos2(next_x, rect.top()), egui::pos2(next_x, rect.bottom())],
            egui::Stroke::new(1.0, pal.seam),
        );
        x = next_x;
        idx += 1;
    }
}

/// Simula uma mesa de madeira quente (ou escura no modo escuro) por trás do caderno aberto.
pub fn draw_wooden_desk_background(painter: &egui::Painter, rect: egui::Rect, dark_mode: bool) {
    let base_rgb: (i16, i16, i16) = if dark_mode { (34, 30, 28) } else { (78, 54, 36) };
    let seam_col = if dark_mode {
        egui::Color32::from_rgb(20, 18, 17)
    } else {
        egui::Color32::from_rgb(48, 32, 20)
    };
    let grain_col = if dark_mode {
        egui::Color32::from_rgba_unmultiplied(18, 16, 15, 50)
    } else {
        egui::Color32::from_rgba_unmultiplied(46, 30, 18, 45)
    };

    painter.rect_filled(
        rect,
        0.0,
        egui::Color32::from_rgb(base_rgb.0 as u8, base_rgb.1 as u8, base_rgb.2 as u8),
    );

    let plank_h = 84.0;
    let mut y = rect.top();
    let mut idx = 0usize;
    while y < rect.bottom() {
        let next_y = (y + plank_h).min(rect.bottom());
        let delta = if idx % 3 == 0 {
            0
        } else if idx % 3 == 1 {
            4
        } else {
            -3
        };
        let r = (base_rgb.0 + delta).clamp(0, 255) as u8;
        let g = (base_rgb.1 + delta).clamp(0, 255) as u8;
        let b = (base_rgb.2 + delta).clamp(0, 255) as u8;
        let plank_rect = egui::Rect::from_min_max(
            egui::pos2(rect.left(), y),
            egui::pos2(rect.right(), next_y),
        );
        painter.rect_filled(plank_rect, 0.0, egui::Color32::from_rgb(r, g, b));

        for grain in 1..=3 {
            let gy = y + plank_h * (grain as f32 * 0.25);
            if gy < next_y {
                painter.line_segment(
                    [egui::pos2(rect.left(), gy), egui::pos2(rect.right(), gy)],
                    egui::Stroke::new(0.8, grain_col),
                );
            }
        }

        painter.line_segment(
            [egui::pos2(rect.left(), next_y), egui::pos2(rect.right(), next_y)],
            egui::Stroke::new(1.2, seam_col),
        );
        y = next_y;
        idx += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_texture_generates_expected_dimensions_and_subtle_variation() {
        let img = generate_paper_texture_image(ColorRgba::rgb(250, 248, 245), 0.5);
        assert_eq!(img.size, [256, 256]);
        assert_eq!(img.pixels.len(), 256 * 256);
        let first = img.pixels[0];
        let other = img.pixels[256 * 40 + 40];
        assert_ne!(first, other);
    }
}
