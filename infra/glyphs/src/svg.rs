//! Strict validation and rasterization of BIMI logos (SVG Tiny PS).
//!
//! Validation is an allowlist: anything outside it rejects the whole file. The
//! rasterizer is built without text, fonts, raster images or file access, so a
//! mistake here still cannot load a font, a file or a URL.

use std::fmt;

use image::RgbaImage;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;
use roxmltree::{Document, NodeType, ParsingOptions};

use crate::raster::OUTPUT_SIZE;

const SVG_NS: &str = "http://www.w3.org/2000/svg";
/// Cap on nodes parsed, bounding validation and rendering work.
const MAX_NODES: u32 = 5_000;
const MAX_DEPTH: usize = 24;

const ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "defs",
    "title",
    "desc",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "linearGradient",
    "radialGradient",
    "stop",
];

const ATTRIBUTES: &[&str] = &[
    "id",
    "version",
    "baseProfile",
    "viewBox",
    "preserveAspectRatio",
    "width",
    "height",
    "x",
    "y",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "x1",
    "y1",
    "x2",
    "y2",
    "fx",
    "fy",
    "d",
    "points",
    "transform",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "opacity",
    "offset",
    "stop-color",
    "stop-opacity",
    "gradientUnits",
    "gradientTransform",
    "spreadMethod",
];

/// Why a logo was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SvgError {
    /// The file is not well-formed XML, or exceeds the node cap.
    Malformed,
    /// An element, attribute, value or construct outside the allowlist.
    Rejected(&'static str),
    /// The renderer could not produce an image.
    Render,
}

impl fmt::Display for SvgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("svg is not well-formed"),
            Self::Rejected(reason) => write!(f, "svg rejected: {reason}"),
            Self::Render => f.write_str("svg could not be rendered"),
        }
    }
}

impl std::error::Error for SvgError {}

/// Only same-document references (`url(#id)`) are allowed inside a value.
fn value_is_safe(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    if lower.contains("javascript:") || lower.contains("data:") || lower.contains("://") {
        return false;
    }
    lower
        .match_indices("url(")
        .all(|(index, _)| lower[index + 4..].trim_start().starts_with('#'))
}

fn check_node(node: roxmltree::Node<'_, '_>, depth: usize) -> Result<(), SvgError> {
    if depth > MAX_DEPTH {
        return Err(SvgError::Rejected("nesting is too deep"));
    }
    match node.node_type() {
        NodeType::Root | NodeType::Comment => {}
        NodeType::PI => return Err(SvgError::Rejected("processing instruction")),
        NodeType::Text => {
            let parent = node.parent_element().map(|parent| parent.tag_name().name());
            let text_allowed = matches!(parent, Some("title" | "desc"));
            if !text_allowed && !node.text().unwrap_or_default().trim().is_empty() {
                return Err(SvgError::Rejected("text content"));
            }
        }
        NodeType::Element => {
            let tag = node.tag_name();
            if tag.namespace() != Some(SVG_NS) || !ELEMENTS.contains(&tag.name()) {
                return Err(SvgError::Rejected("element outside the allowlist"));
            }
            for attribute in node.attributes() {
                if attribute.namespace().is_some() || !ATTRIBUTES.contains(&attribute.name()) {
                    return Err(SvgError::Rejected("attribute outside the allowlist"));
                }
                if attribute.name() == "stroke-dasharray" && attribute.value().trim() != "none" {
                    return Err(SvgError::Rejected("dashed stroke"));
                }
                if !value_is_safe(attribute.value()) {
                    return Err(SvgError::Rejected("external or scripted reference"));
                }
            }
        }
    }
    node.children()
        .try_for_each(|child| check_node(child, depth + 1))
}

/// Checks `bytes` against the SVG Tiny PS allowlist.
///
/// # Errors
/// Returns an [`SvgError`] describing the first problem found.
pub fn validate(bytes: &[u8]) -> Result<(), SvgError> {
    let text = std::str::from_utf8(bytes).map_err(|_| SvgError::Malformed)?;
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_NODES,
        entity_resolver: None,
    };
    let document = Document::parse_with_options(text, options).map_err(|_| SvgError::Malformed)?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" || root.tag_name().namespace() != Some(SVG_NS) {
        return Err(SvgError::Rejected("root is not an svg element"));
    }
    if root.attribute("version") != Some("1.2") || root.attribute("baseProfile") != Some("tiny-ps")
    {
        return Err(SvgError::Rejected("not SVG Tiny PS"));
    }
    check_node(document.root(), 0)
}

/// Validates and renders a logo into a 128x128 image, centered and uncropped.
///
/// # Errors
/// Returns an [`SvgError`] when the file is refused or cannot be rendered.
pub fn rasterize(bytes: &[u8]) -> Result<RgbaImage, SvgError> {
    validate(bytes)?;
    let tree =
        usvg::Tree::from_data(bytes, &usvg::Options::default()).map_err(|_| SvgError::Render)?;
    let size = tree.size();
    let (width, height) = (size.width(), size.height());
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return Err(SvgError::Render);
    }
    let edge = f32::from(u16::try_from(OUTPUT_SIZE).map_err(|_| SvgError::Render)?);
    let scale = (edge / width).min(edge / height);
    let transform = Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        (edge - width * scale) / 2.0,
        (edge - height * scale) / 2.0,
    );
    let mut pixmap = Pixmap::new(OUTPUT_SIZE, OUTPUT_SIZE).ok_or(SvgError::Render)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut straight = Vec::with_capacity(pixmap.data().len());
    for pixel in pixmap.pixels() {
        let color = pixel.demultiply();
        straight.extend_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    RgbaImage::from_raw(OUTPUT_SIZE, OUTPUT_SIZE, straight).ok_or(SvgError::Render)
}

