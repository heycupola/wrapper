//! Deterministic, offline brand exports. The logo geometry and all dimensions
//! are specified in packages/brand/BRAND.md. No OS font lookup or browser.

use anyhow::{Context, Result, ensure};
use std::fmt::Write;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};
use ttf_parser::{Face, OutlineBuilder};

const MARK: &str = "M0 0H16V4H4V16H0ZM6 6H16V16H6Z";
type Rgb = [u8; 3];
const DARK: Rgb = [15, 13, 10];
const INK: Rgb = [243, 237, 224];
const MUTED: Rgb = [163, 154, 136];
const AMBER: Rgb = [255, 178, 36];
const FONTS: [&str; 5] = [
    "Geist-Regular.ttf",
    "Geist-SemiBold.ttf",
    "GeistMono-Regular.ttf",
    "GeistMono-SemiBold.ttf",
    "OFL.txt",
];
pub(super) const WEB_FONTS: [&str; 5] = [
    "cal-sans-latin.woff2",
    "manrope-latin.woff2",
    "geist-mono-latin.woff2",
    "WEBFONTS.txt",
    "OFL.txt",
];

fn opaque([r, g, b]: Rgb) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

fn rect(image: &mut Pixmap, x: f32, y: f32, width: f32, height: f32, color: Rgb) {
    let mut paint = Paint::default();
    paint.set_color(opaque(color));
    image.fill_rect(
        Rect::from_xywh(x, y, width, height).unwrap(),
        &paint,
        Transform::identity(),
        None,
    );
}

fn mark(image: &mut Pixmap, x: f32, y: f32, size: f32) {
    let unit = size / 16.;
    rect(image, x, y, size, 4. * unit, INK);
    rect(image, x, y + 4. * unit, 4. * unit, 12. * unit, INK);
    rect(
        image,
        x + 6. * unit,
        y + 6. * unit,
        10. * unit,
        10. * unit,
        INK,
    );
}

fn icon(side: u32) -> Pixmap {
    let mut image = Pixmap::new(side, side).unwrap();
    image.fill(opaque(DARK));
    let size = ((side * 3 / 5) / 8 * 8) as f32;
    let inset = (side as f32 - size) / 2.;
    mark(&mut image, inset, inset, size);
    image
}

fn png(image: &Pixmap, file: &Path, rounded: bool) -> Result<()> {
    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create(file)?),
        image.width(),
        image.height(),
    );
    encoder.set_color(if rounded {
        png::ColorType::Rgba
    } else {
        png::ColorType::Rgb
    });
    encoder.set_depth(png::BitDepth::Eight);
    let mut bytes = Vec::new();
    let w = image.width();
    let radius = w as f32 * 0.21875;
    for (i, p) in image.pixels().iter().enumerate() {
        bytes.extend([p.red(), p.green(), p.blue()]);
        if rounded {
            let edge = |v: u32| (radius - v.min(w - v - 1) as f32 - 0.5).max(0.);
            let distance = edge(i as u32 % w).hypot(edge(i as u32 / w));
            bytes.push(((radius + 0.5 - distance).clamp(0., 1.) * 255.).round() as u8);
        }
    }
    let mut output = encoder.write_header()?;
    output.write_image_data(&bytes)?;
    output.finish()?;
    Ok(())
}

/// Emit the same glyphs for the outlined SVG wordmark and social cards.
struct Lettering {
    x: f32,
    y: f32,
    scale: f32,
    path: PathBuilder,
    svg: String,
}

impl Lettering {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.scale, self.y - y * self.scale)
    }
}

impl OutlineBuilder for Lettering {
    fn move_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.path.move_to(x, y);
        write!(self.svg, "M{x:.2} {y:.2}").unwrap();
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let (x, y) = self.point(x, y);
        self.path.line_to(x, y);
        write!(self.svg, "L{x:.2} {y:.2}").unwrap();
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b) = self.point(x1, y1);
        let (x, y) = self.point(x, y);
        self.path.quad_to(a, b, x, y);
        write!(self.svg, "Q{a:.2} {b:.2} {x:.2} {y:.2}").unwrap();
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b) = self.point(x1, y1);
        let (c, d) = self.point(x2, y2);
        let (x, y) = self.point(x, y);
        self.path.cubic_to(a, b, c, d, x, y);
        write!(self.svg, "C{a:.2} {b:.2} {c:.2} {d:.2} {x:.2} {y:.2}").unwrap();
    }
    fn close(&mut self) {
        self.path.close();
        self.svg.push('Z');
    }
}

fn lettering(
    font: &Face<'_>,
    size: f32,
    x: f32,
    baseline: f32,
    spacing: f32,
    text: &str,
) -> Lettering {
    let scale = size / f32::from(font.units_per_em());
    let mut out = Lettering {
        x,
        y: baseline,
        scale,
        path: PathBuilder::new(),
        svg: String::new(),
    };
    for c in text.chars() {
        let glyph = font.glyph_index(c).expect("bundled glyph");
        font.outline_glyph(glyph, &mut out);
        out.x += f32::from(font.glyph_hor_advance(glyph).unwrap()) * scale + spacing;
    }
    out
}

fn lockup(font: &Face<'_>, size: f32, x: f32, y: f32) -> Lettering {
    let em = size / 0.93;
    let xheight = f32::from(font.x_height().unwrap()) * em / f32::from(font.units_per_em());
    lettering(
        font,
        em,
        x + size * 1.85,
        y + (size + xheight) / 2.,
        0.,
        "wrapper",
    )
}

