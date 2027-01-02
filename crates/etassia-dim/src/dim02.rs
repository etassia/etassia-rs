//! DIM 0.2 rendering: the EXPRESS-G formation vocabulary.
//!
//! A DIM 0.2 document still lays out through elkr, then the EXPRESS-G
//! passes run here: self-loop routes are synthesised, parallel edges
//! are separated, routed endpoints are clipped to the node shape, and
//! positioned labels (`placement`, `side`, `offset`) are placed along
//! the route. Rendering emits SVG Tiny 1.2 RFC primitives: no
//! `<marker>` element or `marker-*` property, no `overflow` root
//! attribute, generic `sans-serif` fonts, black and white only.
//!
//! The layout passes mirror elkr's own self-loop, parallel-edge and
//! label-placement work (etassia/elkr#18) so a DIM 0.2 document renders
//! the same whether the passes run here or inside a later elkr
//! release; when this crate moves to that release they collapse into
//! the elkr call.

use crate::{
    dim_node_to_elk, edge_label_size, escape_attr, estimated_size, f, xml_escape, Bars,
    DimDocument, DimEdge, DimError, DimNode, EndGlyph, Frame, LabelPlacement, LabelSide, LineStyle,
    Link, NodeShape, StrokeStyle,
};
use elkr::elk::{EdgeSection, ElkEdge, ElkGraph, ElkLabel, ElkNode};
use elkr::Point;
use std::collections::BTreeMap;

// ---- layout constants (shared with elkr's passes) ----

const PARALLEL_EDGE_SPACING: f64 = 8.0;
/// A node side taller than this gives every edge a lane on the full
/// side and every source label its own row; shorter sides keep the
/// compact centered stack.
const SPREAD_ANCHOR_MIN_EXTENT: f64 = 60.0;
const LOOP_EXTENT: f64 = 24.0;
const LOOP_SPACING: f64 = 12.0;
const SIDE_MARGIN: f64 = 4.0;
/// The DIM 0.2 `offset` default: labels sit at their side anchor.
const DEFAULT_LABEL_OFFSET: f64 = 0.0;
/// The elkrb CENTER lift for the DIM 0.1 `label` member.
const LEGACY_LABEL_GAP: f64 = 5.0;

// ---- renderer constants (the theme) ----

const LINE_WIDTH: f64 = 2.0;
const THICK_LINE_WIDTH: f64 = 3.5;
const GLYPH_STROKE_WIDTH: f64 = 1.5;
const DASH_PATTERN: &str = "5.0 5.0";
const FONT_FAMILY: &str = "sans-serif";
const FONT_SIZE: &str = "14.0";
const CIRCLE_RADIUS: f64 = 4.0;
const OPEN_ARROW_LEN: f64 = 8.0;
const OPEN_ARROW_HALF_WIDTH: f64 = 4.0;
const FILLED_ARROW_LEN: f64 = 9.0;
const FILLED_ARROW_HALF_WIDTH: f64 = 3.5;
const OPEN_TRIANGLE_LEN: f64 = 10.0;
const OPEN_TRIANGLE_HALF_WIDTH: f64 = 5.0;
const DIAMOND_LEN: f64 = 12.0;
const DIAMOND_HALF_WIDTH: f64 = 4.0;
/// The inset of the single inner rule that, with the shape outline,
/// forms the double rule of simple, SELECT and ENUMERATION symbols
/// (JSDAI/Annex D: one tenth of the shape width).
const BAR_INSET_FRACTION: f64 = 0.1;
const FRAME_INSET: f64 = 3.0;
const EXTRA_LINE_HEIGHT: f64 = 18.0;
const CONTENT_LINE_HEIGHT: f64 = 18.0;
const TEXT_BASELINE_LIFT: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Geometry {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// The glyph vocabulary the 0.2 renderer draws as primitives: the
/// DIM 0.2 `ends` glyphs plus the 0.1 `style`-derived markers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RenderGlyph {
    None,
    OpenCircle,
    OpenArrow,
    OpenTriangle,
    FilledArrow,
    Diamond,
}

/// A DIM 0.2 positioned label's resolved placement.
#[derive(Debug, Clone, Copy)]
struct Positioned {
    placement: LabelPlacement,
    side: LabelSide,
    offset: f64,
}

/// One label of an edge, in draw order: the DIM 0.1 `label` member
/// (`positioned: None`, elkrb CENTER placement) and then every DIM 0.2
/// `labels[]` entry in array order.
#[derive(Debug, Clone)]
struct LabelSpec {
    text: String,
    width: f64,
    height: f64,
    positioned: Option<Positioned>,
}

/// A label with its laid-out box: x is the box centre and `top` its
/// top edge (the conventions of the elkr label pass).
#[derive(Debug, Clone)]
struct PlacedLabel {
    text: String,
    cx: f64,
    top: f64,
    width: f64,
    height: f64,
}

/// How an edge endpoint resolves against the document's nodes and ports.
#[derive(Debug, Clone)]
struct ResolvedEdge {
    source_node: String,
    target_node: String,
    source_is_port: bool,
    target_is_port: bool,
}

pub(crate) fn render(doc: &DimDocument) -> Result<String, DimError> {
    let (mut laid, specs) = to_elk_graph(doc);
    elkr::apply(&mut laid).map_err(|e| DimError::Layout(e.to_string()))?;
    finish(doc, &mut laid);
    // Labels are placed against every node outline and every earlier
    // label, so no label is painted over by a node or another label.
    let mut nodes: BTreeMap<String, (Geometry, NodeShape)> = BTreeMap::new();
    collect_nodes(&doc.graph.children, &laid.children, 0.0, 0.0, &mut nodes);
    let mut obstacles: Vec<LabelBox> = nodes
        .values()
        .map(|(geometry, _)| LabelBox::from_geometry(*geometry))
        .collect();
    let mut placed = Vec::with_capacity(doc.graph.edges.len());
    for (i, edge) in doc.graph.edges.iter().enumerate() {
        let laid_edge = laid
            .edges
            .iter()
            .find(|l| l.id == edge.id)
            .ok_or_else(|| DimError::Layout(format!("edge {} was not routed", edge.id)))?;
        if laid_edge.sections.is_empty() {
            return Err(DimError::Layout(format!("edge {} was not routed", edge.id)));
        }
        placed.push(place_labels_avoiding(laid_edge, &specs[i], &mut obstacles));
    }
    Ok(render_svg(doc, &laid, &placed))
}

// ---- layout glue ----

fn edge_label_specs(edge: &DimEdge) -> Vec<LabelSpec> {
    let mut specs = Vec::new();
    if let Some(label) = &edge.label {
        let (width, height) = edge_label_size(&label.text);
        specs.push(LabelSpec {
            text: label.text.clone(),
            width,
            height,
            positioned: None,
        });
    }
    for label in &edge.labels {
        let (measured_width, measured_height) = edge_label_size(&label.text);
        specs.push(LabelSpec {
            text: label.text.clone(),
            width: label.width.unwrap_or(measured_width),
            height: label.height.unwrap_or(measured_height),
            positioned: Some(Positioned {
                placement: label.placement.unwrap_or(LabelPlacement::Middle),
                side: label.side.unwrap_or(LabelSide::Above),
                offset: label.offset.unwrap_or(DEFAULT_LABEL_OFFSET),
            }),
        });
    }
    specs
}

fn to_elk_graph(doc: &DimDocument) -> (ElkGraph, Vec<Vec<LabelSpec>>) {
    let children = doc.graph.children.iter().map(dim_node_to_elk).collect();
    let mut specs = Vec::with_capacity(doc.graph.edges.len());
    let mut edges = Vec::with_capacity(doc.graph.edges.len());
    for edge in &doc.graph.edges {
        let edge_specs = edge_label_specs(edge);
        let labels = edge_specs
            .iter()
            .map(|spec| ElkLabel {
                text: spec.text.clone(),
                x: None,
                y: None,
                width: Some(spec.width),
                height: Some(spec.height),
                // DIM 0.2 placement is resolved from `edge_specs` after layout.
                placement: None,
                side: None,
                offset: None,
                role: None,
            })
            .collect();
        edges.push(ElkEdge {
            id: edge.id.clone(),
            sources: edge.sources.clone(),
            targets: edge.targets.clone(),
            sections: Vec::new(),
            labels,
            layout_options: elkr::LayoutOptions(edge.layout_options.clone()),
        });
        specs.push(edge_specs);
    }
    (
        ElkGraph {
            id: doc.graph.id.clone(),
            children,
            edges,
            layout_options: elkr::LayoutOptions(doc.graph.layout_options.clone()),
        },
        specs,
    )
}

fn collect_nodes(
    nodes: &[DimNode],
    laid: &[ElkNode],
    ox: f64,
    oy: f64,
    out: &mut BTreeMap<String, (Geometry, NodeShape)>,
) {
    for node in nodes {
        let Some(laid_node) = laid.iter().find(|l| l.id == node.id) else {
            continue;
        };
        let (estimated_w, estimated_h) = estimated_size(node);
        let w = laid_node.width.unwrap_or(estimated_w);
        let h = laid_node.height.unwrap_or(estimated_h);
        let x = ox + laid_node.x.unwrap_or(0.0);
        let y = oy + laid_node.y.unwrap_or(0.0);
        out.insert(
            node.id.clone(),
            (
                Geometry { x, y, w, h },
                node.shape.unwrap_or(NodeShape::Rect),
            ),
        );
        if !node.children.is_empty() {
            collect_nodes(&node.children, &laid_node.children, x, y, out);
        }
    }
}

fn collect_ports(nodes: &[DimNode], out: &mut BTreeMap<String, String>) {
    for node in nodes {
        for port in &node.ports {
            out.insert(port.id.clone(), node.id.clone());
        }
        collect_ports(&node.children, out);
    }
}

