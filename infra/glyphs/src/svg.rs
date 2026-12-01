//! Strict validation and rasterization of BIMI logos (SVG Tiny PS) and site icons.
//!
//! Validation is an allowlist: anything outside it rejects the whole file. The
//! rasterizer is built without text, fonts, raster images or file access, so a
//! mistake here still cannot load a font, a file or a URL.

use std::collections::HashMap;
use std::fmt;

use image::RgbaImage;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;
use roxmltree::{Document, NodeType, ParsingOptions};

use crate::raster::OUTPUT_SIZE;

/// Edge of the image a logo is drawn into, larger than the output so cropping its
/// margins does not blur it.
const RENDER_SIZE: u32 = 2 * OUTPUT_SIZE;
const MAX_SITE_BYTES: usize = 128 * 1024;
const MAX_SITE_NODES: u32 = 1_000;
const MAX_SITE_CLIPS: usize = 32;
const MAX_SITE_LAYERS: usize = 128;

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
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

const SITE_ELEMENTS: &[&str] = &["clipPath", "symbol", "use", "style", "metadata"];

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

#[derive(Clone, Copy, Eq, PartialEq)]
enum Profile {
    TinyPs,
    Site,
}

fn check_tiny_ps_element(node: roxmltree::Node<'_, '_>) -> Result<(), SvgError> {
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
    Ok(())
}

fn check_node(
    node: roxmltree::Node<'_, '_>,
    depth: usize,
    profile: Profile,
) -> Result<(), SvgError> {
    if depth > MAX_DEPTH {
        return Err(SvgError::Rejected("nesting is too deep"));
    }
    match node.node_type() {
        NodeType::Root | NodeType::Comment => {}
        NodeType::PI => return Err(SvgError::Rejected("processing instruction")),
        NodeType::Text => {
            let parent = node.parent_element().map(|parent| parent.tag_name().name());
            let text_allowed = matches!(parent, Some("title" | "desc"))
                || (profile == Profile::Site && parent == Some("style"));
            if !text_allowed && !node.text().unwrap_or_default().trim().is_empty() {
                return Err(SvgError::Rejected("text content"));
            }
        }
        NodeType::Element => match profile {
            Profile::TinyPs => check_tiny_ps_element(node)?,
            Profile::Site => {
                if !is_drawn_namespace(node) || node.tag_name().name() == "metadata" {
                    return check_ignored_subtree(node);
                }
                check_site_element(node)?;
                if node.tag_name().name() == "style" {
                    check_stylesheet(node)?;
                }
            }
        },
    }
    node.children()
        .try_for_each(|child| check_node(child, depth + 1, profile))
}

fn parse_document(text: &str, nodes_limit: u32) -> Result<Document<'_>, SvgError> {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit,
        entity_resolver: None,
    };
    let document = Document::parse_with_options(text, options).map_err(|_| SvgError::Malformed)?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" || root.tag_name().namespace() != Some(SVG_NS) {
        return Err(SvgError::Rejected("root is not an svg element"));
    }
    Ok(document)
}

/// Checks `bytes` against the SVG Tiny PS allowlist.
///
/// # Errors
/// Returns an [`SvgError`] describing the first problem found.
pub fn validate(bytes: &[u8]) -> Result<(), SvgError> {
    let text = std::str::from_utf8(bytes).map_err(|_| SvgError::Malformed)?;
    let document = parse_document(text, MAX_NODES)?;
    let root = document.root_element();
    if root.attribute("version") != Some("1.2") || root.attribute("baseProfile") != Some("tiny-ps")
    {
        return Err(SvgError::Rejected("not SVG Tiny PS"));
    }
    check_node(document.root(), 0, Profile::TinyPs)
}

fn check_site_element(node: roxmltree::Node<'_, '_>) -> Result<(), SvgError> {
    let name = node.tag_name().name();
    if !ELEMENTS.contains(&name) && !SITE_ELEMENTS.contains(&name) {
        return Err(SvgError::Rejected("element outside the allowlist"));
    }
    for attribute in node.attributes() {
        if attribute.name() == "href" {
            if !attribute.value().trim_start().starts_with('#') {
                return Err(SvgError::Rejected("external or scripted reference"));
            }
        } else if attribute.namespace().is_none() {
            if attribute.name().starts_with("on") {
                return Err(SvgError::Rejected("event handler"));
            }
            if !value_is_safe(attribute.value()) {
                return Err(SvgError::Rejected("external or scripted reference"));
            }
        }
    }
    Ok(())
}

