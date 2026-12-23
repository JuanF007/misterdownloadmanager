//! The theme API's renderer half (docs/themes.md, "The same pixels from every renderer"): the
//! drawn chrome composed on the processor, then handed to egui as quads of one opaque colour on
//! whole pixels.
//!
//! Direct3D, OpenGL and Mesa's llvmpipe each blend, interpolate, filter textures and anti-alias in
//! their own way and at their own precision: the same translucent tint, feathered edge, vertex
//! gradient or scaled picture comes out a level apart from one renderer to the next. A [`Canvas`]
//! leaves them nothing to do:
//!
//! - every rectangle is whole pixels at the window's scale (each edge rounded to the nearest);
//! - a gradient is one colour per pixel row ([`Canvas::rows`]), worked out here;
//! - a picture (a theme's caption glyph, the window's icon) is put in pixel for pixel, resampled
//!   here when its size isn't the box's ([`Canvas::picture`]);
//! - a circle's edge is covered in part by a fixed share worked out here ([`Canvas::disc`]), not
//!   feathered by each renderer's anti-aliasing;
//! - every colour is laid over what is under it here ([`over`]), so each pixel ends opaque;
//! - a rounded corner, a soft glow, is a fixed coverage per pixel worked out here
//!   ([`Canvas::rounded_rows`], [`Canvas::ring`], [`Canvas::glow`]), never a renderer's
//!   feathering.
//!
//! [`Canvas::shape`] then hands egui runs of equal pixels, each one quad of one colour, which
//! every renderer copies as is (egui's untextured quads sample its font atlas's white pixel).
//! Only a pixel the canvas leaves transparent or translucent (outside a corner painted round,
//! where the window itself is transparent) reaches the renderer's blending.
//!
//! A canvas only notes what is painted on it; the pixels are worked out when it becomes a shape,
//! and only when something differs from the last frame's canvas of the same window
//! ([`Canvas::shape`]): an unchanged title bar costs a comparison of a few notes per frame.
//!
//! The flat looks', Windows 7's, Windows XP's and Mac OS X's title bars are painted with it
//! (winui::caption); the others' painters move to it one by one (docs/themes.md).

use std::sync::Arc;

use egui::{Color32, ColorImage, Pos2, Rect, pos2, vec2};

/// A box of whole pixels in a canvas: left, top, right, bottom (right and bottom excluded).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Px {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Px {
    pub fn width(self) -> i32 {
        (self.x1 - self.x0).max(0)
    }

    pub fn height(self) -> i32 {
        (self.y1 - self.y0).max(0)
    }
}

/// A text's pixels, from its galley's corner (x, y, colour): [`text_pixels`].
type TextPixels = Arc<Vec<(i32, i32, Color32)>>;

/// One thing painted on a canvas, in the order painted.
#[derive(Clone)]
enum Op {
    Fill(Px, Color32),
    /// One colour per row of the box, from its top.
    Rows(Px, Vec<Color32>),
    Picture(Px, Arc<ColorImage>, Color32),
    Text(i32, i32, TextPixels),
    /// Rows clipped to a box with rounded corners (nw, ne, sw, se radii, in pixels).
    Rounded(Px, [f32; 4], Vec<Color32>),
    /// The ring this wide (whole pixels) inside a box with rounded corners.
    Ring(Px, [f32; 4], i32, Color32),
    /// A soft rounded box: a box (left, top, right, bottom, in pixels), its corner radius, how
    /// wide its fall to nothing is, and its colour.
    Glow([f32; 4], f32, f32, Color32),
    /// A disc filling the box ([`Canvas::disc`]).
    Disc(Px, Color32),
    /// The whole paint kept inside a box with rounded corners ([`Canvas::clip`]).
    Clip(Px, [f32; 4]),
}

impl PartialEq for Op {
    /// The same paint. A picture or a text is the same one when it is the same loaded picture
    /// (the image loader's) or the same worked-out text (the text cache's): compared by address,
    /// which is sound because the canvas kept from the last frame holds them, so their memory
    /// can't hold anything else meanwhile.
    fn eq(&self, other: &Op) -> bool {
        match (self, other) {
            (Op::Fill(a, c), Op::Fill(b, d)) => a == b && c == d,
            (Op::Rows(a, c), Op::Rows(b, d)) => a == b && c == d,
            (Op::Picture(a, i, c), Op::Picture(b, j, d)) => a == b && c == d && Arc::ptr_eq(i, j),
            (Op::Text(x, y, p), Op::Text(u, v, q)) => x == u && y == v && Arc::ptr_eq(p, q),
            (Op::Rounded(a, r, c), Op::Rounded(b, s, d)) => a == b && r == s && c == d,
            (Op::Ring(a, r, w, c), Op::Ring(b, s, v, d)) => a == b && r == s && w == v && c == d,
            (Op::Glow(a, r, f, c), Op::Glow(b, s, g, d)) => a == b && r == s && f == g && c == d,
            (Op::Disc(a, c), Op::Disc(b, d)) => a == b && c == d,
            (Op::Clip(a, r), Op::Clip(b, s)) => a == b && r == s,
            _ => false,
        }
    }
}

/// A part of the window composed on the processor: what is painted on it, in order, over pixels
/// transparent until painted (premultiplied, as egui's colours are).
pub struct Canvas {
    /// Its top left corner in points, on a whole pixel.
    origin: Pos2,
    ppp: f32,
    w: i32,
    h: i32,
    ops: Vec<Op>,
}

/// A canvas's last shape, kept per window ([`Canvas::shape`]).
#[derive(Clone)]
struct Composed {
    origin: Pos2,
    ppp: f32,
    w: i32,
    h: i32,
    ops: Vec<Op>,
    shape: egui::Shape,
}

impl Canvas {
    /// A canvas over `rect` (points) at `ppp` pixels a point, its edges on the nearest whole
    /// pixels.
    pub fn new(rect: Rect, ppp: f32) -> Canvas {
        let ppp = ppp.max(0.1);
        let edge = |v: f32| (v * ppp).round();
        let (x0, y0) = (edge(rect.min.x), edge(rect.min.y));
        let w = (edge(rect.max.x) - x0).max(0.0) as i32;
        let h = (edge(rect.max.y) - y0).max(0.0) as i32;
        Canvas {
            origin: pos2(x0 / ppp, y0 / ppp),
            ppp,
            w,
            h,
            ops: Vec::new(),
        }
    }

    pub fn ppp(&self) -> f32 {
        self.ppp
    }