/// The elkr layering does not route self-loops or separate parallel
/// edges (elkr 0.2.0); run those passes the way elkr's own layout does
/// (see routing.rs in the elkr PR), then clip every routed endpoint to
/// the node's drawn shape.
fn finish(doc: &DimDocument, laid: &mut ElkGraph) {
    let mut nodes: BTreeMap<String, (Geometry, NodeShape)> = BTreeMap::new();
    collect_nodes(&doc.graph.children, &laid.children, 0.0, 0.0, &mut nodes);
    let mut port_owner: BTreeMap<String, String> = BTreeMap::new();
    collect_ports(&doc.graph.children, &mut port_owner);

    let resolve_endpoint = |endpoint: &str| -> Option<(String, bool)> {
        if nodes.contains_key(endpoint) {
            Some((endpoint.to_string(), false))
        } else {
            port_owner.get(endpoint).map(|owner| (owner.clone(), true))
        }
    };
    let resolved: Vec<Option<ResolvedEdge>> = doc
        .graph
        .edges
        .iter()
        .map(|edge| {
            let source = edge.sources.first()?;
            let target = edge.targets.first()?;
            let (source_node, source_is_port) = resolve_endpoint(source)?;
            let (target_node, target_is_port) = resolve_endpoint(target)?;
            Some(ResolvedEdge {
                source_node,
                target_node,
                source_is_port,
                target_is_port,
            })
        })
        .collect();

    // Edges separate along the node side they attach to: across the y
    // axis for a horizontal layering, across x for a vertical one (the
    // elkr layered anchor axis). An endpoint that names a port keeps its
    // fixed port anchor; every other endpoint of a node side shared by
    // several edges is distributed across the side, ordered by the
    // opposite endpoint position so the routes fan out without crossing.
    let horizontal_layout = !matches!(
        doc.graph
            .layout_options
            .get("elk.direction")
            .map(String::as_str),
        Some("DOWN") | Some("UP")
    );
    let (source_shifts, target_shifts) =
        distribute_side_anchors(doc, laid, &resolved, &nodes, horizontal_layout);
    let channels = distribute_edge_channels(doc, &resolved, &nodes, horizontal_layout);

    let mut loop_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (i, edge) in doc.graph.edges.iter().enumerate() {
        let Some(resolved) = &resolved[i] else {
            continue;
        };
        let Some(laid_edge) = laid.edges.iter_mut().find(|l| l.id == edge.id) else {
            continue;
        };
        if resolved.source_node == resolved.target_node {
            if laid_edge.sections.is_empty() {
                if let Some((geometry, shape)) = nodes.get(&resolved.source_node) {
                    let index = {
                        let count = loop_counts.entry(resolved.source_node.clone()).or_insert(0);
                        let index = *count;
                        *count += 1;
                        index
                    };
                    laid_edge.sections.push(self_loop_section(
                        &edge.id,
                        &resolved.source_node,
                        *geometry,
                        *shape,
                        index,
                    ));
                }
            }
            continue;
        }
        let Some(section) = laid_edge.sections.first_mut() else {
            continue;
        };
        let source = nodes.get(&resolved.source_node).copied();
        let target = nodes.get(&resolved.target_node).copied();
        adjust_section(
            section,
            source_shifts[i],
            target_shifts[i],
            channels[i],
            horizontal_layout,
            source,
            target,
        );
    }
}

/// One non-port endpoint competing for a place on a node side.
#[derive(Debug, Clone, Copy)]
struct SideAnchor {
    edge: usize,
    /// Centre of the opposite endpoint across the layout axis: the
    /// ordering key that keeps the fan of routes crossing-free.
    other: f64,
    current: f64,
    origin: f64,
    extent: f64,
    /// Inheritance/extension (thick) edges sharing this node side form
    /// one branching trunk, as in the Annex D subtype tree.
    thick: bool,
}

/// The side anchor coordinate for `rank` of `count` edges on a side of
/// `extent` starting at `origin`: spread evenly, capped at
/// {PARALLEL_EDGE_SPACING}, kept inside the side's corners.
fn side_anchor_coordinates(origin: f64, extent: f64, count: usize) -> Vec<f64> {
    if count == 0 {
        return Vec::new();
    }
    let center = origin + extent / 2.0;
    if count == 1 {
        return vec![center];
    }
    let usable = (extent - 2.0 * SIDE_MARGIN).max(0.0);
    // Spread the anchors over the whole side so a tall node gives each
    // edge its own lane (and each source label its own row); a compact
    // node keeps the historical tight spacing centered on the side.
    let spacing = if extent > SPREAD_ANCHOR_MIN_EXTENT {
        usable / (count - 1) as f64
    } else {
        PARALLEL_EDGE_SPACING.min(usable / (count - 1) as f64)
    };
    let start = center - spacing * (count - 1) as f64 / 2.0;
    (0..count)
        .map(|rank| start + spacing * rank as f64)
        .collect()
}

fn distribute_side_shifts(groups: &mut BTreeMap<String, Vec<SideAnchor>>, shifts: &mut [f64]) {
    for members in groups.values() {
        if members.len() < 2 {
            continue;
        }
        // Thick inheritance/extension edges share one trunk anchor (their
        // routes overlap into the branching rail of the Annex D subtype
        // tree); every other edge gets its own anchor slot.
        let mut thick_members: Vec<usize> = Vec::new();
        let mut units: Vec<(f64, usize, Vec<usize>)> = Vec::new();
        for (index, member) in members.iter().enumerate() {
            if member.thick {
                thick_members.push(index);
            } else {
                units.push((member.other, member.edge, vec![index]));
            }
        }
        if !thick_members.is_empty() {
            let average = thick_members.iter().map(|&i| members[i].other).sum::<f64>()
                / thick_members.len() as f64;
            let first_edge = thick_members
                .iter()
                .map(|&i| members[i].edge)
                .min()
                .unwrap_or(0);
            units.push((average, first_edge, thick_members));
        }
        units.sort_by(|a, b| {
            a.0.partial_cmp(&b.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(&b.1))
        });
        let origin = members[0].origin;
        let extent = members[0].extent;
        for ((_, _, member_indices), coord) in
            units
                .iter()
                .zip(side_anchor_coordinates(origin, extent, units.len()))
        {
            for &index in member_indices {
                let member = members[index];
                shifts[member.edge] = coord - member.current;
            }
        }
    }
}

/// Per-edge shifts along the layout's across axis for endpoints that
/// share a node side. Explicit ports stay at their fixed anchors and
/// self-loops synthesise their own routes, so both are skipped here.
fn distribute_side_anchors(
    doc: &DimDocument,
    laid: &ElkGraph,
    resolved: &[Option<ResolvedEdge>],
    nodes: &BTreeMap<String, (Geometry, NodeShape)>,
    horizontal_layout: bool,
) -> (Vec<f64>, Vec<f64>) {
    let count = doc.graph.edges.len();
    let mut source_shifts = vec![0.0; count];
    let mut target_shifts = vec![0.0; count];
    let mut source_groups: BTreeMap<String, Vec<SideAnchor>> = BTreeMap::new();
    let mut target_groups: BTreeMap<String, Vec<SideAnchor>> = BTreeMap::new();
    let center_across = |geometry: &Geometry| -> f64 {
        if horizontal_layout {
            geometry.y + geometry.h / 2.0
        } else {
            geometry.x + geometry.w / 2.0
        }
    };
    let across_extent = |geometry: &Geometry| -> (f64, f64) {
        if horizontal_layout {
            (geometry.y, geometry.h)
        } else {
            (geometry.x, geometry.w)
        }
    };
    for (i, edge) in doc.graph.edges.iter().enumerate() {
        let Some(resolved) = resolved.get(i).and_then(|entry| entry.as_ref()) else {
            continue;
        };
        if resolved.source_node == resolved.target_node {
            continue;
        }
        let Some(laid_edge) = laid.edges.iter().find(|l| l.id == edge.id) else {
            continue;
        };
        let Some(section) = laid_edge.sections.first() else {
            continue;
        };
        let (Some((source_geom, _)), Some((target_geom, _))) = (
            nodes.get(&resolved.source_node),
            nodes.get(&resolved.target_node),
        ) else {
            continue;
        };
        if !resolved.source_is_port {
            let (origin, extent) = across_extent(source_geom);
            let current = if horizontal_layout {
                section.start_point.y
            } else {
                section.start_point.x
            };
            source_groups
                .entry(resolved.source_node.clone())
                .or_default()
                .push(SideAnchor {
                    edge: i,
                    other: center_across(target_geom),
                    current,
                    origin,
                    extent,
                    thick: edge.line == Some(LineStyle::Thick),
                });
        }
        if !resolved.target_is_port {
            let (origin, extent) = across_extent(target_geom);
            let current = if horizontal_layout {
                section.end_point.y
            } else {
                section.end_point.x
            };
            target_groups
                .entry(resolved.target_node.clone())
                .or_default()
                .push(SideAnchor {
                    edge: i,
                    other: center_across(source_geom),
                    current,
                    origin,
                    extent,
                    thick: edge.line == Some(LineStyle::Thick),
                });
        }
    }
    distribute_side_shifts(&mut source_groups, &mut source_shifts);
    distribute_side_shifts(&mut target_groups, &mut target_shifts);
    (source_shifts, target_shifts)
}

/// Spread the middle (vertical) segment of orthogonal routes across the
/// gap between two node layers so parallel edges do not collapse onto
/// one shared stroke. Only a horizontal (RIGHT/LEFT) layering gets
/// distinct tracks; every other layout keeps the midpoint.
fn distribute_edge_channels(
    doc: &DimDocument,
    resolved: &[Option<ResolvedEdge>],
    nodes: &BTreeMap<String, (Geometry, NodeShape)>,
    horizontal_layout: bool,
) -> Vec<Option<f64>> {
    let count = doc.graph.edges.len();
    let mut channels = vec![None; count];
    if !horizontal_layout {
        return channels;
    }
    type ChannelEdge = (usize, f64, f64, f64);
    let mut groups: BTreeMap<(i64, i64), Vec<ChannelEdge>> = BTreeMap::new();
    for (i, resolved) in resolved.iter().enumerate() {
        let Some(resolved) = resolved else {
            continue;
        };
        if resolved.source_node == resolved.target_node {
            continue;
        }
        let Some((source_geom, _)) = nodes.get(&resolved.source_node) else {
            continue;
        };
        let Some((target_geom, _)) = nodes.get(&resolved.target_node) else {
            continue;
        };
        let start_x = source_geom.x + source_geom.w;
        let end_x = target_geom.x;
        if end_x <= start_x + 8.0 {
            continue;
        }
        let key = (
            (source_geom.x * 10.0).round() as i64,
            (target_geom.x * 10.0).round() as i64,
        );
        let sort_key = (source_geom.y + source_geom.h / 2.0
            + target_geom.y + target_geom.h / 2.0)
            / 2.0;
        groups
            .entry(key)
            .or_default()
            .push((i, start_x, end_x, sort_key));
    }
    for members in groups.values_mut() {
        if members.len() < 2 {
            continue;
        }
        let max_start = members
            .iter()
            .map(|member| member.1)
            .fold(f64::NEG_INFINITY, f64::max);
        let min_end = members
            .iter()
            .map(|member| member.2)
            .fold(f64::INFINITY, f64::min);
        let lane_start = max_start + 12.0;
        let lane_end = min_end - 12.0;
        if lane_end <= lane_start {
            continue;
        }
        members.sort_by(|a, b| a.3.total_cmp(&b.3).then(a.0.cmp(&b.0)));
        let step = (lane_end - lane_start) / (members.len() as f64 + 1.0);
        for (rank, member) in members.iter().enumerate() {
            channels[member.0] = Some(lane_start + step * (rank + 1) as f64);
        }
    }
    channels
}