/// The renderer treats an element without a namespace as SVG.
fn is_drawn_namespace(node: roxmltree::Node<'_, '_>) -> bool {
    node.tag_name()
        .namespace()
        .is_none_or(|namespace| namespace == SVG_NS)
}

/// The target the renderer follows: a plain `href` wins over `xlink:href`.
fn href<'a>(node: roxmltree::Node<'a, '_>) -> Option<&'a str> {
    let find = |namespace: Option<&str>| {
        node.attributes()
            .find(|attribute| attribute.name() == "href" && attribute.namespace() == namespace)
    };
    find(None)
        .or_else(|| find(Some(XLINK_NS)))
        .and_then(|attribute| attribute.value().trim().strip_prefix('#'))
}

/// The renderer reads stylesheets and reuse targets from the whole file, so a skipped
/// subtree may hold neither.
fn check_ignored_subtree(node: roxmltree::Node<'_, '_>) -> Result<(), SvgError> {
    let reaches_drawing = node
        .descendants()
        .filter(roxmltree::Node::is_element)
        .any(|child| {
            child.tag_name().name() == "style"
                || (is_drawn_namespace(child) && child.attribute("id").is_some())
        });
    if reaches_drawing {
        Err(SvgError::Rejected("ignored content affects the drawing"))
    } else {
        Ok(())
    }
}

fn check_stylesheet(node: roxmltree::Node<'_, '_>) -> Result<(), SvgError> {
    let text: String = node
        .children()
        .filter(roxmltree::Node::is_text)
        .filter_map(|child| child.text())
        .collect();
    if value_is_safe(&text) {
        Ok(())
    } else {
        Err(SvgError::Rejected("external or scripted reference"))
    }
}

/// `<use>` copies its target, so targets may not copy again and the copies share the
/// node budget.
fn check_references(document: &Document<'_>) -> Result<(), SvgError> {
    let is_use = |node: &roxmltree::Node<'_, '_>| {
        node.is_element() && node.tag_name().name() == "use" && is_drawn_namespace(*node)
    };
    let mut targets = HashMap::new();
    for node in document.descendants().filter(roxmltree::Node::is_element) {
        if let Some(id) = node.attribute("id") {
            targets.entry(id).or_insert(node);
        }
    }
    let mut sizes = HashMap::new();
    let mut expanded = document.descendants().count();
    for node in document.descendants().filter(is_use) {
        let Some((id, target)) = href(node).and_then(|id| Some((id, targets.get(id)?))) else {
            continue;
        };
        let size = match sizes.get(id) {
            Some(size) => *size,
            None => {
                if target.descendants().any(|child| is_use(&child)) {
                    return Err(SvgError::Rejected("nested reuse"));
                }
                let size = target.descendants().count();
                sizes.insert(id, size);
                size
            }
        };
        expanded = expanded.saturating_add(size);
        if expanded > MAX_SITE_NODES as usize {
            return Err(SvgError::Rejected("too much reuse"));
        }
    }
    Ok(())
}

#[derive(Default)]
struct Cost {
    nodes: usize,
    clips: usize,
    layers: usize,
}

/// Judges what the renderer will actually draw, after any CSS has been applied.
fn check_drawing(group: &usvg::Group, cost: &mut Cost) -> Result<(), SvgError> {
    if !group.filters().is_empty() || group.mask().is_some() {
        return Err(SvgError::Rejected("filter or mask"));
    }
    if let Some(clip) = group.clip_path() {
        cost.clips += 1;
        if clip.clip_path().is_some() {
            return Err(SvgError::Rejected("chained clipping"));
        }
        check_drawing(clip.root(), cost)?;
    }
    if group.should_isolate() {
        cost.layers += 1;
    }
    for node in group.children() {
        cost.nodes += 1;
        if cost.nodes > MAX_SITE_NODES as usize
            || cost.clips > MAX_SITE_CLIPS
            || cost.layers > MAX_SITE_LAYERS
        {
            return Err(SvgError::Rejected("too much to draw"));
        }
        match node {
            usvg::Node::Group(child) => check_drawing(child, cost)?,
            usvg::Node::Path(path) => {
                if path
                    .stroke()
                    .is_some_and(|stroke| stroke.dasharray().is_some())
                {
                    return Err(SvgError::Rejected("dashed stroke"));
                }
                let paints = [
                    path.fill().map(usvg::Fill::paint),
                    path.stroke().map(usvg::Stroke::paint),
                ];
                if paints
                    .into_iter()
                    .flatten()
                    .any(|paint| matches!(paint, usvg::Paint::Pattern(_)))
                {
                    return Err(SvgError::Rejected("pattern"));
                }
            }
            usvg::Node::Image(_) | usvg::Node::Text(_) => {
                return Err(SvgError::Rejected("image or text"));
            }
        }
    }
    Ok(())
}