    /// Its size in pixels.
    #[cfg(test)]
    pub fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }

    /// `rc` (points) in the canvas's pixels, each edge on the nearest whole pixel (so two
    /// boxes that share an edge in points share it in pixels).
    pub fn to_px(&self, rc: Rect) -> Px {
        let edge = |v: f32, o: f32| ((v * self.ppp).round() - (o * self.ppp).round()) as i32;
        Px {
            x0: edge(rc.min.x, self.origin.x),
            y0: edge(rc.min.y, self.origin.y),
            x1: edge(rc.max.x, self.origin.x),
            y1: edge(rc.max.y, self.origin.y),
        }
    }

    /// The pixel at `x`, `y` (transparent outside the canvas).
    #[cfg(test)]
    pub fn get(&self, x: i32, y: i32) -> Color32 {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            self.pixels()[(y * self.w + x) as usize]
        } else {
            Color32::TRANSPARENT
        }
    }

    /// `c` laid over `rc` (points, on whole pixels).
    pub fn fill(&mut self, rc: Rect, c: Color32) {
        self.fill_px(self.to_px(rc), c);
    }

    /// `c` laid over the pixels `b`.
    pub fn fill_px(&mut self, b: Px, c: Color32) {
        self.ops.push(Op::Fill(b, c));
    }

    /// A gradient down the pixels `b`: each row one colour, `colour` of the place of the row's
    /// middle in the box's height (0 at its top edge, 1 at its bottom edge). No renderer
    /// interpolates it.
    pub fn rows(&mut self, b: Px, colour: impl Fn(f32) -> Color32) {
        let h = b.height().max(1) as f32;
        let rows = (0..b.height())
            .map(|y| colour((y as f32 + 0.5) / h))
            .collect();
        self.ops.push(Op::Rows(b, rows));
    }

    /// A disc of `c` filling the pixels `b` (a circle when `b` is square): each pixel whose
    /// square lies inside it takes `c`, each one its edge crosses `c` at the share of its 8 × 8
    /// samples inside ([`disc_coverage`]), laid over what is there. GNOME's and KDE's round
    /// caption buttons: egui would feather the edge, and each renderer blends that feather its
    /// own way.
    pub fn disc(&mut self, b: Px, c: Color32) {
        if b.width() > 0 && b.height() > 0 && c != Color32::TRANSPARENT {
            self.ops.push(Op::Disc(b, c));
        }
    }

    /// The picture `img` (premultiplied, as egui's) in the pixels `at`, each of its pixels
    /// multiplied by `tint` as egui's shaders do, laid over what is there. A picture of the
    /// box's size goes in pixel for pixel; another is resampled to it as a renderer's bilinear
    /// filter would draw it ([`resampled`]), once here instead of differently by each renderer.
    pub fn picture(&mut self, at: Px, img: &Arc<ColorImage>, tint: Color32) {
        if at.width() == 0 || at.height() == 0 || img.size[0] == 0 || img.size[1] == 0 {
            return;
        }
        self.ops.push(Op::Picture(at, img.clone(), tint));
    }

    /// [`Self::rows`] clipped to the box `b` with its corners rounded by `radii` pixels (nw,
    /// ne, sw, se; 0: square): each pixel at a corner gets its share of the curve
    /// ([`coverage`]), the same on every renderer.
    pub fn rounded_rows(&mut self, b: Px, radii: [f32; 4], colour: impl Fn(f32) -> Color32) {
        let h = b.height().max(1) as f32;
        let rows = (0..b.height())
            .map(|y| colour((y as f32 + 0.5) / h))
            .collect();
        self.ops.push(Op::Rounded(b, radii, rows));
    }

    /// A ring `width` whole pixels wide in `c` just inside the box `b` with its corners rounded
    /// by `radii` pixels (a rounded rectangle's edge, as egui strokes one inside), its corners
    /// covered by their share of the curve.
    pub fn ring(&mut self, b: Px, radii: [f32; 4], width: i32, c: Color32) {
        if width > 0 {
            self.ops.push(Op::Ring(b, radii, width, c));
        }
    }

    /// The canvas's whole paint (whenever this is called) kept inside the box `b` with its
    /// corners rounded by `radii` pixels (nw, ne, sw, se): each pixel keeps its share of the box
    /// ([`coverage`]), the rest becomes transparent. A transparent window's rounded corners (a Linux compositor's, theme API step
    /// 8): the outline a window region cuts on Windows 7, with its curve's pixels shared.
    pub fn clip(&mut self, b: Px, radii: [f32; 4]) {
        self.ops.push(Op::Clip(b, radii));
    }

    /// A soft glow as egui draws a shadow's rounded box (`epaint::Shadow`): `rc` (points) with
    /// its corners rounded by `radius`, `c` fading to nothing across `blur` points centred on
    /// its edge (no wider than the box's shorter side, the radius grown by half of it, as
    /// egui's tessellator makes it), each pixel's share worked out at its centre here.
    pub fn glow(&mut self, rc: Rect, radius: f32, blur: f32, c: Color32) {
        let ppp = self.ppp;
        let (ox, oy) = ((self.origin.x * ppp).round(), (self.origin.y * ppp).round());
        // On whole pixels, as egui's tessellator rounds a rectangle before it feathers it.
        let b = [
            (rc.min.x * ppp).round() - ox,
            (rc.min.y * ppp).round() - oy,
            (rc.max.x * ppp).round() - ox,
            (rc.max.y * ppp).round() - oy,
        ];
        let short = (rc.width().min(rc.height()) - 0.1).max(0.0);
        let blur = blur.min(short).max(0.0);
        let radius = (radius + blur / 2.0).min(rc.width().min(rc.height()) / 2.0);
        self.ops.push(Op::Glow(b, radius * ppp, blur * ppp, c));
    }

    /// The text `galley` at `pos` (points), as egui's tessellator would draw it: placed on a
    /// whole pixel, each glyph's pixels from the font atlas multiplied by its colour (`ink`
    /// where the galley left it to the painter), laid over the canvas here rather than blended
    /// by the renderer. The atlas is read once per text, font, ink, scale and atlas
    /// ([`text_pixels`]).
    pub fn text(&mut self, ctx: &egui::Context, galley: &egui::Galley, pos: Pos2, ink: Color32) {
        let at = |v: f32, o: f32| (v * self.ppp).round() as i32 - (o * self.ppp).round() as i32;
        let (x0, y0) = (at(pos.x, self.origin.x), at(pos.y, self.origin.y));
        self.ops
            .push(Op::Text(x0, y0, text_pixels(ctx, galley, ink, self.ppp)));
    }

    /// The canvas as egui shapes: each run of equal pixels in a row one quad of their colour on
    /// whole pixels, runs repeated row after row one taller quad. Transparent pixels are left
    /// out.
    ///
    /// `id` names the canvas among the window's frames (a window's title bar): when this frame's
    /// canvas is painted as that one's last frame was (the same box, scale and paint), its shape
    /// is given again, untouched, and no pixel is worked out.
    pub fn shape(&self, ctx: &egui::Context, id: egui::Id) -> egui::Shape {
        let last = ctx.data(|d| d.get_temp::<Arc<Composed>>(id));
        if let Some(last) = last
            && last.origin == self.origin
            && last.ppp == self.ppp
            && (last.w, last.h) == (self.w, self.h)
            && last.ops == self.ops
        {
            return last.shape.clone();
        }
        let shape = self.compose();
        let kept = Composed {
            origin: self.origin,
            ppp: self.ppp,
            w: self.w,
            h: self.h,
            ops: self.ops.clone(),
            shape: shape.clone(),
        };
        ctx.data_mut(|d| d.insert_temp(id, Arc::new(kept)));
        shape
    }

    /// The shape, worked out from the paint ([`Self::shape`] without the last frame's).
    fn compose(&self) -> egui::Shape {
        #[cfg(test)]
        COMPOSED.with(|n| n.set(n.get() + 1));
        let px = self.pixels();
        let mut mesh = egui::Mesh::default();
        let quad = |mesh: &mut egui::Mesh, (x0, x1, c): (i32, i32, Color32), y0: i32, y1: i32| {
            let at = |x: i32, y: i32| self.origin + vec2(x as f32, y as f32) / self.ppp;
            mesh.add_colored_rect(Rect::from_min_max(at(x0, y0), at(x1, y1)), c);
        };
        let mut open: Vec<(i32, i32, Color32)> = Vec::new();
        let mut since = 0;
        for y in 0..=self.h {
            let runs = if y < self.h {
                runs(&px[(y * self.w) as usize..((y + 1) * self.w) as usize])
            } else {
                Vec::new()
            };
            if y == self.h || runs != open {
                for r in open.drain(..) {
                    quad(&mut mesh, r, since, y);
                }
                open = runs;
                since = y;
            }
        }
        egui::Shape::mesh(mesh)
    }

    /// The canvas's pixels, row after row: its paint laid over transparent, in order.
    fn pixels(&self) -> Vec<Color32> {
        let (w, h) = (self.w, self.h);
        let mut px = vec![Color32::TRANSPARENT; (w * h).max(0) as usize];
        let clip = |b: Px| Px {
            x0: b.x0.clamp(0, w),
            y0: b.y0.clamp(0, h),
            x1: b.x1.clamp(0, w),
            y1: b.y1.clamp(0, h),
        };
        let mut lay = |x: i32, y: i32, c: Color32| {
            if (0..w).contains(&x) && (0..h).contains(&y) {
                let i = (y * w + x) as usize;
                px[i] = over(px[i], c);
            }
        };
        for op in &self.ops {
            match op {
                Op::Fill(b, c) => {
                    let b = clip(*b);
                    for y in b.y0..b.y1 {
                        for x in b.x0..b.x1 {
                            lay(x, y, *c);
                        }
                    }
                }
                Op::Rows(b, rows) => {
                    let c = clip(*b);
                    for y in c.y0..c.y1 {
                        let row = rows[(y - b.y0) as usize];
                        for x in c.x0..c.x1 {
                            lay(x, y, row);
                        }
                    }
                }
                Op::Picture(at, img, tint) => {
                    let (pw, ph) = (at.width() as usize, at.height() as usize);
                    let scaled;
                    let src = if img.size == [pw, ph] {
                        img.as_ref()
                    } else {
                        scaled = resampled(img, [pw, ph]);
                        &scaled
                    };
                    for y in 0..ph {
                        for x in 0..pw {
                            let c = tinted(src.pixels[y * pw + x], *tint);
                            if c != Color32::TRANSPARENT {
                                lay(at.x0 + x as i32, at.y0 + y as i32, c);
                            }
                        }
                    }
                }
                Op::Text(x0, y0, pixels) => {
                    for &(x, y, c) in pixels.iter() {
                        lay(x0 + x, y0 + y, c);
                    }
                }
                Op::Rounded(b, radii, rows) => {
                    let c = clip(*b);
                    for y in c.y0..c.y1 {
                        let row = rows[(y - b.y0) as usize];
                        for x in c.x0..c.x1 {
                            let k = coverage(*b, *radii, x, y);
                            if k > 0.0 {
                                lay(x, y, row.gamma_multiply(k));
                            }
                        }
                    }
                }
                Op::Ring(b, radii, width, colour) => {
                    let inner = Px {
                        x0: b.x0 + width,
                        y0: b.y0 + width,
                        x1: b.x1 - width,
                        y1: b.y1 - width,
                    };
                    let inner_radii = radii.map(|r| (r - *width as f32).max(0.0));
                    let c = clip(*b);
                    for y in c.y0..c.y1 {
                        for x in c.x0..c.x1 {
                            let k = coverage(*b, *radii, x, y)
                                - if inner.width() > 0 && inner.height() > 0 {
                                    coverage(inner, inner_radii, x, y)
                                } else {
                                    0.0
                                };
                            if k > 0.0 {
                                lay(x, y, colour.gamma_multiply(k));
                            }
                        }
                    }
                }
                Op::Glow(b, radius, blur, colour) => {
                    let reach = blur / 2.0 + 1.0;
                    let y0 = (b[1] - reach).floor() as i32;
                    let y1 = (b[3] + reach).ceil() as i32;
                    let x0 = (b[0] - reach).floor() as i32;
                    let x1 = (b[2] + reach).ceil() as i32;
                    for y in y0.max(0)..y1.min(h) {
                        for x in x0.max(0)..x1.min(w) {
                            let d = rounded_distance(*b, *radius, x as f32 + 0.5, y as f32 + 0.5);
                            let k = if *blur > 0.0 {
                                (0.5 - d / blur).clamp(0.0, 1.0)
                            } else if d <= 0.0 {
                                1.0
                            } else {
                                0.0
                            };
                            if k > 0.0 {
                                lay(x, y, colour.gamma_multiply(k));
                            }
                        }
                    }
                }
                // After all the paint (below).
                Op::Clip(..) => {}
                Op::Disc(b, c) => {
                    let (bw, bh) = (b.width(), b.height());
                    for y in 0..bh {
                        for x in 0..bw {
                            let k = disc_coverage(bw, bh, x, y);
                            if k > 0 {
                                lay(b.x0 + x, b.y0 + y, covered(*c, k));
                            }
                        }
                    }
                }
            }
        }
        for op in &self.ops {
            if let Op::Clip(b, radii) = op {
                for y in 0..h {
                    for x in 0..w {
                        let i = (y * w + x) as usize;
                        let k = coverage(*b, *radii, x, y);
                        if k < 1.0 && px[i] != Color32::TRANSPARENT {
                            px[i] = px[i].gamma_multiply(k);
                        }
                    }
                }
            }
        }
        px
    }
}