/// Slide an edge anchor along the node side, clamped inside the side's
/// corners (the elkr `anchor` clamp).
fn shift_anchor(value: f64, origin: f64, extent: f64, delta: f64) -> f64 {
    let margin = SIDE_MARGIN.min(extent / 2.0);
    (value + delta).clamp(origin + margin, origin + extent - margin)
}

/// Apply the side anchor shifts to a routed section, clip its endpoints
/// to the node shapes, and refresh an orthogonal route's bends.
#[allow(clippy::too_many_arguments)]
fn adjust_section(
    section: &mut EdgeSection,
    source_delta: f64,
    target_delta: f64,
    channel: Option<f64>,
    horizontal_layout: bool,
    source: Option<(Geometry, NodeShape)>,
    target: Option<(Geometry, NodeShape)>,
) {
    let orthogonal = section.bend_points.len() == 2
        && section.bend_points[0].x == section.bend_points[1].x
        && section.bend_points[0].y == section.start_point.y
        && section.bend_points[1].y == section.end_point.y;
    if source_delta != 0.0 {
        match source {
            Some((geometry, _)) => {
                if horizontal_layout {
                    section.start_point.y =
                        shift_anchor(section.start_point.y, geometry.y, geometry.h, source_delta);
                } else {
                    section.start_point.x =
                        shift_anchor(section.start_point.x, geometry.x, geometry.w, source_delta);
                }
            }
            None => {
                if horizontal_layout {
                    section.start_point.y += source_delta;
                } else {
                    section.start_point.x += source_delta;
                }
            }
        }
    }
    if target_delta != 0.0 {
        match target {
            Some((geometry, _)) => {
                if horizontal_layout {
                    section.end_point.y =
                        shift_anchor(section.end_point.y, geometry.y, geometry.h, target_delta);
                } else {
                    section.end_point.x =
                        shift_anchor(section.end_point.x, geometry.x, geometry.w, target_delta);
                }
            }
            None => {
                if horizontal_layout {
                    section.end_point.y += target_delta;
                } else {
                    section.end_point.x += target_delta;
                }
            }
        }
    }
    if let Some((geometry, shape)) = source {
        section.start_point = clip_to_shape(
            shape,
            geometry,
            section.start_point.x,
            section.start_point.y,
        );
    }
    if let Some((geometry, shape)) = target {
        section.end_point =
            clip_to_shape(shape, geometry, section.end_point.x, section.end_point.y);
    }
    if orthogonal {
        let mid_x = channel.unwrap_or((section.start_point.x + section.end_point.x) / 2.0);
        section.bend_points = vec![
            Point {
                x: mid_x,
                y: section.start_point.y,
            },
            Point {
                x: mid_x,
                y: section.end_point.y,
            },
        ];
    }
}

fn self_loop_section(
    edge_id: &str,
    node_id: &str,
    geometry: Geometry,
    shape: NodeShape,
    index: usize,
) -> EdgeSection {
    let extent = LOOP_EXTENT + index as f64 * LOOP_SPACING;
    let start = clip_to_shape(
        shape,
        geometry,
        geometry.x + geometry.w,
        geometry.y + geometry.h * 0.25,
    );
    let end = clip_to_shape(
        shape,
        geometry,
        geometry.x + geometry.w,
        geometry.y + geometry.h * 0.75,
    );
    let bend_x = geometry.x + geometry.w + extent;
    EdgeSection {
        id: format!("{edge_id}_section"),
        start_point: start,
        end_point: end,
        bend_points: vec![
            Point {
                x: bend_x,
                y: start.y,
            },
            Point {
                x: bend_x,
                y: end.y,
            },
        ],
        incoming_shape: Some(node_id.to_string()),
        outgoing_shape: Some(node_id.to_string()),
    }
}

/// Project a point onto a node's drawn outline: `ellipse` scales onto
/// the ellipse through the centre, `rounded` projects a point in a
/// corner square onto the corner arc, `rect` leaves it where it is.
fn clip_to_shape(shape: NodeShape, geometry: Geometry, px: f64, py: f64) -> Point {
    let Geometry { x, y, w, h } = geometry;
    if w <= 0.0 || h <= 0.0 {
        return Point { x: px, y: py };
    }
    match shape {
        NodeShape::Ellipse => {
            let cx = x + w / 2.0;
            let cy = y + h / 2.0;
            let rx = w / 2.0;
            let ry = h / 2.0;
            let dx = (px - cx) / rx;
            let dy = (py - cy) / ry;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance <= f64::EPSILON {
                return Point { x: cx, y: cy };
            }
            let scale = 1.0 / distance;
            Point {
                x: cx + (px - cx) * scale,
                y: cy + (py - cy) * scale,
            }
        }
        NodeShape::Rounded => {
            // clamp onto the node box first (an endpoint left outside by a
            // port or an outlier route still attaches to the outline)
            let px = px.clamp(x, x + w);
            let py = py.clamp(y, y + h);
            let r = (w / 2.0).min(h / 2.0);
            if r <= 0.0 {
                return Point { x: px, y: py };
            }
            let near_left = px < x + r;
            let near_right = px > x + w - r;
            let near_top = py < y + r;
            let near_bottom = py > y + h - r;
            if !((near_left || near_right) && (near_top || near_bottom)) {
                return Point { x: px, y: py };
            }
            let cx = if near_left { x + r } else { x + w - r };
            let cy = if near_top { y + r } else { y + h - r };
            let dx = px - cx;
            let dy = py - cy;
            let length = (dx * dx + dy * dy).sqrt();
            if length <= r || length <= f64::EPSILON {
                return Point { x: px, y: py };
            }
            Point {
                x: cx + dx * r / length,
                y: cy + dy * r / length,
            }
        }
        NodeShape::Rect => Point {
            x: px.clamp(x, x + w),
            y: py.clamp(y, y + h),
        },
    }
}

// ---- label placement (mirrors elkr's routing label pass) ----

/// The route of an edge as one polyline: every section's start, bends
/// and end in order.
fn route_points(edge: &ElkEdge) -> Vec<Point> {
    let mut points: Vec<Point> = Vec::new();
    for section in &edge.sections {
        if points.is_empty() || points.last().copied() != Some(section.start_point) {
            points.push(section.start_point);
        }
        points.extend(section.bend_points.iter().copied());
        points.push(section.end_point);
    }
    points
}

fn polyline_length(points: &[Point]) -> f64 {
    points
        .windows(2)
        .map(|pair| {
            let dx = pair[1].x - pair[0].x;
            let dy = pair[1].y - pair[0].y;
            (dx * dx + dy * dy).sqrt()
        })
        .sum()
}

/// elkrb's `calculate_edge_center`: the point at half the path length.
fn path_center(start: &Point, bends: &[Point], end: &Point) -> Point {
    let points: Vec<Point> = std::iter::once(*start)
        .chain(bends.iter().copied())
        .chain(std::iter::once(*end))
        .collect();
    let mut lengths = Vec::with_capacity(points.len() - 1);
    let mut total = 0.0;
    for pair in points.windows(2) {
        let length = ((pair[1].x - pair[0].x).powi(2) + (pair[1].y - pair[0].y).powi(2)).sqrt();
        lengths.push(length);
        total += length;
    }
    let target = total / 2.0;
    let mut walked = 0.0;
    for (i, length) in lengths.iter().enumerate() {
        if walked + length >= target {
            let ratio = (target - walked) / length;
            let (p1, p2) = (&points[i], &points[i + 1]);
            return Point {
                x: p1.x + ratio * (p2.x - p1.x),
                y: p1.y + ratio * (p2.y - p1.y),
            };
        }
        walked += length;
    }
    points[points.len() / 2]
}

/// The point at arc-length `distance` along a polyline (clamped to its
/// endpoints).
fn point_at(points: &[Point], distance: f64) -> Point {
    let Some(first) = points.first().copied() else {
        return Point { x: 0.0, y: 0.0 };
    };
    if points.len() == 1 {
        return first;
    }
    let total = polyline_length(points);
    if total <= 0.0 || distance <= 0.0 {
        return first;
    }
    if distance >= total {
        return points[points.len() - 1];
    }
    let mut walked = 0.0;
    for pair in points.windows(2) {
        let dx = pair[1].x - pair[0].x;
        let dy = pair[1].y - pair[0].y;
        let length = (dx * dx + dy * dy).sqrt();
        if length <= 0.0 {
            continue;
        }
        if walked + length >= distance {
            let ratio = (distance - walked) / length;
            return Point {
                x: pair[0].x + ratio * dx,
                y: pair[0].y + ratio * dy,
            };
        }
        walked += length;
    }
    points[points.len() - 1]
}

fn segment_tangent(points: &[Point], from_source: bool) -> (f64, f64) {
    let mut pairs: Vec<(&Point, &Point)> = points.windows(2).map(|w| (&w[0], &w[1])).collect();
    if !from_source {
        pairs.reverse();
    }
    for (a, b) in pairs {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let length = (dx * dx + dy * dy).sqrt();
        if length > 0.0 {
            return (dx / length, dy / length);
        }
    }
    (1.0, 0.0)
}