fn parse_tree(bytes: &[u8]) -> Result<usvg::Tree, SvgError> {
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    };
    usvg::Tree::from_data(bytes, &options).map_err(|_| SvgError::Render)
}

fn render(tree: &usvg::Tree) -> Result<RgbaImage, SvgError> {
    let size = tree.size();
    let (width, height) = (size.width(), size.height());
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return Err(SvgError::Render);
    }
    let edge = f32::from(u16::try_from(RENDER_SIZE).map_err(|_| SvgError::Render)?);
    let scale = (edge / width).min(edge / height);
    let transform = Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        (edge - width * scale) / 2.0,
        (edge - height * scale) / 2.0,
    );
    let mut pixmap = Pixmap::new(RENDER_SIZE, RENDER_SIZE).ok_or(SvgError::Render)?;
    resvg::render(tree, transform, &mut pixmap.as_mut());
    let mut straight = Vec::with_capacity(pixmap.data().len());
    for pixel in pixmap.pixels() {
        let color = pixel.demultiply();
        straight.extend_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    RgbaImage::from_raw(RENDER_SIZE, RENDER_SIZE, straight).ok_or(SvgError::Render)
}

/// Validates and renders a BIMI logo, centered and uncropped, at twice the output size.
///
/// # Errors
/// Returns an [`SvgError`] when the file is refused or cannot be rendered.
pub fn rasterize(bytes: &[u8]) -> Result<RgbaImage, SvgError> {
    validate(bytes)?;
    render(&parse_tree(bytes)?)
}