#[cfg(test)]
mod tests {
    use super::{SvgError, rasterize, validate};

    const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?>"#;

    fn logo(body: &str) -> String {
        format!(
            r##"{HEAD}<svg xmlns="http://www.w3.org/2000/svg" version="1.2" baseProfile="tiny-ps" viewBox="0 0 100 100"><title>Example</title>{body}</svg>"##
        )
    }

    fn rejected(source: &str) {
        assert!(
            validate(source.as_bytes()).is_err(),
            "must be rejected: {source}"
        );
    }

    #[test]
    fn accepts_a_tiny_ps_logo_and_renders_it_centered() {
        let source = logo(
            r##"<defs><linearGradient id="g"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient></defs><rect x="10" y="10" width="80" height="80" fill="url(#g)"/>"##,
        );
        validate(source.as_bytes()).expect("valid");
        let image = rasterize(source.as_bytes()).expect("renders");
        assert_eq!(image.dimensions(), (128, 128));
        assert_eq!(image.get_pixel(64, 64)[3], 255, "the shape is opaque");
        assert_eq!(image.get_pixel(2, 2)[3], 0, "the margin stays transparent");
    }

    #[test]
    fn non_square_logos_are_fitted_not_cropped() {
        let source = format!(
            r##"{HEAD}<svg xmlns="http://www.w3.org/2000/svg" version="1.2" baseProfile="tiny-ps" viewBox="0 0 200 100"><rect width="200" height="100" fill="#123456"/></svg>"##
        );
        let image = rasterize(source.as_bytes()).expect("renders");
        assert_eq!(image.get_pixel(2, 64)[3], 255, "full width is used");
        assert_eq!(
            image.get_pixel(64, 5)[3],
            0,
            "vertical padding stays transparent"
        );
    }

    #[test]
    fn rejects_scripts_and_foreign_content() {
        rejected(&logo("<script>alert(1)</script>"));
        rejected(&logo(r#"<foreignObject width="10" height="10"/>"#));
        rejected(&logo("<style>rect{fill:red}</style>"));
        rejected(&logo(
            r#"<image width="1" height="1" href="https://evil.test/x.png"/>"#,
        ));
        rejected(&logo(
            r#"<a href="https://evil.test"><rect width="1" height="1"/></a>"#,
        ));
        rejected(&logo(r#"<animate attributeName="x" to="1"/>"#));
        rejected(&logo(r#"<text x="1" y="1">hi</text>"#));
    }

    #[test]
    fn rejects_references_event_handlers_and_namespaced_attributes() {
        rejected(&logo(r#"<rect width="1" height="1" onload="alert(1)"/>"#));
        rejected(&logo(
            r#"<rect width="1" height="1" fill="url(https://evil.test/x)"/>"#,
        ));
        rejected(&logo(
            r#"<rect width="1" height="1" fill="url( 'x.svg#a')"/>"#,
        ));
        rejected(&logo(r#"<rect width="1" height="1" style="fill:red"/>"#));
        rejected(&logo(
            r#"<rect width="1" height="1" fill="javascript:alert(1)"/>"#,
        ));
        rejected(&logo(
            r#"<path d="M0 0" xmlns:x="http://www.w3.org/1999/xlink" x:href="https://evil.test"/>"#,
        ));
        rejected(&logo(r##"<use href="#a"/>"##));
    }

    #[test]
    fn rejects_entities_doctypes_and_processing_instructions() {
        rejected(&format!(
            r##"{HEAD}<!DOCTYPE svg [<!ENTITY a "boom">]><svg xmlns="http://www.w3.org/2000/svg" version="1.2" baseProfile="tiny-ps">&a;</svg>"##
        ));
        rejected(&format!(
            r##"{HEAD}<?xml-stylesheet href="x.css"?><svg xmlns="http://www.w3.org/2000/svg" version="1.2" baseProfile="tiny-ps"/>"##
        ));
    }

    #[test]
    fn requires_the_tiny_ps_profile_and_the_svg_namespace() {
        rejected(&format!(
            r##"{HEAD}<svg xmlns="http://www.w3.org/2000/svg" version="1.1"><rect width="1" height="1"/></svg>"##
        ));
        rejected(&format!(
            r##"{HEAD}<svg xmlns="http://www.w3.org/2000/svg" version="1.2" baseProfile="full"/>"##
        ));
        rejected(r##"<svg version="1.2" baseProfile="tiny-ps"/>"##);
        rejected("not xml");
        rejected("");
        assert_eq!(validate(&[0xff, 0xfe, 0x00]), Err(SvgError::Malformed));
    }

    #[test]
    fn caps_nodes_and_nesting() {
        let wide = logo(&"<rect width=\"1\" height=\"1\"/>".repeat(6_000));
        assert_eq!(validate(wide.as_bytes()), Err(SvgError::Malformed));
        let deep = logo(&format!("{}{}", "<g>".repeat(40), "</g>".repeat(40)));
        assert!(matches!(
            validate(deep.as_bytes()),
            Err(SvgError::Rejected(_))
        ));
    }
}