#[cfg(test)]
fn place_labels(edge: &ElkEdge, specs: &[LabelSpec]) -> Vec<PlacedLabel> {
    let Some(first) = edge.sections.first() else {
        return Vec::new();
    };
    let points = route_points(edge);
    let total = polyline_length(&points);
    let mut stacks: BTreeMap<(String, String), f64> = BTreeMap::new();
    let mut placed = Vec::with_capacity(specs.len());
    for (index, spec) in specs.iter().enumerate() {
        let (cx, top) = match spec.positioned {
            None => {
                // the DIM 0.1 `label` member: elkrb CENTER placement
                let center = path_center(&first.start_point, &first.bend_points, &first.end_point);
                (
                    center.x,
                    first.start_point.y - spec.height - LEGACY_LABEL_GAP
                        + index as f64 * (spec.height + 2.0),
                )
            }
            Some(positioned) => {
                let key = (
                    positioned.placement.to_string(),
                    format!("{:?}", positioned.side),
                );
                let stacked = *stacks.get(&key).unwrap_or(&0.0);
                let near = positioned.offset + stacked;
                let thickness = match positioned.side {
                    LabelSide::Above | LabelSide::Below => spec.height + 2.0,
                    LabelSide::Left | LabelSide::Right => spec.width + 2.0,
                };
                stacks.insert(key, stacked + thickness);
                place_positioned(&points, total, spec, positioned, near)
            }
        };
        placed.push(PlacedLabel {
            text: spec.text.clone(),
            cx,
            top,
            width: spec.width,
            height: spec.height,
        });
    }
    placed
}

/// (centre x, top y) of a positioned label: `near` is the distance from
/// the route point to the label box's near edge (its own offset plus
/// the stacked-outward thickness of earlier labels on the same
/// placement and side).
fn place_positioned(
    points: &[Point],
    total: f64,
    spec: &LabelSpec,
    positioned: Positioned,
    near: f64,
) -> (f64, f64) {
    let (width, height) = (spec.width, spec.height);
    let point = match positioned.placement {
        LabelPlacement::Source => {
            let tangent = segment_tangent(points, true);
            let half_extent = (tangent.0.abs() * width + tangent.1.abs() * height) / 2.0;
            let distance = (positioned.offset + half_extent).clamp(0.0, total / 2.0);
            point_at(points, distance)
        }
        LabelPlacement::Target => {
            let tangent = segment_tangent(points, false);
            let half_extent = (tangent.0.abs() * width + tangent.1.abs() * height) / 2.0;
            let distance = (positioned.offset + half_extent).clamp(0.0, total / 2.0);
            point_at(points, (total - distance).max(0.0))
        }
        LabelPlacement::Middle => point_at(points, total / 2.0),
        LabelPlacement::Fraction(t) => point_at(points, t.clamp(0.0, 1.0) * total),
    };
    match positioned.side {
        LabelSide::Above => (point.x, point.y - near - height),
        LabelSide::Below => (point.x, point.y + near),
        LabelSide::Left => (point.x - near - width / 2.0, point.y - height / 2.0),
        LabelSide::Right => (point.x + near + width / 2.0, point.y - height / 2.0),
    }
}

// ---- collision-aware label placement (render path) ----

/// An axis-aligned box on the canvas, top-left anchored.
#[derive(Debug, Clone, Copy)]
struct LabelBox {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl LabelBox {
    fn from_geometry(geometry: Geometry) -> Self {
        LabelBox {
            x: geometry.x,
            y: geometry.y,
            w: geometry.w,
            h: geometry.h,
        }
    }

    fn from_center_top(cx: f64, top: f64, w: f64, h: f64) -> Self {
        LabelBox {
            x: cx - w / 2.0,
            y: top,
            w,
            h,
        }
    }

    /// Strict intersection: boxes that only touch along an edge do not
    /// collide (a label sitting directly on the route line is valid).
    fn overlaps(&self, other: &LabelBox) -> bool {
        self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }

    fn collides(&self, obstacles: &[LabelBox]) -> bool {
        obstacles.iter().any(|other| self.overlaps(other))
    }
}

/// The four sides in fallback order: the requested side first, then the
/// opposite side, then the two perpendicular sides.
fn side_order(preferred: LabelSide) -> [LabelSide; 4] {
    match preferred {
        LabelSide::Above => [
            LabelSide::Above,
            LabelSide::Below,
            LabelSide::Right,
            LabelSide::Left,
        ],
        LabelSide::Below => [
            LabelSide::Below,
            LabelSide::Above,
            LabelSide::Left,
            LabelSide::Right,
        ],
        LabelSide::Left => [
            LabelSide::Left,
            LabelSide::Right,
            LabelSide::Above,
            LabelSide::Below,
        ],
        LabelSide::Right => [
            LabelSide::Right,
            LabelSide::Left,
            LabelSide::Below,
            LabelSide::Above,
        ],
    }
}

fn side_angle(side: LabelSide) -> f64 {
    match side {
        LabelSide::Above => -std::f64::consts::FRAC_PI_2,
        LabelSide::Below => std::f64::consts::FRAC_PI_2,
        LabelSide::Left => std::f64::consts::PI,
        LabelSide::Right => 0.0,
    }
}

/// (centre x, top y) of a label box on `side` of `point` with its near
/// edge `near` units from the point.
fn place_side(point: Point, side: LabelSide, near: f64, spec: &LabelSpec) -> (f64, f64) {
    let (width, height) = (spec.width, spec.height);
    match side {
        LabelSide::Above => (point.x, point.y - near - height),
        LabelSide::Below => (point.x, point.y + near),
        LabelSide::Left => (point.x - near - width / 2.0, point.y - height / 2.0),
        LabelSide::Right => (point.x + near + width / 2.0, point.y - height / 2.0),
    }
}

/// Anchor points along the route, the preferred anchor first and then
/// points further along the route (for source/target) or around the
/// midpoint/fraction, for labels whose preferred spot is blocked.
fn anchor_candidates(
    points: &[Point],
    total: f64,
    spec: &LabelSpec,
    positioned: Positioned,
) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    let mut push = |point: Point| {
        if !out
            .iter()
            .any(|p| (p.x - point.x).abs() < 1e-9 && (p.y - point.y).abs() < 1e-9)
        {
            out.push(point);
        }
    };
    let shifts = [6.0, 12.0, 20.0, 32.0, 48.0, 72.0, 100.0, 140.0];
    match positioned.placement {
        LabelPlacement::Source | LabelPlacement::Target => {
            let from_source = matches!(positioned.placement, LabelPlacement::Source);
            let tangent = segment_tangent(points, from_source);
            let half_extent = (tangent.0.abs() * spec.width + tangent.1.abs() * spec.height) / 2.0;
            let base = (positioned.offset + half_extent).clamp(0.0, total / 2.0);
            let at = |distance: f64| {
                if from_source {
                    point_at(points, distance)
                } else {
                    point_at(points, (total - distance).max(0.0))
                }
            };
            push(at(base));
            for shift in shifts {
                push(at((base + shift).clamp(0.0, total / 2.0)));
            }
        }
        LabelPlacement::Middle => {
            let base = total / 2.0;
            push(point_at(points, base));
            for shift in shifts {
                if base + shift <= total {
                    push(point_at(points, base + shift));
                }
                if base - shift >= 0.0 {
                    push(point_at(points, base - shift));
                }
            }
        }
        LabelPlacement::Fraction(fraction) => {
            let base = fraction.clamp(0.0, 1.0) * total;
            push(point_at(points, base));
            for shift in shifts {
                if base + shift <= total {
                    push(point_at(points, base + shift));
                }
                if base - shift >= 0.0 {
                    push(point_at(points, base - shift));
                }
            }
        }
    }
    out
}

/// Expand outward from the preferred box centre in rings, trying the
/// preferred direction first and alternating around it. Guaranteed to
/// find a free spot outside the bounding circle of every obstacle.
fn radial_free(
    center_x: f64,
    center_y: f64,
    spec: &LabelSpec,
    start_angle: f64,
    obstacles: &[LabelBox],
) -> (f64, f64) {
    let mut max_radius: f64 = 0.0;
    for obstacle in obstacles {
        for (x, y) in [
            (obstacle.x, obstacle.y),
            (obstacle.x + obstacle.w, obstacle.y),
            (obstacle.x, obstacle.y + obstacle.h),
            (obstacle.x + obstacle.w, obstacle.y + obstacle.h),
        ] {
            let distance = ((x - center_x).powi(2) + (y - center_y).powi(2)).sqrt();
            if distance > max_radius {
                max_radius = distance;
            }
        }
    }
    let label_radius = ((spec.width / 2.0).powi(2) + (spec.height / 2.0).powi(2)).sqrt();
    let step_radius = 6.0;
    let limit = max_radius + label_radius + step_radius * 2.0;
    let mut radius = step_radius;
    while radius <= limit {
        for k in 0..16 {
            let slot: i32 = if k == 0 {
                0
            } else if k % 2 == 1 {
                (k as i32 + 1) / 2
            } else {
                -(k as i32 / 2)
            };
            let angle = start_angle + slot as f64 * std::f64::consts::PI / 8.0;
            let cx = center_x + radius * angle.cos();
            let top = center_y + radius * angle.sin() - spec.height / 2.0;
            let rect = LabelBox::from_center_top(cx, top, spec.width, spec.height);
            if !rect.collides(obstacles) {
                return (cx, top);
            }
        }
        radius += step_radius;
    }
    // Unreachable while `limit` encloses every obstacle, but keep a
    // deterministic answer if floating point lands short.
    (center_x, center_y - spec.height / 2.0)
}