/// Validates and renders a site's SVG icon, which need not follow SVG Tiny PS.
///
/// # Errors
/// Returns an [`SvgError`] when the file is refused or cannot be rendered.
pub fn rasterize_site(bytes: &[u8]) -> Result<RgbaImage, SvgError> {
    if bytes.len() > MAX_SITE_BYTES {
        return Err(SvgError::Rejected("file is too large"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| SvgError::Malformed)?;
    let document = parse_document(text, MAX_SITE_NODES)?;
    check_node(document.root(), 0, Profile::Site)?;
    check_references(&document)?;
    let tree = parse_tree(bytes)?;
    check_drawing(tree.root(), &mut Cost::default())?;
    render(&tree)
}

#[cfg(test)]
mod tests {
    use super::{SvgError, check_references, parse_document, rasterize, rasterize_site, validate};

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
        assert_eq!(image.dimensions(), (256, 256));
        assert_eq!(image.get_pixel(128, 128)[3], 255, "the shape is opaque");
        assert_eq!(image.get_pixel(2, 2)[3], 0, "the margin stays transparent");
    }

    #[test]
    fn non_square_logos_are_fitted_not_cropped() {
        let source = format!(
            r##"{HEAD}<svg xmlns="http://www.w3.org/2000/svg" version="1.2" baseProfile="tiny-ps" viewBox="0 0 200 100"><rect width="200" height="100" fill="#123456"/></svg>"##
        );
        let image = rasterize(source.as_bytes()).expect("renders");
        assert_eq!(image.get_pixel(2, 128)[3], 255, "full width is used");
        assert_eq!(
            image.get_pixel(128, 10)[3],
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

    fn site(body: &str) -> String {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 16 16">{body}</svg>"##
        )
    }

    fn site_refused(body: &str) {
        assert!(
            rasterize_site(site(body).as_bytes()).is_err(),
            "must be refused: {body}"
        );
    }

    #[test]
    fn draws_an_ordinary_website_icon_with_css_reuse_and_clipping() {
        let source = r##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:i="urn:editor" width="16" height="16" class="logo" data-name="Layer 1" i:version="2"><i:view zoom="1"/><metadata><x/></metadata><style>.a{fill:#ff0000}</style><defs><clipPath id="c"><rect width="16" height="16"/></clipPath><path id="p" d="M0 0h16v16H0z"/></defs><g clip-path="url(#c)"><use xlink:href="#p" class="a"/></g></svg>"##;
        let image = rasterize_site(source.as_bytes()).expect("renders");
        assert_eq!(image.dimensions(), (256, 256));
        assert_eq!(image.get_pixel(128, 128).0, [255, 0, 0, 255]);
    }

    #[test]
    fn a_site_icon_cannot_run_load_or_embed_anything() {
        site_refused("<script>alert(1)</script>");
        site_refused("<foreignObject/>");
        site_refused(r#"<image width="1" height="1" href="/etc/hostname"/>"#);
        site_refused(r#"<rect width="1" height="1" onload="alert(1)"/>"#);
        site_refused(r#"<use href="https://evil.test/a.svg#a"/>"#);
        site_refused(r#"<use xlink:href="other.svg#a"/>"#);
        site_refused(r#"<rect width="1" height="1" fill="url(https://evil.test/x)"/>"#);
        site_refused(r#"<rect width="1" height="1" style="fill:url('x.svg#a')"/>"#);
        site_refused(r#"<text x="1" y="1">hi</text>"#);
        assert!(
            rasterize_site(br#"<!DOCTYPE svg><svg xmlns="http://www.w3.org/2000/svg"/>"#).is_err()
        );
        assert!(rasterize_site(b"<html><body>not found</body></html>").is_err());
    }

    #[test]
    fn a_site_icon_cannot_use_expensive_drawing_even_through_css() {
        let line = r##"<path d="M0 0L16 16" stroke="#000" class="d"/>"##;
        site_refused(&format!("<style>.d{{stroke-dasharray:1 1}}</style>{line}"));
        site_refused(&format!(r#"<g style="stroke-dasharray:1 1">{line}</g>"#));
        site_refused(r#"<rect width="8" height="8" style="filter:blur(4px)"/>"#);
        for element in ["filter", "mask", "pattern", "marker"] {
            site_refused(&format!(r#"<{element} id="x"/>"#));
        }
    }

    #[test]
    fn reuse_is_counted_before_expansion_the_way_the_renderer_expands_it() {
        let refused_before_expansion = |source: String| {
            let document = parse_document(&source, 1_000).expect("parses");
            assert!(check_references(&document).is_err(), "{source:.120}");
        };
        let defs = format!(
            r##"<defs><g id="big">{}</g><g id="small"/></defs>"##,
            r#"<rect width="1" height="1"/>"#.repeat(100)
        );
        refused_before_expansion(site(&format!(
            "{defs}{}",
            r##"<use xlink:href="#small" href="#big"/>"##.repeat(20)
        )));
        let many = r##"<use href="#big"/>"##.repeat(20);
        refused_before_expansion(format!(
            r#"<s:svg xmlns:s="http://www.w3.org/2000/svg">{defs}{many}</s:svg>"#
        ));
    }

    #[test]
    fn every_stylesheet_and_reusable_element_is_checked() {
        site_refused(r#"<style>.unused{fill:url(https://evil.test/x)}</style>"#);
        site_refused(r#"<style>.unused{fill:ur<!---->l(x.svg#a)}</style>"#);
        site_refused("<metadata><style>rect{fill:red}</style></metadata>");
        site_refused(r#"<e:x xmlns:e="urn:editor"><e:style>rect{fill:red}</e:style></e:x>"#);
        site_refused(r##"<metadata><g id="hidden"/></metadata><use href="#hidden"/>"##);
    }

    #[test]
    fn a_site_icon_cannot_multiply_itself() {
        site_refused(
            r##"<defs><g id="a"><rect width="1" height="1"/></g><g id="b"><use href="#a"/><use href="#a"/></g></defs><use href="#b"/>"##,
        );
        site_refused(r##"<g id="a"><use href="#a"/></g>"##);
        let group = format!(
            r##"<defs><g id="a">{}</g></defs>{}"##,
            r#"<rect width="1" height="1"/>"#.repeat(100),
            r##"<use href="#a"/>"##.repeat(30)
        );
        site_refused(&group);
        let clipped = format!(
            r##"<clipPath id="c"><rect width="16" height="16"/></clipPath>{}"##,
            r##"<g clip-path="url(#c)"><rect width="16" height="16"/></g>"##.repeat(40)
        );
        site_refused(&clipped);
        site_refused(&r#"<rect width="1" height="1"/>"#.repeat(1_100));
        site_refused(&format!("<desc>{}</desc>", "x".repeat(140_000)));
    }
}