fn fill(image: &mut Pixmap, text: Lettering, color: Rgb) {
    let mut paint = Paint::default();
    paint.set_color(opaque(color));
    image.fill_path(
        &text.path.finish().unwrap(),
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}

fn social(mono: &Face<'_>, bold: &Face<'_>, regular: &Face<'_>, docs: bool) -> Pixmap {
    let mut image = Pixmap::new(1200, 630).unwrap();
    image.fill(opaque(DARK));
    mark(&mut image, 80., 76., 40.);
    fill(&mut image, lockup(mono, 40., 80., 76.), INK);
    let (first, second, supporting) = if docs {
        (
            "Wrapper",
            "documentation.",
            "Install the CLI. Pair your devices. Share a terminal.",
        )
    } else {
        (
            "Your AI agents,",
            "from any device.",
            "Run them on a VPS. Rejoin from a laptop or phone.",
        )
    };
    fill(
        &mut image,
        lettering(bold, 110., 76., 296., -4., first),
        INK,
    );
    let line = lettering(bold, 110., 76., 414., -4., second);
    rect(&mut image, line.x.round() + 18., 333., 45., 81., AMBER);
    fill(&mut image, line, INK);
    fill(
        &mut image,
        lettering(regular, 36., 80., 540., -0.6, supporting),
        MUTED,
    );
    image
}

fn fonts(from: &Path, to: &Path, files: &[&str]) -> Result<()> {
    fs::create_dir_all(to)?;
    for file in files {
        fs::copy(from.join(file), to.join(file))?;
    }
    Ok(())
}

pub fn generate(root: &Path, mobile: Option<&String>) -> Result<()> {
    let web = root.join("apps/web/static");
    let docs = root.join("apps/docs/src");
    let brand = root.join("packages/brand");
    let source = web.join("fonts");
    let mono_bytes = fs::read(source.join(FONTS[3]))?;
    let bold_bytes = fs::read(source.join(FONTS[1]))?;
    let regular_bytes = fs::read(source.join(FONTS[0]))?;
    let face = |bytes| Face::parse(bytes, 0).ok().context("invalid bundled font");
    let mono = face(&mono_bytes)?;
    let bold = face(&bold_bytes)?;
    let regular = face(&regular_bytes)?;
    let word = lockup(&mono, 16., 0., 0.);
    let logo = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 -1 {:.2} 20" fill="currentColor" aria-hidden="true"><path d="{MARK}"/><path d="{}"/></svg>"#,
        word.x, word.svg
    );
    fs::write(web.join("lockup.svg"), &logo)?;
    fs::write(docs.join("images/lockup.svg"), &logo)?;
    fs::write(brand.join("lockup.svg"), &logo)?;
    let svg = |color: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" width="64" height="64"><path fill="{color}" d="{MARK}"/></svg>"#
        )
    };
    for (mode, color) in [("dark", "#F3EDE0"), ("light", "#1A1610")] {
        fs::write(docs.join(format!("images/mark-on-{mode}.svg")), svg(color))?;
        fs::write(brand.join(format!("mark-on-{mode}.svg")), svg(color))?;
    }
    fs::copy(
        root.join("apps/docs/theme/favicon.svg"),
        web.join("favicon.svg"),
    )?;
    for size in [16, 32, 48, 180, 192, 512] {
        let name = if size == 180 {
            "apple-touch-icon.png".into()
        } else {
            format!("icon-{size}.png")
        };
        png(&icon(size), &web.join(name), size < 180)?;
    }
    fs::copy(
        web.join("icon-32.png"),
        root.join("apps/docs/theme/favicon.png"),
    )?;
    png(&icon(1024), &brand.join("app-icon.png"), false)?;
    png(
        &social(&mono, &bold, &regular, false),
        &web.join("og.png"),
        false,
    )?;
    png(
        &social(&mono, &bold, &regular, true),
        &docs.join("og-docs.png"),
        false,
    )?;
    fonts(&source, &docs.join("fonts"), &WEB_FONTS)?;
    if let Some(path) = mobile {
        let resources = Path::new(path).join("WrapperMobile/Resources");
        let assets = resources.join("Assets.xcassets");
        ensure!(
            assets.join("AppIcon.appiconset/Contents.json").is_file(),
            "expected a WrapperMobile checkout"
        );
        fs::copy(
            brand.join("app-icon.png"),
            assets.join("AppIcon.appiconset/wrapper-app-icon.png"),
        )?;
        for mode in ["dark", "light"] {
            fs::copy(
                brand.join(format!("mark-on-{mode}.svg")),
                assets.join(format!("WrapperMark.imageset/wrapper-mark-{mode}.svg")),
            )?;
        }
        fonts(&source, &resources.join("Fonts"), &FONTS)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ios_icon_is_opaque_and_pixel_aligned() {
        let image = icon(1024);
        assert!(image.pixels().iter().all(|p| p.alpha() == 255));
        let pixel = |x, y| image.pixel(x, y).unwrap().demultiply();
        assert_eq!(pixel(208, 208).red(), 243);
        assert_eq!(pixel(360, 360).red(), 15);
        assert_eq!(pixel(436, 436).red(), 243);
        assert_eq!(pixel(815, 815).red(), 243);
        assert_eq!(pixel(816, 816).red(), 15);
    }
}