/// Place every label of one edge so that its box intersects no node
/// outline and no label already placed (earlier edges or earlier
/// labels of this edge). When the requested placement is free it is
/// kept exactly; otherwise the nearest free candidate along the route
/// and side orders is used, with a radial ring fallback.
fn place_labels_avoiding(
    edge: &ElkEdge,
    specs: &[LabelSpec],
    obstacles: &mut Vec<LabelBox>,
) -> Vec<PlacedLabel> {
    let Some(first) = edge.sections.first() else {
        return Vec::new();
    };
    let points = route_points(edge);
    let total = polyline_length(&points);
    let mut stacks: BTreeMap<(String, String), f64> = BTreeMap::new();
    let mut placed = Vec::with_capacity(specs.len());
    let shift_steps = [0.0, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 64.0];
    for (index, spec) in specs.iter().enumerate() {
        let mut near_preferred: f64 = 0.0;
        let preferred = match spec.positioned {
            None => {
                let center = path_center(&first.start_point, &first.bend_points, &first.end_point);
                (
                    center.x,
                    first.start_point.y - spec.height - LEGACY_LABEL_GAP
                        + index as f64 * (spec.height + 2.0),
                )
            }
            Some(positioned) => {
                let key = (
                    positioned.placement.to_string(),
                    format!("{:?}", positioned.side),
                );
                let stacked = *stacks.get(&key).unwrap_or(&0.0);
                let near = positioned.offset + stacked;
                let thickness = match positioned.side {
                    LabelSide::Above | LabelSide::Below => spec.height + 2.0,
                    LabelSide::Left | LabelSide::Right => spec.width + 2.0,
                };
                stacks.insert(key, stacked + thickness);
                near_preferred = near;
                place_positioned(&points, total, spec, positioned, near)
            }
        };
        let (preferred_cx, preferred_top) = preferred;
        let preferred_box =
            LabelBox::from_center_top(preferred_cx, preferred_top, spec.width, spec.height);
        let (cx, top) = if !preferred_box.collides(obstacles) {
            preferred
        } else {
            let mut chosen: Option<(f64, f64)> = None;
            if let Some(positioned) = spec.positioned {
                let anchors = anchor_candidates(&points, total, spec, positioned);
                let sides = side_order(positioned.side);
                'candidates: for anchor in &anchors {
                    // Prefer changing side over moving far out along the
                    // requested side: a box blocked by its source node
                    // should flip to the free side of the route first.
                    for side in sides {
                        let base_near = if side == positioned.side {
                            near_preferred
                        } else {
                            positioned.offset
                        };
                        let (cx, top) = place_side(*anchor, side, base_near, spec);
                        let rect = LabelBox::from_center_top(cx, top, spec.width, spec.height);
                        if !rect.collides(obstacles) {
                            chosen = Some((cx, top));
                            break 'candidates;
                        }
                    }
                    for step in shift_steps.iter().skip(1) {
                        for side in sides {
                            let base_near = if side == positioned.side {
                                near_preferred
                            } else {
                                positioned.offset
                            };
                            let (cx, top) = place_side(*anchor, side, base_near + step, spec);
                            let rect = LabelBox::from_center_top(cx, top, spec.width, spec.height);
                            if !rect.collides(obstacles) {
                                chosen = Some((cx, top));
                                break 'candidates;
                            }
                        }
                    }
                }
            }
            chosen.unwrap_or_else(|| {
                let start_angle = match spec.positioned {
                    Some(positioned) => side_angle(positioned.side),
                    None => side_angle(LabelSide::Above),
                };
                radial_free(
                    preferred_cx,
                    preferred_top + spec.height / 2.0,
                    spec,
                    start_angle,
                    obstacles,
                )
            })
        };
        obstacles.push(LabelBox::from_center_top(cx, top, spec.width, spec.height));
        placed.push(PlacedLabel {
            text: spec.text.clone(),
            cx,
            top,
            width: spec.width,
            height: spec.height,
        });
    }
    placed
}

// ---- SVG emission ----

fn glyph_of(glyph: Option<EndGlyph>) -> RenderGlyph {
    match glyph {
        None | Some(EndGlyph::None) => RenderGlyph::None,
        Some(EndGlyph::OpenCircle) => RenderGlyph::OpenCircle,
        Some(EndGlyph::OpenArrow) => RenderGlyph::OpenArrow,
    }
}

/// The endpoint glyphs of an edge: `ends` supersedes the `style`-derived
/// markers; without `ends`, a 0.1 `style` still draws its glyph.
fn edge_glyphs(edge: &DimEdge) -> (RenderGlyph, RenderGlyph) {
    if let Some(ends) = &edge.ends {
        return (glyph_of(ends.source), glyph_of(ends.target));
    }
    match edge.style.as_deref() {
        Some("association") | Some("reference") => (RenderGlyph::None, RenderGlyph::FilledArrow),
        Some("generalization") => (RenderGlyph::None, RenderGlyph::OpenTriangle),
        Some("composition") => (RenderGlyph::None, RenderGlyph::Diamond),
        Some("dependency") => (RenderGlyph::None, RenderGlyph::OpenArrow),
        _ => (RenderGlyph::None, RenderGlyph::None),
    }
}

/// The unit directions pointing into the route's endpoints: the source
/// direction runs from the route back into the source endpoint, the
/// target direction runs along the last segment into the target.
fn endpoint_dirs(points: &[Point]) -> ((f64, f64), (f64, f64)) {
    let mut source_dir = (-1.0, 0.0);
    for pair in points.windows(2) {
        let dx = pair[0].x - pair[1].x;
        let dy = pair[0].y - pair[1].y;
        let length = (dx * dx + dy * dy).sqrt();
        if length > 0.0 {
            source_dir = (dx / length, dy / length);
            break;
        }
    }
    let mut target_dir = (1.0, 0.0);
    for pair in points.windows(2).rev() {
        let dx = pair[1].x - pair[0].x;
        let dy = pair[1].y - pair[0].y;
        let length = (dx * dx + dy * dy).sqrt();
        if length > 0.0 {
            target_dir = (dx / length, dy / length);
            break;
        }
    }
    (source_dir, target_dir)
}

/// The wing vertex `along` units back from the tip and `across` units
/// to one side, perpendicular to `dir`.
fn wing(tip: Point, dir: (f64, f64), along: f64, across: f64) -> (f64, f64) {
    let perp = (-dir.1, dir.0);
    (
        tip.x - dir.0 * along + perp.0 * across,
        tip.y - dir.1 * along + perp.1 * across,
    )
}

fn glyph_extent_points(glyph: RenderGlyph, tip: Point, dir: (f64, f64)) -> Vec<(f64, f64)> {
    match glyph {
        RenderGlyph::None => Vec::new(),
        RenderGlyph::OpenCircle => {
            let cx = tip.x - dir.0 * CIRCLE_RADIUS;
            let cy = tip.y - dir.1 * CIRCLE_RADIUS;
            let r = CIRCLE_RADIUS + 1.0;
            vec![(cx - r, cy - r), (cx + r, cy + r)]
        }
        RenderGlyph::OpenArrow => vec![
            (tip.x, tip.y),
            wing(tip, dir, OPEN_ARROW_LEN, OPEN_ARROW_HALF_WIDTH),
            wing(tip, dir, OPEN_ARROW_LEN, -OPEN_ARROW_HALF_WIDTH),
        ],
        RenderGlyph::FilledArrow => vec![
            (tip.x, tip.y),
            wing(tip, dir, FILLED_ARROW_LEN, FILLED_ARROW_HALF_WIDTH),
            wing(tip, dir, FILLED_ARROW_LEN, -FILLED_ARROW_HALF_WIDTH),
        ],
        RenderGlyph::OpenTriangle => vec![
            (tip.x, tip.y),
            wing(tip, dir, OPEN_TRIANGLE_LEN, OPEN_TRIANGLE_HALF_WIDTH),
            wing(tip, dir, OPEN_TRIANGLE_LEN, -OPEN_TRIANGLE_HALF_WIDTH),
        ],
        RenderGlyph::Diamond => vec![
            (tip.x, tip.y),
            wing(tip, dir, DIAMOND_LEN / 2.0, DIAMOND_HALF_WIDTH),
            wing(tip, dir, DIAMOND_LEN / 2.0, -DIAMOND_HALF_WIDTH),
            (tip.x - dir.0 * DIAMOND_LEN, tip.y - dir.1 * DIAMOND_LEN),
        ],
    }
}

#[derive(Debug, Clone, Copy)]
struct Bounds {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl Bounds {
    fn new() -> Self {
        Bounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 0.0,
        }
    }

    fn add(&mut self, x: f64, y: f64) {
        self.min_x = self.min_x.min(x);
        self.min_y = self.min_y.min(y);
        self.max_x = self.max_x.max(x);
        self.max_y = self.max_y.max(y);
    }

    fn add_box(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.add(x0, y0);
        self.add(x1, y1);
    }
}

fn add_node_bounds(bounds: &mut Bounds, nodes: &[DimNode], laid: &[ElkNode], ox: f64, oy: f64) {
    for node in nodes {
        let Some(laid_node) = laid.iter().find(|l| l.id == node.id) else {
            continue;
        };
        let (estimated_w, estimated_h) = estimated_size(node);
        let w = laid_node.width.unwrap_or(estimated_w);
        let h = laid_node.height.unwrap_or(estimated_h);
        let x = ox + laid_node.x.unwrap_or(0.0);
        let y = oy + laid_node.y.unwrap_or(0.0);
        bounds.add_box(x, y, x + w, y + h);
        if !node.children.is_empty() {
            add_node_bounds(bounds, &node.children, &laid_node.children, x, y);
        }
    }
}

fn canvas_bounds(
    doc: &DimDocument,
    laid: &ElkGraph,
    placed: &[Vec<PlacedLabel>],
) -> (f64, f64, f64, f64) {
    let mut bounds = Bounds::new();
    add_node_bounds(&mut bounds, &doc.graph.children, &laid.children, 0.0, 0.0);
    for (i, edge) in doc.graph.edges.iter().enumerate() {
        let Some(laid_edge) = laid.edges.iter().find(|l| l.id == edge.id) else {
            continue;
        };
        let points = route_points(laid_edge);
        for point in &points {
            bounds.add(point.x, point.y);
        }
        let (source_dir, target_dir) = endpoint_dirs(&points);
        let (source_glyph, target_glyph) = edge_glyphs(edge);
        if let Some(first) = points.first() {
            for (x, y) in glyph_extent_points(source_glyph, *first, source_dir) {
                bounds.add(x, y);
            }
        }
        if let Some(last) = points.last() {
            for (x, y) in glyph_extent_points(target_glyph, *last, target_dir) {
                bounds.add(x, y);
            }
        }
        for label in &placed[i] {
            bounds.add_box(
                label.cx - label.width / 2.0,
                label.top,
                label.cx + label.width / 2.0,
                label.top + label.height,
            );
        }
    }
    (
        bounds.min_x,
        bounds.min_y,
        bounds.max_x - bounds.min_x + 1.0,
        bounds.max_y - bounds.min_y + 1.0,
    )
}

fn render_svg(doc: &DimDocument, laid: &ElkGraph, placed: &[Vec<PlacedLabel>]) -> String {
    let (min_x, min_y, width, height) = canvas_bounds(doc, laid, placed);
    let (ox, oy) = (-min_x, -min_y);
    let mut s = String::new();
    s.push_str("<svg\n width=\"");
    s.push_str(&f(width));
    s.push_str("\"\n height=\"");
    s.push_str(&f(height));
    s.push_str("\"\n viewBox=\"0 0 ");
    s.push_str(&f(width));
    s.push(' ');
    s.push_str(&f(height));
    s.push_str("\"\n version=\"1.2\"\n baseProfile=\"tiny\"\n xmlns=\"http://www.w3.org/2000/svg\"\n role=\"img\"\n>\n");
    if let Some(title) = &doc.title {
        s.push_str(&format!("<title>{}</title>\n", xml_escape(title)));
    }
    if let Some(description) = &doc.description {
        s.push_str(&format!("<desc>{}</desc>\n", xml_escape(description)));
    }
    for edge in &doc.graph.edges {
        if let Some(laid_edge) = laid.edges.iter().find(|l| l.id == edge.id) {
            render_edge(&mut s, edge, laid_edge, ox, oy);
        }
    }
    render_nodes(&mut s, &doc.graph.children, &laid.children, ox, oy);
    // Labels paint last, above every route and node, so a route or shape
    // can never cut through a label's white clipping box and text.
    for (i, edge) in doc.graph.edges.iter().enumerate() {
        render_edge_labels(&mut s, edge, &placed[i], ox, oy);
    }
    s.push_str("</svg>");
    s
}

