//! MDM's logo at the size it is drawn at. The app icon comes in hand-made sizes
//! (tools/icon/build_icon.py: 16 to 32 px a tighter crop, the full artwork from 48 px on). A
//! picture of one of those sizes is that file, pixel for pixel; another size is made here from the
//! nearest larger one. Never one picture for every size: the 256 px one shrunk by Windows to a
//! title bar's 16 px looked blocky (#3294), and a small one enlarged on a high-resolution screen
//! blurry (#3521).

use std::sync::Arc;

use egui::{ColorImage, Rect, Ui};

/// The hand-made sizes, smallest first.
pub const MADE: [u32; 8] = [16, 20, 24, 32, 48, 64, 128, 256];

/// The hand-made picture of `size` px (one of [`MADE`]), a PNG.
pub fn png(size: u32) -> &'static [u8] {
    match size {
        16 => include_bytes!("../assets/icons/app/mdm-16.png"),
        20 => include_bytes!("../assets/icons/app/mdm-20.png"),
        24 => include_bytes!("../assets/icons/app/mdm-24.png"),
        32 => include_bytes!("../assets/icons/app/mdm-32.png"),
        48 => include_bytes!("../assets/icons/app/mdm-48.png"),
        64 => include_bytes!("../assets/icons/app/mdm-64.png"),
        128 => include_bytes!("../assets/icons/app/mdm-128.png"),
        _ => include_bytes!("../assets/icons/app/mdm-256.png"),
    }
}

/// The hand-made size a `px` px picture is made from: that size when there is one, else the
/// nearest larger (scaled down), else the largest.
pub fn source(px: u32) -> u32 {
    MADE.into_iter()
        .find(|&s| s >= px)
        .unwrap_or(MADE[MADE.len() - 1])
}

/// A square RGBA picture.
pub struct Picture {
    pub rgba: Vec<u8>,
    pub size: u32,
}

/// The app icon at `px` px (1 to 256): the hand-made picture of that size, or the nearest larger
/// one scaled down (Lanczos). Never an empty picture (#529, `tray::picture`).
pub fn at(px: u32) -> Result<Picture, String> {
    let px = px.clamp(1, MADE[MADE.len() - 1]);
    let from = source(px);
    let image = image::load_from_memory_with_format(png(from), image::ImageFormat::Png)
        .map_err(|e| format!("{from} px picture: {e}"))?
        .into_rgba8();
    if image.width() != from || image.height() != from {
        return Err(format!(
            "{from} px picture is {}×{} px",
            image.width(),
            image.height()
        ));
    }
    let image = if from == px {
        image
    } else {
        image::imageops::resize(&image, px, px, image::imageops::FilterType::Lanczos3)
    };
    Ok(Picture {
        rgba: image.into_raw(),
        size: px,
    })
}

/// [`at`] as egui's pixels, made once a size: a drawn title bar puts them in its canvas.
pub fn pixels(ctx: &egui::Context, px: u32) -> Option<Arc<ColorImage>> {
    let id = egui::Id::unique(("mdm-logo-pixels", px));
    if let Some(made) = ctx.data(|d| d.get_temp::<Arc<ColorImage>>(id)) {
        return Some(made);
    }
    let p = at(px)
        .inspect_err(|e| tracing::warn!("the logo at {px} px: {e}"))
        .ok()?;
    let side = p.size as usize;
    let made = Arc::new(ColorImage::from_rgba_unmultiplied([side, side], &p.rgba));
    ctx.data_mut(|d| d.insert_temp(id, made.clone()));
    Some(made)
}

/// The logo in the square `rc` (on screen, points), on whole pixels, from the picture of the size
/// it covers there.
pub fn paint(ui: &Ui, rc: Rect) {
    use egui::emath::GuiRounding;
    let ctx = ui.ctx();
    let ppp = ctx.pixels_per_point();
    let px = (rc.width() * ppp).round().max(1.0);
    let id = egui::Id::unique(("mdm-logo-texture", px as u32));
    let texture = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id));
    let texture = match texture {
        Some(t) => t,
        None => {
            let Some(img) = pixels(ctx, px as u32) else {
                return;
            };
            let t = ctx.load_texture("mdm-logo", img, egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, t.clone()));
            t
        }
    };
    // As many pixels as the picture has, so none of them is spread over two.
    let on = Rect::from_min_size(rc.min.round_to_pixels(ppp), egui::Vec2::splat(px / ppp));
    egui::Image::new((texture.id(), on.size())).paint_at(ui, on);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hand-made pictures are the sizes their names say, so none is ever scaled.
    #[test]
    fn hand_made_pictures_are_their_size() {
        for size in MADE {
            let i = image::load_from_memory(png(size)).unwrap();
            assert_eq!((i.width(), i.height()), (size, size));
        }
    }

    /// A 16-point icon at each display scale: its hand-made picture where there is one, never a
    /// smaller one enlarged.
    #[test]
    fn each_scale_takes_its_own_picture() {
        for (scale, px, from) in [
            (100, 16, 16),
            (125, 20, 20),
            (150, 24, 24),
            (175, 28, 32),
            (200, 32, 32),
            (225, 36, 48),
            (300, 48, 48),
        ] {
            assert_eq!(source(px), from, "{scale} %");
            assert_eq!(at(px).unwrap().size, px, "{scale} %");
        }
    }
}