/// How many pixels of each row a corner rounded by `radius` pixels cuts from the window's edge,
/// the row on the window's edge first: those less than half covered by the curve ([`coverage`],
/// the curve the bar's corners are painted with). A window region keeps a pixel or not (Windows 7
/// without composition: `crate::chromeapply::Shape::Region`).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn corner_cuts(radius: u16) -> Vec<i32> {
    let r = i32::from(radius);
    let b = Px {
        x0: 0,
        y0: 0,
        x1: 2 * r,
        y1: 2 * r,
    };
    let rf = r as f32;
    (0..r)
        .map(|y| {
            (0..r)
                .take_while(|&x| coverage(b, [rf; 4], x, y) < 0.5)
                .count() as i32
        })
        .collect()
}

/// How much of the pixel `x`, `y` the box `b` with its corners rounded by `radii` pixels (nw,
/// ne, sw, se) covers, from 0 to 1: 1 inside, 0 outside, and at a corner the share of 8 × 8
/// points spread evenly over the pixel that fall inside its curve (a fixed count, so the same
/// on every system).
fn coverage(b: Px, radii: [f32; 4], x: i32, y: i32) -> f32 {
    if x < b.x0 || x >= b.x1 || y < b.y0 || y >= b.y1 {
        return 0.0;
    }
    let most = b.width().min(b.height()) as f32 / 2.0;
    let [nw, ne, sw, se] = radii.map(|r| r.clamp(0.0, most));
    let (l, t, r, bt) = (b.x0 as f32, b.y0 as f32, b.x1 as f32, b.y1 as f32);
    // The corner whose curve the pixel touches: its circle's centre, its radius, and which way
    // the corner lies from that centre.
    let (fx, fy) = (x as f32, y as f32);
    let corner = if nw > 0.0 && fx < l + nw && fy < t + nw {
        Some((l + nw, t + nw, nw, -1.0, -1.0))
    } else if ne > 0.0 && fx + 1.0 > r - ne && fy < t + ne {
        Some((r - ne, t + ne, ne, 1.0, -1.0))
    } else if sw > 0.0 && fx < l + sw && fy + 1.0 > bt - sw {
        Some((l + sw, bt - sw, sw, -1.0, 1.0))
    } else if se > 0.0 && fx + 1.0 > r - se && fy + 1.0 > bt - se {
        Some((r - se, bt - se, se, 1.0, 1.0))
    } else {
        None
    };
    let Some((cx, cy, rad, sx, sy)) = corner else {
        return 1.0;
    };
    const N: i32 = 8;
    let mut inside = 0;
    for j in 0..N {
        for i in 0..N {
            let px = fx + (i as f32 + 0.5) / N as f32;
            let py = fy + (j as f32 + 0.5) / N as f32;
            // Only past the circle's centre, toward the corner, is the edge curved.
            let dx = (sx * (px - cx)).max(0.0);
            let dy = (sy * (py - cy)).max(0.0);
            if dx * dx + dy * dy <= rad * rad {
                inside += 1;
            }
        }
    }
    inside as f32 / (N * N) as f32
}