fn push_link_open(s: &mut String, link: &Link) {
    s.push_str("<a href=\"");
    s.push_str(&escape_attr(&link.href));
    s.push('"');
    if let Some(target) = &link.target {
        s.push_str(" target=\"");
        s.push_str(&escape_attr(target));
        s.push('"');
    }
    s.push_str(">\n");
    if let Some(title) = &link.title {
        s.push_str(&format!("<title>{}</title>\n", xml_escape(title)));
    }
}

fn render_edge(s: &mut String, edge: &DimEdge, laid_edge: &ElkEdge, ox: f64, oy: f64) {
    s.push_str(&format!("<g id=\"{}\">\n", escape_attr(&edge.id)));
    if let Some(link) = &edge.link {
        push_link_open(s, link);
    }
    let line_width = if edge.line == Some(LineStyle::Thick) {
        THICK_LINE_WIDTH
    } else {
        LINE_WIDTH
    };
    let dash = if edge.line == Some(LineStyle::Dashed) {
        Some(DASH_PATTERN)
    } else {
        None
    };
    for section in &laid_edge.sections {
        push_section(s, section, ox, oy, line_width, dash);
    }
    let points = route_points(laid_edge);
    if !points.is_empty() {
        let (source_dir, target_dir) = endpoint_dirs(&points);
        let (source_glyph, target_glyph) = edge_glyphs(edge);
        if let Some(first) = points.first() {
            push_glyph(s, source_glyph, *first, source_dir, ox, oy);
        }
        if let Some(last) = points.last() {
            push_glyph(s, target_glyph, *last, target_dir, ox, oy);
        }
    }
    if edge.link.is_some() {
        s.push_str("</a>\n");
    }
    s.push_str("</g>\n");
}

/// Draw one edge's labels in the top layer, inside a separate group so
/// the edge's route group keeps the edge id and the paint order stays
/// route/glyph < node < label.
fn render_edge_labels(s: &mut String, edge: &DimEdge, labels: &[PlacedLabel], ox: f64, oy: f64) {
    if labels.is_empty() {
        return;
    }
    s.push_str(&format!("<g id=\"{}-labels\">\n", escape_attr(&edge.id)));
    if let Some(link) = &edge.link {
        push_link_open(s, link);
    }
    for label in labels {
        push_label(s, label, ox, oy);
    }
    if edge.link.is_some() {
        s.push_str("</a>\n");
    }
    s.push_str("</g>\n");
}

fn push_section(
    s: &mut String,
    section: &EdgeSection,
    ox: f64,
    oy: f64,
    line_width: f64,
    dash: Option<&str>,
) {
    let dash_attr = match dash {
        Some(pattern) => format!(" stroke-dasharray=\"{pattern}\""),
        None => String::new(),
    };
    let start = (ox + section.start_point.x, oy + section.start_point.y);
    let end = (ox + section.end_point.x, oy + section.end_point.y);
    if section.bend_points.is_empty() {
        s.push_str(&format!(
            "  <line fill=\"none\" stroke=\"#000000\" stroke-width=\"{}\"{dash_attr} x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>\n",
            f(line_width),
            f(start.0),
            f(start.1),
            f(end.0),
            f(end.1),
        ));
        return;
    }
    let mut d = format!("M {} {}", f(start.0), f(start.1));
    for point in &section.bend_points {
        d.push_str(&format!(" L {} {}", f(ox + point.x), f(oy + point.y)));
    }
    d.push_str(&format!(" L {} {}", f(end.0), f(end.1)));
    s.push_str(&format!(
        "  <path fill=\"none\" stroke=\"#000000\" stroke-width=\"{}\"{dash_attr} d=\"{d}\"/>\n",
        f(line_width),
    ));
}

fn push_glyph(s: &mut String, glyph: RenderGlyph, tip: Point, dir: (f64, f64), ox: f64, oy: f64) {
    let tip = Point {
        x: tip.x + ox,
        y: tip.y + oy,
    };
    match glyph {
        RenderGlyph::None => {}
        RenderGlyph::OpenCircle => {
            let cx = tip.x - dir.0 * CIRCLE_RADIUS;
            let cy = tip.y - dir.1 * CIRCLE_RADIUS;
            s.push_str(&format!(
                "  <circle fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"{}\" cx=\"{}\" cy=\"{}\" r=\"{}\"/>\n",
                f(GLYPH_STROKE_WIDTH),
                f(cx),
                f(cy),
                f(CIRCLE_RADIUS),
            ));
        }
        RenderGlyph::OpenArrow => {
            let (a, b) = (
                wing(tip, dir, OPEN_ARROW_LEN, OPEN_ARROW_HALF_WIDTH),
                wing(tip, dir, OPEN_ARROW_LEN, -OPEN_ARROW_HALF_WIDTH),
            );
            s.push_str(&format!(
                "  <polyline fill=\"none\" stroke=\"#000000\" stroke-width=\"{}\" points=\"{},{} {},{} {},{}\"/>\n",
                f(GLYPH_STROKE_WIDTH),
                f(a.0),
                f(a.1),
                f(tip.x),
                f(tip.y),
                f(b.0),
                f(b.1),
            ));
        }
        RenderGlyph::FilledArrow => {
            let (a, b) = (
                wing(tip, dir, FILLED_ARROW_LEN, FILLED_ARROW_HALF_WIDTH),
                wing(tip, dir, FILLED_ARROW_LEN, -FILLED_ARROW_HALF_WIDTH),
            );
            s.push_str(&format!(
                "  <polygon fill=\"#000000\" stroke=\"#000000\" stroke-width=\"1.0\" points=\"{},{} {},{} {},{}\"/>\n",
                f(tip.x),
                f(tip.y),
                f(a.0),
                f(a.1),
                f(b.0),
                f(b.1),
            ));
        }
        RenderGlyph::OpenTriangle => {
            let (a, b) = (
                wing(tip, dir, OPEN_TRIANGLE_LEN, OPEN_TRIANGLE_HALF_WIDTH),
                wing(tip, dir, OPEN_TRIANGLE_LEN, -OPEN_TRIANGLE_HALF_WIDTH),
            );
            s.push_str(&format!(
                "  <polygon fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"{}\" points=\"{},{} {},{} {},{}\"/>\n",
                f(GLYPH_STROKE_WIDTH),
                f(tip.x),
                f(tip.y),
                f(a.0),
                f(a.1),
                f(b.0),
                f(b.1),
            ));
        }
        RenderGlyph::Diamond => {
            let (a, b) = (
                wing(tip, dir, DIAMOND_LEN / 2.0, DIAMOND_HALF_WIDTH),
                wing(tip, dir, DIAMOND_LEN / 2.0, -DIAMOND_HALF_WIDTH),
            );
            let back = (tip.x - dir.0 * DIAMOND_LEN, tip.y - dir.1 * DIAMOND_LEN);
            s.push_str(&format!(
                "  <polygon fill=\"#000000\" stroke=\"#000000\" stroke-width=\"1.0\" points=\"{},{} {},{} {},{} {},{}\"/>\n",
                f(tip.x),
                f(tip.y),
                f(a.0),
                f(a.1),
                f(back.0),
                f(back.1),
                f(b.0),
                f(b.1),
            ));
        }
    }
}

fn push_label(s: &mut String, label: &PlacedLabel, ox: f64, oy: f64) {
    let cx = ox + label.cx;
    let top = oy + label.top;
    s.push_str(&format!(
        "  <rect fill=\"#ffffff\" stroke=\"none\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>\n",
        f(cx - label.width / 2.0),
        f(top),
        f(label.width),
        f(label.height),
    ));
    s.push_str(&format!(
        "  <text fill=\"#000000\" x=\"{}\" y=\"{}\" text-anchor=\"middle\" font-family=\"{FONT_FAMILY}\" font-size=\"{FONT_SIZE}\">{}</text>\n",
        f(cx),
        f(top + label.height - TEXT_BASELINE_LIFT),
        xml_escape(&label.text),
    ));
}

fn render_nodes(s: &mut String, nodes: &[DimNode], laid: &[ElkNode], ox: f64, oy: f64) {
    for node in nodes {
        let Some(laid_node) = laid.iter().find(|l| l.id == node.id) else {
            continue;
        };
        let (estimated_w, estimated_h) = estimated_size(node);
        let w = laid_node.width.unwrap_or(estimated_w);
        let h = laid_node.height.unwrap_or(estimated_h);
        let x = ox + laid_node.x.unwrap_or(0.0);
        let y = oy + laid_node.y.unwrap_or(0.0);
        s.push_str(&format!("<g id=\"{}\">\n", escape_attr(&node.id)));
        if let Some(link) = &node.link {
            push_link_open(s, link);
        }
        push_node_ink(s, node, x, y, w, h);
        if node.link.is_some() {
            s.push_str("</a>\n");
        }
        if !node.children.is_empty() {
            render_nodes(s, &node.children, &laid_node.children, x, y);
        }
        s.push_str("</g>\n");
    }
}

/// The vertical extent of a double-rule bar at horizontal position `bar_x`
/// inside the drawn shape: the rule runs between the shape's top and
/// bottom outlines at that x.
fn bar_span(shape: NodeShape, sx: f64, sy: f64, sw: f64, sh: f64, bar_x: f64) -> (f64, f64) {
    match shape {
        NodeShape::Rect => (sy, sy + sh),
        NodeShape::Ellipse => {
            let rx = sw / 2.0;
            let ry = sh / 2.0;
            if rx <= 0.0 || ry <= 0.0 {
                return (sy, sy);
            }
            let t = (bar_x - (sx + sw / 2.0)) / rx;
            if t.abs() >= 1.0 {
                return (sy, sy);
            }
            let half = ry * (1.0 - t * t).sqrt();
            let cy = sy + ry;
            (cy - half, cy + half)
        }
        NodeShape::Rounded => {
            let r = (sw / 2.0).min(sh / 2.0);
            let (mut top, mut bottom) = (sy, sy + sh);
            let corner = if bar_x < sx + r {
                Some(bar_x - (sx + r))
            } else if bar_x > sx + sw - r {
                Some(bar_x - (sx + sw - r))
            } else {
                None
            };
            if let Some(dx) = corner {
                let inside = (r * r - dx * dx).max(0.0).sqrt();
                top = sy + r - inside;
                bottom = sy + sh - r + inside;
            }
            (top, bottom)
        }
    }
}

fn push_node_ink(s: &mut String, node: &DimNode, x: f64, y: f64, w: f64, h: f64) {
    let shape = node.shape.unwrap_or(NodeShape::Rect);
    let frame = node.frame.unwrap_or(Frame::None);
    let has_frame = frame != Frame::None;
    let extra_lines = if has_frame {
        node.content.len().saturating_sub(1)
    } else {
        0
    };
    let bottom_band = extra_lines as f64 * EXTRA_LINE_HEIGHT;
    let (sx, sy, sw, sh) = if has_frame {
        (
            x + FRAME_INSET,
            y + FRAME_INSET,
            (w - 2.0 * FRAME_INSET).max(0.0),
            (h - 2.0 * FRAME_INSET - bottom_band).max(0.0),
        )
    } else {
        (x, y, w, h)
    };

    if has_frame {
        let dash_attr = if frame == Frame::Dashed {
            format!(" stroke-dasharray=\"{DASH_PATTERN}\"")
        } else {
            String::new()
        };
        s.push_str(&format!(
            "  <rect fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"1.0\"{dash_attr} x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>\n",
            f(x),
            f(y),
            f(w),
            f(h),
        ));
    }

    let dash_attr = if node.stroke == Some(StrokeStyle::Dashed) {
        format!(" stroke-dasharray=\"{DASH_PATTERN}\"")
    } else {
        String::new()
    };
    match shape {
        NodeShape::Ellipse => {
            s.push_str(&format!(
                "  <ellipse fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"1.0\"{dash_attr} cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"/>\n",
                f(sx + sw / 2.0),
                f(sy + sh / 2.0),
                f(sw / 2.0),
                f(sh / 2.0),
            ));
        }
        NodeShape::Rect | NodeShape::Rounded => {
            let radius_attr = if shape == NodeShape::Rounded {
                let radius = (sw / 2.0).min(sh / 2.0);
                format!(" rx=\"{}\" ry=\"{}\"", f(radius), f(radius))
            } else {
                String::new()
            };
            s.push_str(&format!(
                "  <rect fill=\"#ffffff\" stroke=\"#000000\" stroke-width=\"1.0\"{dash_attr}{radius_attr} x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>\n",
                f(sx),
                f(sy),
                f(sw),
                f(sh),
            ));
        }
    }

    match node.bars.unwrap_or(Bars::None) {
        Bars::None => {}
        side => {
            // One inner rule inset by a tenth of the width: with the
            // shape outline it forms the double rule of simple, SELECT
            // and ENUMERATION symbols (JSDAI Annex D rendering).
            let bar_x = match side {
                Bars::Left => sx + sw * BAR_INSET_FRACTION,
                Bars::Right => sx + sw - sw * BAR_INSET_FRACTION,
                Bars::None => sx,
            };
            let (y1, y2) = bar_span(shape, sx, sy, sw, sh, bar_x);
            if y2 > y1 {
                s.push_str(&format!(
                    "  <line fill=\"none\" stroke=\"#000000\" stroke-width=\"1.0\"{dash_attr} x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>\n",
                    f(bar_x),
                    f(y1),
                    f(bar_x),
                    f(y2),
                ));
            }
        }
    }

    let divider = node.divider == Some(true);
    if divider {
        let mid_y = sy + sh / 2.0;
        s.push_str(&format!(
            "  <line fill=\"none\" stroke=\"#000000\" stroke-width=\"1.0\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>\n",
            f(sx),
            f(mid_y),
            f(sx + sw),
            f(mid_y),
        ));
    }

    let lines: Vec<(&str, &str)> = node
        .content
        .iter()
        .map(|block| (block.text.as_str(), block.role.as_str()))
        .collect();
    if lines.is_empty() {
        return;
    }
    let mut baselines: Vec<(usize, f64)> = Vec::with_capacity(lines.len());
    if has_frame {
        // the first content line sits inside the rounded shape; further
        // lines sit in the band below it, inside the frame
        baselines.push((0, sy + sh / 2.0 + TEXT_BASELINE_LIFT));
        for j in 1..lines.len() {
            baselines.push((j, sy + sh + j as f64 * EXTRA_LINE_HEIGHT - 4.0));
        }
    } else if divider {
        // the first line sits in the upper band, the rest in the lower
        baselines.push((0, sy + sh / 4.0 + TEXT_BASELINE_LIFT));
        let lower_count = lines.len().saturating_sub(1) as f64;
        if lower_count > 0.0 {
            let band_mid = sy + sh * 0.75;
            let first_top = band_mid - (lower_count - 1.0) * CONTENT_LINE_HEIGHT / 2.0;
            for (i, _) in lines.iter().enumerate().skip(1) {
                baselines.push((
                    i,
                    first_top + (i - 1) as f64 * CONTENT_LINE_HEIGHT + TEXT_BASELINE_LIFT,
                ));
            }
        }
    } else {
        let count = lines.len() as f64;
        let line_height = if count > 1.0 {
            CONTENT_LINE_HEIGHT
        } else {
            0.0
        };
        let start_y = sy + sh / 2.0 - (count - 1.0) * line_height / 2.0;
        for i in 0..lines.len() {
            baselines.push((i, start_y + i as f64 * line_height + TEXT_BASELINE_LIFT));
        }
    }
    let cx = sx + sw / 2.0;
    for (i, baseline) in baselines {
        let (text, role) = lines[i];
        let weight = if role == "title" {
            " font-weight=\"bold\""
        } else {
            ""
        };
        s.push_str(&format!(
            "  <text fill=\"#000000\" x=\"{}\" y=\"{}\" text-anchor=\"middle\" font-family=\"{FONT_FAMILY}\" font-size=\"{FONT_SIZE}\"{weight}>{}</text>\n",
            f(cx),
            f(baseline),
            xml_escape(text),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DimEdgeLabel;

    fn geometry(x: f64, y: f64, w: f64, h: f64) -> Geometry {
        Geometry { x, y, w, h }
    }

    fn straight_edge(start: Point, end: Point) -> ElkEdge {
        ElkEdge {
            id: "e".into(),
            sources: vec!["a".into()],
            targets: vec!["b".into()],
            sections: vec![EdgeSection {
                id: "e_section".into(),
                start_point: start,
                end_point: end,
                bend_points: Vec::new(),
                incoming_shape: Some("a".into()),
                outgoing_shape: Some("b".into()),
            }],
            labels: Vec::new(),
            layout_options: Default::default(),
        }
    }

    fn spec(
        text: &str,
        width: f64,
        height: f64,
        placement: LabelPlacement,
        side: LabelSide,
        offset: f64,
    ) -> LabelSpec {
        LabelSpec {
            text: text.to_string(),
            width,
            height,
            positioned: Some(Positioned {
                placement,
                side,
                offset,
            }),
        }
    }

    #[test]
    fn ellipse_clip_scales_anchors_onto_the_outline() {
        let g = geometry(10.0, 20.0, 100.0, 50.0);
        // the side midpoint is on the ellipse and stays put
        assert_eq!(
            clip_to_shape(NodeShape::Ellipse, g, 110.0, 45.0),
            Point { x: 110.0, y: 45.0 }
        );
        // an offset point on the bounding-box side moves onto the ellipse
        let p = clip_to_shape(NodeShape::Ellipse, g, 110.0, 35.0);
        assert!(p.x < 110.0);
        let dx = (p.x - 60.0) / 50.0;
        let dy = (p.y - 45.0) / 25.0;
        assert!((dx * dx + dy * dy - 1.0).abs() < 1e-9, "{p:?}");
    }

    #[test]
    fn rounded_clip_projects_corner_points_onto_the_arc() {
        let g = geometry(0.0, 0.0, 80.0, 20.0);
        // a point on the flat part of the right side stays
        assert_eq!(
            clip_to_shape(NodeShape::Rounded, g, 80.0, 10.0),
            Point { x: 80.0, y: 10.0 }
        );
        // a point in the top-right corner square pulls onto the corner arc
        let p = clip_to_shape(NodeShape::Rounded, g, 80.0, 2.0);
        assert!(p.x < 80.0, "{p:?}");
        let r = (80.0 / 2.0_f64).min(20.0 / 2.0_f64);
        let cx = 80.0 - r;
        let cy = r;
        let distance = ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt();
        assert!((distance - r).abs() < 1e-9, "{distance}");
    }

    #[test]
    fn rect_clip_keeps_boundary_points_and_clamps_outside_ones() {
        let g = geometry(0.0, 0.0, 80.0, 20.0);
        assert_eq!(
            clip_to_shape(NodeShape::Rect, g, 80.0, 3.0),
            Point { x: 80.0, y: 3.0 }
        );
        // an endpoint outside the box (e.g. a port left behind by a
        // resized compound node) clamps onto the boundary
        assert_eq!(
            clip_to_shape(NodeShape::Rect, g, 120.0, 50.0),
            Point { x: 80.0, y: 20.0 }
        );
        // an interior point is left alone
        assert_eq!(
            clip_to_shape(NodeShape::Rect, g, 10.0, 5.0),
            Point { x: 10.0, y: 5.0 }
        );
    }

    #[test]
    fn side_anchors_spread_edges_evenly_across_the_node_side() {
        // two edges sit 8 apart, centred on a 40-unit side
        assert_eq!(side_anchor_coordinates(0.0, 40.0, 1), vec![20.0]);
        assert_eq!(side_anchor_coordinates(0.0, 40.0, 2), vec![16.0, 24.0]);
        // five edges reach the side margin (4) at 8 apart
        assert_eq!(
            side_anchor_coordinates(0.0, 40.0, 5),
            vec![4.0, 12.0, 20.0, 28.0, 36.0]
        );
        // beyond five the spacing compresses to fit between the margins
        let seven = side_anchor_coordinates(0.0, 40.0, 7);
        assert_eq!(seven.first().copied(), Some(4.0));
        assert_eq!(seven.last().copied(), Some(36.0));
        assert!((seven[1] - seven[0] - 32.0 / 6.0).abs() < 1e-9);
        // a tall side (tall node) gives every edge its own label row
        assert_eq!(
            side_anchor_coordinates(0.0, 120.0, 3),
            vec![4.0, 60.0, 116.0]
        );
        let five_tall = side_anchor_coordinates(10.0, 120.0, 5);
        assert_eq!(five_tall.first().copied(), Some(14.0));
        assert_eq!(five_tall.last().copied(), Some(126.0));
        assert!((five_tall[1] - five_tall[0] - 28.0).abs() < 1e-9);
    }

    #[test]
    fn thick_edges_share_one_trunk_anchor_while_thin_edges_spread() {
        let mut groups: BTreeMap<String, Vec<SideAnchor>> = BTreeMap::new();
        groups.insert(
            "a".to_string(),
            vec![
                SideAnchor {
                    edge: 0,
                    other: 10.0,
                    current: 20.0,
                    origin: 0.0,
                    extent: 40.0,
                    thick: true,
                },
                SideAnchor {
                    edge: 1,
                    other: 20.0,
                    current: 20.0,
                    origin: 0.0,
                    extent: 40.0,
                    thick: true,
                },
                SideAnchor {
                    edge: 2,
                    other: 5.0,
                    current: 20.0,
                    origin: 0.0,
                    extent: 40.0,
                    thick: false,
                },
            ],
        );
        let mut shifts = vec![0.0; 3];
        distribute_side_shifts(&mut groups, &mut shifts);
        assert_eq!(
            shifts[0], shifts[1],
            "thick edges must share a trunk anchor"
        );
        assert_ne!(shifts[0], shifts[2], "the thin edge needs its own anchor");
        assert!((shifts[0] - 4.0).abs() < 1e-9, "{shifts:?}");
        assert!((shifts[2] + 4.0).abs() < 1e-9, "{shifts:?}");
    }

    #[test]
    fn self_loop_section_leaves_and_reenters_the_right_side() {
        let g = geometry(10.0, 20.0, 100.0, 40.0);
        let section = self_loop_section("loop", "a", g, NodeShape::Rect, 0);
        assert_eq!(section.start_point, Point { x: 110.0, y: 30.0 });
        assert_eq!(section.end_point, Point { x: 110.0, y: 50.0 });
        assert_eq!(section.bend_points.len(), 2);
        assert_eq!(section.bend_points[0], Point { x: 134.0, y: 30.0 });
        assert_eq!(section.bend_points[1], Point { x: 134.0, y: 50.0 });
        assert_eq!(section.incoming_shape.as_deref(), Some("a"));
        assert_eq!(section.outgoing_shape.as_deref(), Some("a"));
        // a second loop on the same node reaches 12 further out
        let second = self_loop_section("loop2", "a", g, NodeShape::Rect, 1);
        assert_eq!(second.bend_points[0].x, 146.0);
    }

    #[test]
    fn self_loop_on_an_ellipse_attaches_on_the_outline() {
        let g = geometry(0.0, 0.0, 120.0, 40.0);
        let section = self_loop_section("loop", "e", g, NodeShape::Ellipse, 0);
        for point in [section.start_point, section.end_point] {
            let dx = (point.x - 60.0) / 60.0;
            let dy = (point.y - 20.0) / 20.0;
            assert!((dx * dx + dy * dy - 1.0).abs() < 1e-9, "{point:?}");
        }
        assert_eq!(section.bend_points[0].x, 120.0 + LOOP_EXTENT);
    }

    #[test]
    fn positioned_labels_place_by_placement_and_side() {
        let edge = straight_edge(Point { x: 0.0, y: 0.0 }, Point { x: 100.0, y: 0.0 });
        let specs = vec![
            spec(
                "role",
                40.0,
                16.0,
                LabelPlacement::Source,
                LabelSide::Above,
                0.0,
            ),
            spec(
                "card",
                20.0,
                16.0,
                LabelPlacement::Source,
                LabelSide::Below,
                0.0,
            ),
            spec(
                "end",
                30.0,
                16.0,
                LabelPlacement::Target,
                LabelSide::Above,
                0.0,
            ),
            spec(
                "mid",
                20.0,
                16.0,
                LabelPlacement::Middle,
                LabelSide::Right,
                4.0,
            ),
        ];
        let placed = place_labels(&edge, &specs);
        // source/above: box's near edge starts at the source anchor
        assert_eq!(placed[0].cx, 20.0);
        assert_eq!(placed[0].top, -16.0);
        // source/below: box starts at the route, below it
        assert_eq!(placed[1].cx, 10.0);
        assert_eq!(placed[1].top, 0.0);
        // target/above: box's trailing edge sits at the target anchor
        assert_eq!(placed[2].cx, 85.0);
        assert_eq!(placed[2].top, -16.0);
        // middle/right with offset 4: the near edge is 4 right of the midpoint
        assert_eq!(placed[3].cx, 64.0);
        assert_eq!(placed[3].top, -8.0);
    }

    #[test]
    fn labels_on_the_same_placement_and_side_stack_outward() {
        // vertical route: source/right labels stack along x by width + 2
        let edge = straight_edge(Point { x: 0.0, y: 0.0 }, Point { x: 0.0, y: 100.0 });
        let specs = vec![
            spec(
                "A",
                20.0,
                16.0,
                LabelPlacement::Source,
                LabelSide::Right,
                0.0,
            ),
            spec(
                "B",
                30.0,
                16.0,
                LabelPlacement::Source,
                LabelSide::Right,
                0.0,
            ),
        ];
        let placed = place_labels(&edge, &specs);
        let first = (placed[0].cx - 10.0, placed[0].cx + 10.0);
        let second = (placed[1].cx - 15.0, placed[1].cx + 15.0);
        assert!(first.1 <= second.0, "{first:?} vs {second:?}");
        assert_eq!(placed[0].top, placed[1].top);

        // horizontal route: source/above labels stack upward by height + 2
        let edge = straight_edge(Point { x: 0.0, y: 0.0 }, Point { x: 100.0, y: 0.0 });
        let specs = vec![
            spec(
                "A",
                20.0,
                16.0,
                LabelPlacement::Source,
                LabelSide::Above,
                0.0,
            ),
            spec(
                "B",
                20.0,
                16.0,
                LabelPlacement::Source,
                LabelSide::Above,
                0.0,
            ),
        ];
        let placed = place_labels(&edge, &specs);
        assert_eq!(placed[0].top, -16.0);
        assert_eq!(placed[1].top, -34.0);
    }

    #[test]
    fn avoiding_placement_keeps_labels_off_nodes_and_each_other() {
        let edge = straight_edge(Point { x: 0.0, y: 0.0 }, Point { x: 0.0, y: 100.0 });
        let specs = vec![
            spec(
                "A",
                40.0,
                18.0,
                LabelPlacement::Source,
                LabelSide::Above,
                0.0,
            ),
            spec(
                "B",
                40.0,
                18.0,
                LabelPlacement::Source,
                LabelSide::Above,
                0.0,
            ),
            spec(
                "C",
                40.0,
                18.0,
                LabelPlacement::Middle,
                LabelSide::Left,
                0.0,
            ),
        ];
        // the source node box sits behind the preferred source/above spot
        let node_box = LabelBox {
            x: -30.0,
            y: -10.0,
            w: 60.0,
            h: 40.0,
        };
        let mut obstacles = vec![node_box];
        let placed = place_labels_avoiding(&edge, &specs, &mut obstacles);
        assert_eq!(placed.len(), 3);
        let boxes: Vec<LabelBox> = placed
            .iter()
            .map(|label| LabelBox::from_center_top(label.cx, label.top, label.width, label.height))
            .collect();
        for (index, label_box) in boxes.iter().enumerate() {
            assert!(!label_box.overlaps(&node_box), "label {index} inside node");
            for other in boxes.iter().skip(index + 1) {
                assert!(!label_box.overlaps(other), "labels {index} overlap");
            }
        }
    }

    #[test]
    fn legacy_label_keeps_elkrb_center_placement() {
        let edge = straight_edge(Point { x: 0.0, y: 0.0 }, Point { x: 100.0, y: 60.0 });
        let legacy = LabelSpec {
            text: "old".into(),
            width: 30.0,
            height: 20.0,
            positioned: None,
        };
        let positioned = spec(
            "new",
            30.0,
            20.0,
            LabelPlacement::Middle,
            LabelSide::Above,
            0.0,
        );
        let placed = place_labels(&edge, &[legacy, positioned]);
        // the 0.1 label centers on the route midpoint and stacks above the
        // start point's y (elkrb's CENTER placement)
        assert_eq!(placed[0].cx, 50.0);
        assert_eq!(placed[0].top, -25.0);
        // the 0.2 label sits at the route midpoint on its side
        assert_eq!(placed[1].cx, 50.0);
        assert_eq!(placed[1].top, 30.0 - 20.0);
    }

    #[test]
    fn label_specs_collect_the_legacy_label_and_the_labels_array() {
        let edge = DimEdge {
            id: "e".into(),
            sources: vec!["a".into()],
            targets: vec!["b".into()],
            label: Some(crate::EdgeLabel {
                text: "legacy".into(),
            }),
            style: None,
            sections: vec![],
            layout_options: Default::default(),
            line: None,
            ends: None,
            labels: vec![
                DimEdgeLabel {
                    text: "card".into(),
                    placement: Some(LabelPlacement::Source),
                    side: Some(LabelSide::Below),
                    offset: Some(2.0),
                    role: Some("cardinality".into()),
                    width: Some(40.0),
                    height: Some(16.0),
                },
                DimEdgeLabel {
                    text: "bare".into(),
                    placement: None,
                    side: None,
                    offset: None,
                    role: None,
                    width: None,
                    height: None,
                },
            ],
            link: None,
        };
        let specs = edge_label_specs(&edge);
        assert_eq!(specs.len(), 3);
        assert!(specs[0].positioned.is_none());
        let card = specs[1].positioned.unwrap();
        assert_eq!(card.placement, LabelPlacement::Source);
        assert_eq!(card.side, LabelSide::Below);
        assert_eq!(card.offset, 2.0);
        assert_eq!((specs[1].width, specs[1].height), (40.0, 16.0));
        // a labels[] entry with no placement resolves to the DIM 0.2 defaults
        let bare = specs[2].positioned.unwrap();
        assert_eq!(bare.placement, LabelPlacement::Middle);
        assert_eq!(bare.side, LabelSide::Above);
        assert_eq!(bare.offset, DEFAULT_LABEL_OFFSET);
    }
}