/// The distance from the point `x`, `y` to the edge of the box `b` (left, top, right, bottom)
/// with every corner rounded by `radius`: negative inside.
fn rounded_distance(b: [f32; 4], radius: f32, x: f32, y: f32) -> f32 {
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let (hw, hh) = ((b[2] - b[0]) / 2.0, (b[3] - b[1]) / 2.0);
    let r = radius.clamp(0.0, hw.min(hh).max(0.0));
    let qx = (x - cx).abs() - (hw - r);
    let qy = (y - cy).abs() - (hh - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// The samples a pixel takes across and down for [`disc_coverage`].
const SAMPLES: i32 = 8;

/// How many of the pixel `x`, `y`'s 8 × 8 samples (at their centres) lie inside the ellipse
/// filling a box `w` × `h` pixels: 0 to 64. Whole numbers only, so it is the same everywhere.
fn disc_coverage(w: i32, h: i32, x: i32, y: i32) -> u32 {
    // In units of 1 / (2 × SAMPLES) of a pixel, so each sample's centre is a whole number.
    let n = 2 * SAMPLES as i64;
    let (rx, ry) = (w as i64 * n / 2, h as i64 * n / 2);
    let mut k = 0;
    for j in 0..SAMPLES as i64 {
        let dy = y as i64 * n + 2 * j + 1 - ry;
        for i in 0..SAMPLES as i64 {
            let dx = x as i64 * n + 2 * i + 1 - rx;
            // dx² / rx² + dy² / ry² <= 1, without dividing.
            if dx * dx * ry * ry + dy * dy * rx * rx <= rx * rx * ry * ry {
                k += 1;
            }
        }
    }
    k
}

/// `c` (premultiplied) at `k` 64ths of its strength, rounded to the nearest level.
fn covered(c: Color32, k: u32) -> Color32 {
    let full = (SAMPLES * SAMPLES) as u32;
    if k >= full {
        return c;
    }
    let of = |v: u8| ((v as u32 * k + full / 2) / full) as u8;
    Color32::from_rgba_premultiplied(of(c.r()), of(c.g()), of(c.b()), of(c.a()))
}

#[cfg(test)]
thread_local! {
    /// How many canvases were worked out into pixels on this thread (the tests').
    static COMPOSED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A row's runs of equal pixels that aren't transparent: (left, right excluded, colour).
fn runs(row: &[Color32]) -> Vec<(i32, i32, Color32)> {
    let mut out = Vec::new();
    let mut x = 0;
    while x < row.len() {
        let c = row[x];
        let mut end = x + 1;
        while end < row.len() && row[end] == c {
            end += 1;
        }
        if c != Color32::TRANSPARENT {
            out.push((x as i32, end as i32, c));
        }
        x = end;
    }
    out
}

/// The texts [`text_pixels`] worked out, and when each was last asked for (a count of asks).
#[derive(Default)]
struct TextCache {
    made: std::collections::HashMap<TextKey, (TextPixels, u64)>,
    asks: u64,
}

/// A text, its fonts (size and family per section), its ink, the scale, and the font atlas's
/// generation (a new atlas, after a change of fonts or scale or a full one, holds other glyphs).
type TextKey = (String, Vec<(u32, egui::FontFamily)>, [u8; 4], u32, u64);

/// At most this many texts are kept; the one asked for longest ago goes first.
const TEXTS_KEPT: usize = 64;

thread_local! {
    static TEXTS: std::cell::RefCell<TextCache> = std::cell::RefCell::default();
}

/// The pixels of `galley`'s glyphs (x, y from the galley's own whole-pixel corner, and the
/// colour to lay there), as egui's tessellator and shaders make them: each glyph a quad on whole
/// pixels whose atlas texels are 1:1 with them, multiplied by its vertex colour. Remembered per
/// text, font, ink, scale and atlas, so a title is read from the atlas once; the atlas is read
/// where egui keeps it, only the texels under the glyphs, never copied.
fn text_pixels(ctx: &egui::Context, galley: &egui::Galley, ink: Color32, ppp: f32) -> TextPixels {
    let fonts = galley
        .job
        .sections
        .iter()
        .map(|s| {
            (
                s.format.font_id.size.to_bits(),
                s.format.font_id.family.clone(),
            )
        })
        .collect();
    let generation = ctx.fonts(|f| f.atlas_generation());
    let key = (
        galley.job.text.clone(),
        fonts,
        ink.to_array(),
        ppp.to_bits(),
        generation,
    );
    let known = TEXTS.with(|t| {
        let mut t = t.borrow_mut();
        t.asks += 1;
        let now = t.asks;
        t.made.get_mut(&key).map(|(made, asked)| {
            *asked = now;
            made.clone()
        })
    });
    if let Some(made) = known {
        return made;
    }
    let made = Arc::new(ctx.fonts(|f| glyph_pixels(f.texture_atlas().image(), galley, ink, ppp)));
    TEXTS.with(|t| {
        let mut t = t.borrow_mut();
        if t.made.len() >= TEXTS_KEPT
            && let Some(oldest) = t
                .made
                .iter()
                .min_by_key(|(_, (_, asked))| *asked)
                .map(|(k, _)| k.clone())
        {
            t.made.remove(&oldest);
        }
        let now = t.asks;
        t.made.insert(key, (made.clone(), now));
    });
    made
}

/// [`text_pixels`]' work: `galley`'s glyph quads read from `atlas`, texel by texel.
fn glyph_pixels(
    atlas: &ColorImage,
    galley: &egui::Galley,
    ink: Color32,
    ppp: f32,
) -> Vec<(i32, i32, Color32)> {
    let [w, h] = atlas.size;
    let texel = |x: i32, y: i32| -> Color32 {
        if (0..w as i32).contains(&x) && (0..h as i32).contains(&y) {
            atlas.pixels[y as usize * w + x as usize]
        } else {
            Color32::TRANSPARENT
        }
    };
    let mut out = Vec::new();
    for row in &galley.rows {
        for quad in row.visuals.mesh.vertices.as_chunks::<4>().0 {
            let (mut lo, mut hi) = (quad[0].pos, quad[0].pos);
            let (mut ulo, mut uhi) = (quad[0].uv, quad[0].uv);
            for v in quad {
                lo = lo.min(v.pos);
                hi = hi.max(v.pos);
                ulo = ulo.min(v.uv);
                uhi = uhi.max(v.uv);
            }
            let colour = match quad[0].color {
                Color32::PLACEHOLDER => ink,
                c => c,
            };
            let px = |v: f32| (v * ppp).round() as i32;
            let (x0, y0) = (px(row.pos.x + lo.x), px(row.pos.y + lo.y));
            let (x1, y1) = (px(row.pos.x + hi.x), px(row.pos.y + hi.y));
            let (uw, uh) = (uhi.x - ulo.x, uhi.y - ulo.y);
            for y in y0..y1 {
                for x in x0..x1 {
                    // The texel under the pixel's centre: 1:1 for a glyph; a solid rect (an
                    // underline) samples the atlas's white corner, as egui's WHITE_UV does.
                    let tx = ulo.x + ((x - x0) as f32 + 0.5) * uw / (x1 - x0).max(1) as f32;
                    let ty = ulo.y + ((y - y0) as f32 + 0.5) * uh / (y1 - y0).max(1) as f32;
                    let c = tinted(texel(tx.floor() as i32, ty.floor() as i32), colour);
                    if c != Color32::TRANSPARENT {
                        out.push((x, y, c));
                    }
                }
            }
        }
    }
    out
}

/// `top` laid over `under` (both premultiplied, as egui's colours are), in whole numbers: what a
/// renderer's blending gives (`top + under × (1 − top's alpha)`), rounded the same way on every
/// system. Over an opaque `under`, opaque.
pub fn over(under: Color32, top: Color32) -> Color32 {
    let k = 255 - u32::from(top.a());
    if k == 0 {
        return top;
    }
    let m = |t: u8, u: u8| (u32::from(t) + (u32::from(u) * k + 127) / 255).min(255) as u8;
    Color32::from_rgba_premultiplied(
        m(top.r(), under.r()),
        m(top.g(), under.g()),
        m(top.b(), under.b()),
        m(top.a(), under.a()),
    )
}

/// A picture's pixel `c` multiplied by `tint` (both premultiplied), as egui's shaders multiply a
/// texture by its vertex colour.
pub fn tinted(c: Color32, tint: Color32) -> Color32 {
    if tint == Color32::WHITE {
        return c;
    }
    let m = |a: u8, b: u8| ((u32::from(a) * u32::from(b) + 127) / 255) as u8;
    Color32::from_rgba_premultiplied(
        m(c.r(), tint.r()),
        m(c.g(), tint.g()),
        m(c.b(), tint.b()),
        m(c.a(), tint.a()),
    )
}

/// `img` resampled to `size` as a renderer draws a texture without mipmaps into a box of another
/// size: each pixel's centre sampled bilinearly from the four nearest texels, edges clamped, on
/// the premultiplied values as they are (as egui's textures are filtered: measured against the
/// GPU's own drawing of the title bar's icon).
pub fn resampled(img: &ColorImage, size: [usize; 2]) -> ColorImage {
    let [sw, sh] = img.size;
    let [w, h] = size;
    let texel = |x: isize, y: isize| -> [f32; 4] {
        let x = x.clamp(0, sw as isize - 1) as usize;
        let y = y.clamp(0, sh as isize - 1) as usize;
        let c = img.pixels[y * sw + x];
        c.to_array().map(f32::from)
    };
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32 * sh as f32 - 0.5;
        let (ty, fy) = (v.floor(), v - v.floor());
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32 * sw as f32 - 0.5;
            let (tx, fx) = (u.floor(), u - u.floor());
            let (tx, ty) = (tx as isize, ty as isize);
            let (a, b) = (texel(tx, ty), texel(tx + 1, ty));
            let (c, d) = (texel(tx, ty + 1), texel(tx + 1, ty + 1));
            let mut out = [0.0f32; 4];
            for i in 0..4 {
                let top = a[i] + (b[i] - a[i]) * fx;
                let bottom = c[i] + (d[i] - c[i]) * fx;
                out[i] = top + (bottom - top) * fy;
            }
            let [r, g, b, a] = out.map(|v| v.round().clamp(0.0, 255.0) as u8);
            pixels.push(Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    ColorImage::new(size, pixels)
}

/// The picture `src` as egui's image loaders make it for a box `px` pixels wide and high (an
/// SVG drawn at that size, its aspect kept or not as `keep_aspect` says, as the widget that drew
/// it asked; a PNG at its own), for a [`Canvas`]: the same pixels its texture would hold. None
/// until it is loaded (the caller draws it next frame) or where it can't be.
pub fn load(
    ctx: &egui::Context,
    src: &egui::ImageSource<'_>,
    px: [u32; 2],
    keep_aspect: bool,
) -> Option<Arc<ColorImage>> {
    use egui::load::{ImagePoll, SizeHint};
    let uri = match src {
        egui::ImageSource::Bytes { uri, bytes } => {
            ctx.include_bytes(uri.clone(), bytes.clone());
            uri.as_ref()
        }
        egui::ImageSource::Uri(uri) => uri.as_ref(),
        egui::ImageSource::Texture(_) => return None,
    };
    let hint = SizeHint::Size {
        width: px[0],
        height: px[1],
        maintain_aspect_ratio: keep_aspect,
    };
    match ctx.try_load_image(uri, hint) {
        Ok(ImagePoll::Ready { image }) => Some(image),
        Ok(ImagePoll::Pending { .. }) => {
            ctx.request_repaint();
            None
        }
        Err(_) => None,
    }
}

/// What `run` paints in a window at `ppp` pixels per point (its third frame: the scale holds from
/// the second one on, pictures are loaded).
#[cfg(test)]
pub(crate) fn shapes_at(
    ctx: &egui::Context,
    ppp: f32,
    mut run: impl FnMut(&mut egui::Ui),
) -> Vec<egui::Shape> {
    ctx.set_pixels_per_point(ppp);
    let mut shapes = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| run(ui));
        out.textures_delta.clear();
        shapes = out.shapes.into_iter().map(|s| s.shape).collect();
    }
    assert_eq!(ctx.pixels_per_point(), ppp);
    shapes
}

/// The pixels that `shapes`' plain boxes ([`crate::winui::solid`], [`Canvas::shape`]) paint at
/// `ppp` pixels per point. Each box's edges must be on whole pixels.
#[cfg(test)]
pub(crate) fn drawn(
    shapes: &[egui::Shape],
    ppp: f32,
) -> std::collections::HashMap<(i32, i32), Color32> {
    fn meshes<'a>(s: &'a egui::Shape, out: &mut Vec<&'a egui::Mesh>) {
        match s {
            egui::Shape::Mesh(m) => out.push(m),
            egui::Shape::Vec(v) => v.iter().for_each(|s| meshes(s, out)),
            _ => {}
        }
    }
    let mut all = Vec::new();
    shapes.iter().for_each(|s| meshes(s, &mut all));
    let mut px = std::collections::HashMap::new();
    let whole = |v: f32| {
        let v = v * ppp;
        assert!((v - v.round()).abs() < 0.02, "an edge between pixels: {v}");
        v.round() as i32
    };
    for m in all
        .iter()
        .filter(|m| m.texture_id == egui::TextureId::default())
    {
        for q in m.vertices.as_chunks::<4>().0 {
            let r = Rect::from_points(&[q[0].pos, q[1].pos, q[2].pos, q[3].pos]);
            for y in whole(r.top())..whole(r.bottom()) {
                for x in whole(r.left())..whole(r.right()) {
                    let c = px.entry((x, y)).or_insert(Color32::TRANSPARENT);
                    *c = over(*c, q[0].color);
                }
            }
        }
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u8, g: u8, b: u8) -> Color32 {
        Color32::from_rgb(r, g, b)
    }

    fn whole(x1: i32, y1: i32) -> Px {
        Px {
            x0: 0,
            y0: 0,
            x1,
            y1,
        }
    }

    /// A corner's cut rows: the most on the window's edge, fewer row by row, none by the curve's
    /// end; each cut pixel less than half covered by the painted curve, each kept one at least
    /// half.
    #[test]
    fn corner_cuts_follow_the_painted_curve() {
        assert!(corner_cuts(0).is_empty());
        for r in [3u16, 6, 8, 10] {
            let cuts = corner_cuts(r);
            assert_eq!(cuts.len(), usize::from(r));
            assert!(cuts.windows(2).all(|w| w[0] >= w[1]), "{r}: {cuts:?}");
            assert!(cuts[0] > 0 && cuts[0] < i32::from(r), "{r}: {cuts:?}");
            let rf = f32::from(r);
            let b = whole(2 * i32::from(r), 2 * i32::from(r));
            for (y, &n) in cuts.iter().enumerate() {
                let y = y as i32;
                if n > 0 {
                    assert!(coverage(b, [rf; 4], n - 1, y) < 0.5, "{r}");
                }
                assert!(coverage(b, [rf; 4], n, y) >= 0.5, "{r}");
            }
        }
        // Windows XP's 8 px corner.
        assert_eq!(corner_cuts(8), [5, 3, 2, 1, 1, 0, 0, 0]);
    }

    /// A translucent colour over an opaque one is opaque, and the sum a renderer's blending
    /// makes; an opaque one replaces what is under it.
    #[test]
    fn colours_are_laid_over_to_opaque() {
        let bar = rgb(0x26, 0x72, 0xec);
        let hover = Color32::from_rgba_premultiplied(15, 15, 15, 15);
        let c = over(bar, hover);
        assert_eq!(c.a(), 255);
        // 15 + round(0x26 × 240 / 255), and so on.
        assert_eq!([c.r(), c.g(), c.b()], [51, 122, 237]);
        assert_eq!(over(bar, rgb(1, 2, 3)), rgb(1, 2, 3));
        assert_eq!(over(bar, Color32::TRANSPARENT), bar);
    }

    /// A transparent window's corners (theme API step 8): the clip keeps the paint inside the
    /// rounded box, the curve's pixels by the same share a rounded fill gives them, nothing
    /// outside, the square corners and the inside untouched, whatever was painted after it.
    #[test]
    fn a_clip_keeps_the_paint_inside_the_rounded_box() {
        let bar = rgb(10, 20, 30);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(20.0, 12.0));
        let mut cv = Canvas::new(rect, 1.0);
        cv.clip(whole(20, 12), [6.0, 6.0, 0.0, 0.0]);
        cv.fill_px(whole(20, 12), bar);
        let mut rounded = Canvas::new(rect, 1.0);
        rounded.rounded_rows(whole(20, 12), [6.0, 6.0, 0.0, 0.0], |_| bar);
        for y in 0..12 {
            for x in 0..20 {
                assert_eq!(cv.get(x, y), rounded.get(x, y), "{x} {y}");
            }
        }
        assert_eq!(cv.get(0, 0), Color32::TRANSPARENT);
        assert_eq!(cv.get(19, 0), Color32::TRANSPARENT);
        let partly = cv.get(1, 1);
        assert!(partly.a() > 0 && partly.a() < 255, "{partly:?}");
        assert_eq!(cv.get(10, 6), bar);
        assert_eq!(cv.get(0, 11), bar);
        assert_eq!(cv.get(19, 11), bar);
        // Outside the box: nothing.
        let mut cut = Canvas::new(rect, 1.0);
        cut.fill_px(whole(20, 12), bar);
        cut.clip(whole(10, 12), [0.0; 4]);
        assert_eq!(cut.get(9, 3), bar);
        assert_eq!(cut.get(10, 3), Color32::TRANSPARENT);
    }

    /// Edges on whole pixels at 125 %: two boxes that share an edge in points share it in
    /// pixels, and the canvas's own corner is a whole pixel.
    #[test]
    fn boxes_land_on_whole_pixels() {
        let c = Canvas::new(Rect::from_min_size(pos2(0.3, 0.0), vec2(200.0, 32.0)), 1.25);
        assert_eq!(c.size(), (250, 40));
        let a = c.to_px(Rect::from_min_max(pos2(10.0, 0.0), pos2(56.0, 32.0)));
        let b = c.to_px(Rect::from_min_max(pos2(56.0, 0.0), pos2(102.0, 32.0)));
        assert_eq!(a.x1, b.x0);
        assert_eq!((a.y0, a.y1), (0, 40));
    }

    /// A gradient is one colour per row, from each row's middle; nothing is left to a renderer
    /// to interpolate.
    #[test]
    fn a_gradient_is_one_colour_a_row() {
        let mut c = Canvas::new(Rect::from_min_size(Pos2::ZERO, vec2(4.0, 4.0)), 1.0);
        c.rows(whole(4, 4), |t| rgb((t * 100.0) as u8, 0, 0));
        for (y, red) in [12, 37, 62, 87].into_iter().enumerate() {
            for x in 0..4 {
                assert_eq!(c.get(x, y as i32), rgb(red, 0, 0));
            }
        }
    }

    /// Windows 7's tile: a box with its bottom corners rounded covers every pixel inside fully
    /// and each corner pixel by its share of the curve, the same at both corners (mirrored),
    /// nothing outside; its edge ring is one pixel wide along the straight sides.
    #[test]
    fn rounded_boxes_cover_their_corners_by_a_share() {
        let b = Px {
            x0: 2,
            y0: 0,
            x1: 22,
            y1: 12,
        };
        let radii = [0.0, 0.0, 4.0, 4.0];
        assert_eq!(coverage(b, radii, 2, 0), 1.0);
        assert_eq!(coverage(b, radii, 12, 11), 1.0);
        assert_eq!(coverage(b, radii, 1, 5), 0.0);
        let corner = coverage(b, radii, 2, 10);
        assert!(corner > 0.0 && corner < 1.0, "{corner}");
        assert_eq!(corner, coverage(b, radii, 21, 10));
        // Past the curve, nothing.
        assert_eq!(coverage(b, radii, 2, 11), 0.0);
        // Inside the curve, near its centre, whole.
        assert_eq!(coverage(b, radii, 5, 8), 1.0);

        let red = rgb(200, 0, 0);
        let mut c = Canvas::new(Rect::from_min_size(Pos2::ZERO, vec2(24.0, 12.0)), 1.0);
        c.fill_px(whole(24, 12), rgb(0, 0, 200));
        c.rounded_rows(b, radii, |_| rgb(0, 200, 0));
        c.ring(b, radii, 1, red);
        assert_eq!(c.get(2, 0), red, "the left edge");
        assert_eq!(c.get(12, 0), red, "the top edge");
        assert_eq!(c.get(3, 1), rgb(0, 200, 0), "the face");
        assert_eq!(c.get(1, 5), rgb(0, 0, 200), "outside");
        let at_corner = c.get(2, 10);
        assert_eq!(at_corner.a(), 255);
        assert_ne!(at_corner, red);
        assert_ne!(at_corner, rgb(0, 0, 200));
        assert_eq!(at_corner, c.get(21, 10));
        assert_eq!(c.get(2, 11), rgb(0, 0, 200), "past the curve");
    }

    /// The title's glow, as egui's shadow: full inside, nothing beyond half its blur outside the
    /// box, and halfway at the box's edge.
    #[test]
    fn a_glow_falls_off_across_its_edge() {
        let white = Color32::WHITE;
        let mut c = Canvas::new(Rect::from_min_size(Pos2::ZERO, vec2(80.0, 32.0)), 1.0);
        c.glow(
            Rect::from_min_max(pos2(20.0, 8.0), pos2(60.0, 24.0)),
            2.0,
            8.0,
            white,
        );
        assert_eq!(c.get(40, 16).a(), 255);
        assert_eq!(c.get(40, 1).a(), 0);
        assert_eq!(c.get(5, 16).a(), 0);
        // Half a pixel outside: 0.5 - 0.5 / 8 of it.
        assert_eq!(c.get(19, 16).a(), 112);
        // Mirrored.
        assert_eq!(c.get(60, 16), c.get(19, 16));
    }

    /// The shape: a run per colour per row, equal rows one quad, transparent pixels none; every
    /// vertex on a whole pixel and every quad opaque.
    #[test]
    fn the_shape_is_whole_pixel_opaque_quads() {
        let ppp = 1.25;
        let mut c = Canvas::new(Rect::from_min_size(Pos2::ZERO, vec2(40.0, 8.0)), ppp);
        c.fill(
            Rect::from_min_size(Pos2::ZERO, vec2(40.0, 8.0)),
            rgb(9, 9, 9),
        );
        c.fill(
            Rect::from_min_max(pos2(8.0, 0.0), pos2(16.0, 4.0)),
            Color32::from_rgba_premultiplied(40, 0, 0, 40),
        );
        let egui::Shape::Mesh(mesh) = c.compose() else {
            panic!("a mesh")
        };
        // Rows 0..5: three runs; rows 5..10: one.
        assert_eq!(mesh.vertices.len(), 4 * 4);
        for v in &mesh.vertices {
            assert_eq!(v.color.a(), 255);
            for p in [v.pos.x * ppp, v.pos.y * ppp] {
                assert!((p - p.round()).abs() < 1e-4, "{p} isn't a whole pixel");
            }
        }
    }

    /// A disc (GNOME's and KDE's round caption buttons): full inside, nothing outside its box's
    /// corners, its edge pixels a fixed share of the colour, the same in each quarter (mirrored),
    /// its area within a pixel of a circle's; every pixel opaque over the bar.
    #[test]
    fn a_disc_is_covered_on_the_processor() {
        let bar = rgb(0xeb, 0xeb, 0xeb);
        let face = Color32::from_rgba_premultiplied(5, 5, 5, 26);
        for d in [18, 22, 24, 30] {
            let mut c = Canvas::new(Rect::from_min_size(Pos2::ZERO, vec2(40.0, 40.0)), 1.0);
            c.fill_px(whole(40, 40), bar);
            c.disc(
                Px {
                    x0: 3,
                    y0: 5,
                    x1: 3 + d,
                    y1: 5 + d,
                },
                face,
            );
            let at = |x: i32, y: i32| c.get(3 + x, 5 + y);
            // The middle is the face over the bar; the box's corners and outside it, the bar.
            assert_eq!(at(d / 2, d / 2), over(bar, face), "{d}");
            assert_eq!(at(0, 0), bar, "{d}");
            assert_eq!(at(d - 1, d - 1), bar, "{d}");
            assert_eq!(at(-1, d / 2), bar, "{d}");
            assert_eq!(at(d, d / 2), bar, "{d}");
            for y in 0..d {
                for x in 0..d {
                    let p = at(x, y);
                    assert_eq!(p.a(), 255);
                    assert_eq!(p, at(d - 1 - x, y), "{d}: {x},{y} mirrored");
                    assert_eq!(p, at(x, d - 1 - y), "{d}: {x},{y} flipped");
                    assert_eq!(p, at(y, x), "{d}: {x},{y} transposed");
                }
            }
            let area: u32 = (0..d)
                .flat_map(|y| (0..d).map(move |x| disc_coverage(d, d, x, y)))
                .sum();
            let circle = std::f64::consts::PI * (d as f64 / 2.0).powi(2);
            assert!((area as f64 / 64.0 - circle).abs() < 1.0, "{d}: {area}");
        }
        // A transparent colour or an empty box paints nothing.
        let mut c = Canvas::new(Rect::from_min_size(Pos2::ZERO, vec2(4.0, 4.0)), 1.0);
        c.disc(whole(4, 4), Color32::TRANSPARENT);
        c.disc(whole(0, 4), face);
        assert!(c.ops.is_empty());
    }

    /// A picture of the box's size goes in pixel for pixel, tinted; a picture twice the size is
    /// averaged two by two, as a renderer's filter samples it.
    #[test]
    fn pictures_go_in_pixel_for_pixel_or_resampled() {
        let mut c = Canvas::new(Rect::from_min_size(Pos2::ZERO, vec2(2.0, 1.0)), 1.0);
        c.fill(
            Rect::from_min_size(Pos2::ZERO, vec2(2.0, 1.0)),
            rgb(0, 0, 0),
        );
        let img = Arc::new(ColorImage::new(
            [2, 1],
            vec![
                Color32::WHITE,
                Color32::from_rgba_premultiplied(128, 128, 128, 128),
            ],
        ));
        c.picture(whole(2, 1), &img, rgb(255, 0, 0));
        assert_eq!(c.get(0, 0), rgb(255, 0, 0));
        assert_eq!(c.get(1, 0), rgb(128, 0, 0));
        let big = ColorImage::new(
            [2, 2],
            vec![
                Color32::WHITE,
                Color32::BLACK,
                Color32::WHITE,
                Color32::BLACK,
            ],
        );
        let small = resampled(&big, [1, 1]);
        // Half white, half black, on the values as they are: 127.5, rounded up.
        assert_eq!(small.pixels[0], rgb(128, 128, 128));
    }

    /// One frame of ctx, its texture changes dropped (no renderer here).
    fn pass(ctx: &egui::Context, run: impl FnMut(&egui::Context)) {
        let mut out = ctx.run_pass(egui::RawInput::default(), run);
        out.textures_delta.clear();
    }

    fn composed() -> usize {
        COMPOSED.with(|n| n.get())
    }

    /// A window's canvas painted as on its last frame gives that frame's shape again without
    /// working out a pixel; any change (a colour, a picture, the size) works it out anew.
    #[test]
    fn an_unchanged_canvas_is_composed_once() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("a title bar");
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 32.0));
        let icon = Arc::new(ColorImage::new([2, 2], vec![Color32::WHITE; 4]));
        let paint = |bar: Color32, icon: &Arc<ColorImage>, rect: Rect| {
            let mut c = Canvas::new(rect, 2.0);
            c.fill(rect, bar);
            c.picture(
                Px {
                    x0: 4,
                    y0: 4,
                    x1: 8,
                    y1: 8,
                },
                icon,
                Color32::WHITE,
            );
            c
        };
        let before = composed();
        let first = paint(rgb(1, 2, 3), &icon, rect).shape(&ctx, id);
        assert_eq!(composed(), before + 1);
        let again = paint(rgb(1, 2, 3), &icon, rect).shape(&ctx, id);
        assert_eq!(
            composed(),
            before + 1,
            "an unchanged bar is worked out again"
        );
        let (egui::Shape::Mesh(a), egui::Shape::Mesh(b)) = (&first, &again) else {
            panic!("meshes")
        };
        assert!(Arc::ptr_eq(a, b));
        let _ = paint(rgb(1, 2, 4), &icon, rect).shape(&ctx, id);
        assert_eq!(composed(), before + 2);
        let other = Arc::new(ColorImage::new([2, 2], vec![Color32::WHITE; 4]));
        let _ = paint(rgb(1, 2, 4), &other, rect).shape(&ctx, id);
        assert_eq!(composed(), before + 3);
        let _ = paint(rgb(1, 2, 4), &other, rect.expand2(vec2(1.0, 0.0))).shape(&ctx, id);
        assert_eq!(composed(), before + 4);
        // Another window's bar is kept apart.
        let _ = paint(rgb(1, 2, 3), &icon, rect).shape(&ctx, egui::Id::unique("another"));
        let _ = paint(rgb(1, 2, 4), &other, rect.expand2(vec2(1.0, 0.0))).shape(&ctx, id);
        assert_eq!(composed(), before + 5);
    }

    /// A title is laid out under one set of fonts and read from that atlas; after the fonts
    /// change (View → Font picks another file under the same family), the same title is read
    /// again from the new atlas, not given the old glyphs.
    #[test]
    fn a_title_is_read_again_after_the_fonts_change() {
        let ctx = egui::Context::default();
        let font = egui::FontId::proportional(14.0);
        let title = "Mister Download Manager";
        let read = |ctx: &egui::Context| {
            let mut out = None;
            pass(ctx, |ctx| {
                let galley =
                    ctx.fonts_mut(|f| f.layout_no_wrap(title.into(), font.clone(), Color32::WHITE));
                let first = text_pixels(ctx, &galley, Color32::WHITE, 1.0);
                let again = text_pixels(ctx, &galley, Color32::WHITE, 1.0);
                assert!(Arc::ptr_eq(&first, &again), "a title is read once");
                out = Some((first, ctx.fonts(|f| f.atlas_generation())));
            });
            out.expect("the pass ran")
        };
        let (before, generation) = read(&ctx);
        assert!(!before.is_empty());
        // The same family, another font file in it.
        let mut fonts = egui::FontDefinitions::default();
        let mono = fonts.families[&egui::FontFamily::Monospace][0].clone();
        fonts
            .families
            .insert(egui::FontFamily::Proportional, vec![mono]);
        ctx.set_fonts(fonts);
        pass(&ctx, |_| {});
        let (after, changed) = read(&ctx);
        assert_ne!(generation, changed, "new fonts, a new atlas");
        assert!(!Arc::ptr_eq(&before, &after));
        assert_ne!(*before, *after, "the old font's glyphs");
    }

    /// What a title bar costs, measured (not a check: run it with `cargo test --release -p
    /// mdm-app --lib pixels::tests::title_bar_cost -- --ignored --nocapture`): a maximized
    /// window's bar at 100 % and 200 % worked out from nothing, given again unchanged, and a new
    /// title read from the atlas.
    #[test]
    #[ignore = "a measurement, for the PR's numbers"]
    fn title_bar_cost() {
        use std::time::Instant;
        let ctx = egui::Context::default();
        let glyph = Arc::new(ColorImage::new([20, 20], vec![Color32::WHITE; 400]));
        let icon = Arc::new(ColorImage::new([32, 32], vec![rgb(30, 160, 60); 1024]));
        for ppp in [1.0f32, 2.0] {
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 32.0));
            let mut runs = 0;
            let mut fresh = std::time::Duration::ZERO;
            let mut kept = std::time::Duration::ZERO;
            let mut read = std::time::Duration::ZERO;
            ctx.set_pixels_per_point(ppp);
            pass(&ctx, |ctx| {
                for i in 0..200 {
                    let title = format!("{i}% file-{i}.zip - Mister Download Manager");
                    let galley = ctx.fonts_mut(|f| {
                        f.layout_no_wrap(title, egui::FontId::proportional(12.0), Color32::WHITE)
                    });
                    let t = Instant::now();
                    let text = text_pixels(ctx, &galley, Color32::WHITE, ppp);
                    read += t.elapsed();
                    let paint = || {
                        let mut c = Canvas::new(rect, ppp);
                        c.fill(rect, rgb(0x26, 0x72, 0xec));
                        for k in 0..3 {
                            let face = Rect::from_min_size(
                                pos2(1920.0 - 46.0 * (k + 1) as f32, 0.0),
                                vec2(46.0, 32.0),
                            );
                            c.fill(face, Color32::from_rgba_premultiplied(15, 15, 15, 15));
                            let at =
                                c.to_px(Rect::from_center_size(face.center(), vec2(10.0, 10.0)));
                            c.picture(at, &glyph, Color32::WHITE);
                        }
                        c.picture(
                            c.to_px(Rect::from_min_size(pos2(8.0, 8.0), vec2(16.0, 16.0))),
                            &icon,
                            Color32::WHITE,
                        );
                        c.ops.push(Op::Text(40, 8, text.clone()));
                        c
                    };
                    let id = egui::Id::unique(("bar", ppp.to_bits(), i));
                    let t = Instant::now();
                    let _ = std::hint::black_box(paint().shape(ctx, id));
                    fresh += t.elapsed();
                    let t = Instant::now();
                    let _ = std::hint::black_box(paint().shape(ctx, id));
                    kept += t.elapsed();
                    runs += 1;
                }
            });
            let per = |d: std::time::Duration| d.as_secs_f64() * 1e6 / runs as f64;
            let atlas = ctx.fonts(|f| f.font_image_size());
            println!(
                "{}x{} px at {ppp}: worked out {:.0} us, unchanged {:.1} us, a new title read {:.1} us (atlas {}x{})",
                (1920.0 * ppp) as i32,
                (32.0 * ppp) as i32,
                per(fresh),
                per(kept),
                per(read),
                atlas[0],
                atlas[1],
            );
        }
        // A new title's read doesn't grow with the atlas (it reads only the glyphs' texels, in
        // place); a copy of the atlas, as `FontsView::image` makes, does.
        // (In one pass: the next one would start from an empty atlas, as egui clears one that
        // is more than 80 % full when a pass begins.)
        ctx.set_pixels_per_point(1.0);
        let text: String = (' '..='~').chain('\u{a1}'..='\u{17f}').collect();
        let (mut read, mut copy) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        let mut atlas = [0, 0];
        pass(&ctx, |ctx| {
            for size in (8..=160).step_by(4) {
                let _ = ctx.fonts_mut(|f| {
                    f.layout_no_wrap(
                        text.clone(),
                        egui::FontId::proportional(size as f32),
                        Color32::WHITE,
                    )
                });
            }
            atlas = ctx.fonts(|f| f.font_image_size());
            for i in 0..200 {
                let title = format!("{i}% another-{i}.iso - Mister Download Manager");
                let galley = ctx.fonts_mut(|f| {
                    f.layout_no_wrap(title, egui::FontId::proportional(12.0), Color32::WHITE)
                });
                let t = Instant::now();
                let _ = std::hint::black_box(text_pixels(ctx, &galley, Color32::WHITE, 1.0));
                read += t.elapsed();
            }
            for _ in 0..20 {
                let t = Instant::now();
                let _ = std::hint::black_box(ctx.fonts(|f| f.image()));
                copy += t.elapsed();
            }
        });
        println!(
            "atlas {}x{} ({:.0} MB): a new title read {:.1} us; a copy of the atlas would take {:.0} us",
            atlas[0],
            atlas[1],
            (atlas[0] * atlas[1] * 4) as f64 / 1e6,
            read.as_secs_f64() * 1e6 / 200.0,
            copy.as_secs_f64() * 1e6 / 20.0,
        );
    }
}
