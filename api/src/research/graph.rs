//! The research graph (#366): which points and edges of `research.graph_nodes` and
//! `research.graph_edges` one view draws. Pure, so each scope is tested without a database.

use std::collections::{HashSet, VecDeque};

use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub(super) struct Node {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub teacher_id: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub deleted: bool,
    /// Whether a downloaded picture may show it: its teacher agreed to research use, or it is
    /// nobody's.
    pub exportable: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub(super) struct Edge {
    pub source: String,
    pub target: String,
    pub kind: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub(super) struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    /// Every point.
    All,
    /// One teacher's points, every point one edge away from them, and the teachers who own those.
    Teacher(i64),
    /// One worksheet's line of remixes and compositions (three steps up and down), what each of
    /// them uses, the 課堂活動 planned from them, their owners, and who saved or stickered it.
    Worksheet(i64),
}

/// How many remix or compose steps the worksheet view follows each way.
const CHAIN_DEPTH: usize = 3;

/// The scope's points (sorted by id) and the edges between them (sorted by source, target,
/// kind); None when the scope's teacher or worksheet is not a point of the graph.
pub(super) fn scoped(nodes: Vec<Node>, edges: Vec<Edge>, scope: Scope) -> Option<Graph> {
    let known: HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();
    let mut edges: Vec<Edge> = edges
        .into_iter()
        .filter(|e| known.contains(e.source.as_str()) && known.contains(e.target.as_str()))
        .collect();
    let picked = match scope {
        Scope::All => None,
        Scope::Teacher(id) => Some(teacher_scope(&nodes, &edges, id)?),
        Scope::Worksheet(id) => Some(worksheet_scope(&edges, &known, id)?),
    };
    let mut nodes = match picked {
        None => nodes,
        Some((mut ids, mut kept)) => {
            // Every drawn point is drawn with its owner, so borrowing between teachers shows.
            for edge in &edges {
                if edge.kind == "own" && ids.contains(&edge.target) {
                    ids.insert(edge.source.clone());
                    kept.push(edge.clone());
                }
            }
            edges = kept;
            nodes.into_iter().filter(|n| ids.contains(&n.id)).collect()
        }
    };
    nodes.sort_by(|a, b| a.id.cmp(&b.id));
    edges.sort_by(|a, b| (&a.source, &a.target, &a.kind).cmp(&(&b.source, &b.target, &b.kind)));
    edges.dedup_by(|a, b| a.source == b.source && a.target == b.target && a.kind == b.kind);
    Some(Graph { nodes, edges })
}

/// The teacher's own points, every point one edge away from them, and the edges that touch
/// the teacher's points.
fn teacher_scope(
    nodes: &[Node],
    edges: &[Edge],
    teacher: i64,
) -> Option<(HashSet<String>, Vec<Edge>)> {
    let focus = format!("teacher:{teacher}");
    if !nodes.iter().any(|n| n.id == focus) {
        return None;
    }
    let mine: HashSet<&str> = nodes
        .iter()
        .filter(|n| n.teacher_id == Some(teacher))
        .map(|n| n.id.as_str())
        .collect();
    let mut ids: HashSet<String> = mine.iter().map(|id| id.to_string()).collect();
    let mut kept = Vec::new();
    for edge in edges {
        if mine.contains(edge.source.as_str()) || mine.contains(edge.target.as_str()) {
            ids.insert(edge.source.clone());
            ids.insert(edge.target.clone());
            kept.push(edge.clone());
        }
    }
    Some((ids, kept))
}

/// The worksheet, its remix and compose line up to three steps each way, the materials and
/// resources those worksheets use, the 課堂活動 planned from them, the curriculum items those
/// worksheets and activities align with, and who saved or put a sticker on the worksheet itself.
fn worksheet_scope(
    edges: &[Edge],
    known: &HashSet<&str>,
    worksheet: i64,
) -> Option<(HashSet<String>, Vec<Edge>)> {
    let focus = format!("worksheet:{worksheet}");
    if !known.contains(focus.as_str()) {
        return None;
    }
    let lineage: Vec<&Edge> = edges
        .iter()
        .filter(|e| e.kind == "remix" || e.kind == "compose")
        .collect();
    // A remix or compose edge points from the newer worksheet to its source: ancestors are
    // reached along edges, descendants against them.
    let mut chain: HashSet<String> = HashSet::from([focus.clone()]);
    for upward in [true, false] {
        let mut queue = VecDeque::from([(focus.clone(), 0usize)]);
        while let Some((at, depth)) = queue.pop_front() {
            if depth == CHAIN_DEPTH {
                continue;
            }
            for edge in &lineage {
                let next = match upward {
                    true if edge.source == at => &edge.target,
                    false if edge.target == at => &edge.source,
                    _ => continue,
                };
                if chain.insert(next.clone()) {
                    queue.push_back((next.clone(), depth + 1));
                }
            }
        }
    }
    let mut ids = chain.clone();
    let mut kept = Vec::new();
    for edge in edges {
        let (s, t) = (chain.contains(&edge.source), chain.contains(&edge.target));
        let take = match edge.kind.as_str() {
            "remix" | "compose" => s && t,
            "use" => s,
            "plan" => t,
            "save" | "sticker" => edge.target == focus,
            _ => false,
        };
        if take {
            ids.insert(edge.source.clone());
            ids.insert(edge.target.clone());
            kept.push(edge.clone());
        }
    }
    // Only worksheets of the line and the activities planned from them start an aligns edge.
    for edge in edges {
        if edge.kind == "aligns" && ids.contains(&edge.source) {
            ids.insert(edge.target.clone());
            kept.push(edge.clone());
        }
    }
    Some((ids, kept))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn node(id: &str, kind: &str, teacher: Option<i64>, day: u32) -> Node {
        Node {
            id: id.to_string(),
            kind: kind.to_string(),
            label: id.to_string(),
            teacher_id: teacher,
            created_at: Utc.with_ymd_and_hms(2026, 9, day, 0, 0, 0).unwrap(),
            deleted: false,
            exportable: true,
        }
    }

    fn edge(source: &str, target: &str, kind: &str) -> Edge {
        Edge {
            source: source.to_string(),
            target: target.to_string(),
            kind: kind.to_string(),
            created_at: Utc.with_ymd_and_hms(2026, 9, 1, 0, 0, 0).unwrap(),
        }
    }

    fn ids(g: &Graph) -> Vec<&str> {
        g.nodes.iter().map(|n| n.id.as_str()).collect()
    }

    fn links(g: &Graph) -> Vec<(&str, &str, &str)> {
        g.edges
            .iter()
            .map(|e| (e.source.as_str(), e.target.as_str(), e.kind.as_str()))
            .collect()
    }

    fn world() -> (Vec<Node>, Vec<Edge>) {
        let nodes = vec![
            node("teacher:1", "teacher", Some(1), 1),
            node("teacher:2", "teacher", Some(2), 1),
            node("teacher:3", "teacher", Some(3), 1),
            node("unit:10", "unit", Some(1), 2),
            node("lesson:11", "lesson", Some(1), 2),
            node("material:12", "own_material", Some(1), 3),
            node("material:90", "platform_material", None, 3),
            node("curriculum:E-A1", "curriculum", None, 4),
            node("worksheet:20", "worksheet", Some(1), 5),
            node("worksheet:21", "worksheet", Some(2), 5),
            node("worksheet:22", "worksheet", Some(3), 5),
            node("worksheet:23", "worksheet", Some(3), 5),
            node("worksheet:24", "worksheet", Some(2), 5),
            node("worksheet:25", "worksheet", Some(1), 5),
            node("worksheet:26", "worksheet", Some(2), 5),
            node("activity:30", "activity", Some(1), 6),
            node("resource:40", "resource", Some(2), 6),
        ];
        let edges = vec![
            edge("teacher:1", "unit:10", "own"),
            edge("teacher:1", "material:12", "own"),
            edge("teacher:1", "worksheet:20", "own"),
            edge("teacher:1", "worksheet:25", "own"),
            edge("teacher:1", "activity:30", "own"),
            edge("teacher:2", "worksheet:21", "own"),
            edge("teacher:2", "worksheet:24", "own"),
            edge("teacher:2", "worksheet:26", "own"),
            edge("teacher:2", "resource:40", "own"),
            edge("teacher:3", "worksheet:22", "own"),
            edge("teacher:3", "worksheet:23", "own"),
            edge("lesson:11", "unit:10", "belong"),
            edge("worksheet:20", "lesson:11", "belong"),
            edge("worksheet:20", "material:12", "use"),
            edge("worksheet:20", "material:90", "use"),
            edge("worksheet:21", "material:90", "use"),
            edge("worksheet:20", "resource:40", "use"),
            edge("activity:30", "worksheet:20", "plan"),
            edge("activity:30", "curriculum:E-A1", "aligns"),
            edge("worksheet:21", "worksheet:20", "remix"),
            edge("worksheet:22", "worksheet:21", "remix"),
            edge("worksheet:23", "worksheet:22", "remix"),
            edge("worksheet:24", "worksheet:23", "remix"),
            edge("worksheet:20", "worksheet:25", "compose"),
            edge("worksheet:25", "worksheet:26", "compose"),
            edge("teacher:3", "worksheet:20", "save"),
            edge("teacher:2", "worksheet:20", "sticker"),
            edge("teacher:1", "worksheet:21", "save"),
            edge("worksheet:20", "material:999", "use"),
        ];
        (nodes, edges)
    }

    #[test]
    fn all_keeps_every_point_and_drops_dangling_edges() {
        let (nodes, mut edges) = world();
        edges.push(edge("activity:30", "worksheet:20", "plan"));
        let g = scoped(nodes, edges, Scope::All).unwrap();
        assert_eq!(
            ids(&g),
            vec![
                "activity:30",
                "curriculum:E-A1",
                "lesson:11",
                "material:12",
                "material:90",
                "resource:40",
                "teacher:1",
                "teacher:2",
                "teacher:3",
                "unit:10",
                "worksheet:20",
                "worksheet:21",
                "worksheet:22",
                "worksheet:23",
                "worksheet:24",
                "worksheet:25",
                "worksheet:26",
            ]
        );
        assert_eq!(
            links(&g),
            vec![
                ("activity:30", "curriculum:E-A1", "aligns"),
                ("activity:30", "worksheet:20", "plan"),
                ("lesson:11", "unit:10", "belong"),
                ("teacher:1", "activity:30", "own"),
                ("teacher:1", "material:12", "own"),
                ("teacher:1", "unit:10", "own"),
                ("teacher:1", "worksheet:20", "own"),
                ("teacher:1", "worksheet:21", "save"),
                ("teacher:1", "worksheet:25", "own"),
                ("teacher:2", "resource:40", "own"),
                ("teacher:2", "worksheet:20", "sticker"),
                ("teacher:2", "worksheet:21", "own"),
                ("teacher:2", "worksheet:24", "own"),
                ("teacher:2", "worksheet:26", "own"),
                ("teacher:3", "worksheet:20", "save"),
                ("teacher:3", "worksheet:22", "own"),
                ("teacher:3", "worksheet:23", "own"),
                ("worksheet:20", "lesson:11", "belong"),
                ("worksheet:20", "material:12", "use"),
                ("worksheet:20", "material:90", "use"),
                ("worksheet:20", "resource:40", "use"),
                ("worksheet:20", "worksheet:25", "compose"),
                ("worksheet:21", "material:90", "use"),
                ("worksheet:21", "worksheet:20", "remix"),
                ("worksheet:22", "worksheet:21", "remix"),
                ("worksheet:23", "worksheet:22", "remix"),
                ("worksheet:24", "worksheet:23", "remix"),
                ("worksheet:25", "worksheet:26", "compose"),
            ]
        );
        assert!(g.edges.iter().all(|e| e.target != "material:999"));
    }

    #[test]
    fn a_missing_teacher_or_worksheet_is_none() {
        let (nodes, edges) = world();
        assert!(scoped(nodes.clone(), edges.clone(), Scope::Teacher(9)).is_none());
        assert!(scoped(nodes.clone(), edges.clone(), Scope::Worksheet(99)).is_none());
        assert!(scoped(nodes, edges, Scope::Worksheet(10)).is_none());
    }

    #[test]
    fn teacher_scope_draws_their_points_one_step_out_and_the_owners() {
        let (nodes, edges) = world();
        let g = scoped(nodes, edges, Scope::Teacher(2)).unwrap();
        assert_eq!(
            ids(&g),
            vec![
                "material:90",
                "resource:40",
                "teacher:1",
                "teacher:2",
                "teacher:3",
                "worksheet:20",
                "worksheet:21",
                "worksheet:22",
                "worksheet:23",
                "worksheet:24",
                "worksheet:25",
                "worksheet:26",
            ]
        );
        assert_eq!(
            links(&g),
            vec![
                ("teacher:1", "worksheet:20", "own"),
                ("teacher:1", "worksheet:21", "save"),
                ("teacher:1", "worksheet:25", "own"),
                ("teacher:2", "resource:40", "own"),
                ("teacher:2", "worksheet:20", "sticker"),
                ("teacher:2", "worksheet:21", "own"),
                ("teacher:2", "worksheet:24", "own"),
                ("teacher:2", "worksheet:26", "own"),
                ("teacher:3", "worksheet:22", "own"),
                ("teacher:3", "worksheet:23", "own"),
                ("worksheet:20", "resource:40", "use"),
                ("worksheet:21", "material:90", "use"),
                ("worksheet:21", "worksheet:20", "remix"),
                ("worksheet:22", "worksheet:21", "remix"),
                ("worksheet:24", "worksheet:23", "remix"),
                ("worksheet:25", "worksheet:26", "compose"),
            ]
        );
        let drawn: HashSet<&str> = ids(&g).into_iter().collect();
        for absent in [
            "unit:10",
            "lesson:11",
            "material:12",
            "activity:30",
            "curriculum:E-A1",
        ] {
            assert!(!drawn.contains(absent), "{absent} should not be drawn");
        }
        assert!(links(&g).contains(&("teacher:1", "worksheet:20", "own")));
        assert!(!links(&g).contains(&("worksheet:20", "lesson:11", "belong")));
    }

    #[test]
    fn worksheet_scope_follows_three_remix_steps_each_way() {
        let (nodes, edges) = world();
        let g = scoped(nodes, edges, Scope::Worksheet(20)).unwrap();
        assert_eq!(
            ids(&g),
            vec![
                "activity:30",
                "curriculum:E-A1",
                "material:12",
                "material:90",
                "resource:40",
                "teacher:1",
                "teacher:2",
                "teacher:3",
                "worksheet:20",
                "worksheet:21",
                "worksheet:22",
                "worksheet:23",
                "worksheet:25",
                "worksheet:26",
            ]
        );
        assert_eq!(
            links(&g),
            vec![
                ("activity:30", "curriculum:E-A1", "aligns"),
                ("activity:30", "worksheet:20", "plan"),
                ("teacher:1", "activity:30", "own"),
                ("teacher:1", "material:12", "own"),
                ("teacher:1", "worksheet:20", "own"),
                ("teacher:1", "worksheet:25", "own"),
                ("teacher:2", "resource:40", "own"),
                ("teacher:2", "worksheet:20", "sticker"),
                ("teacher:2", "worksheet:21", "own"),
                ("teacher:2", "worksheet:26", "own"),
                ("teacher:3", "worksheet:20", "save"),
                ("teacher:3", "worksheet:22", "own"),
                ("teacher:3", "worksheet:23", "own"),
                ("worksheet:20", "material:12", "use"),
                ("worksheet:20", "material:90", "use"),
                ("worksheet:20", "resource:40", "use"),
                ("worksheet:20", "worksheet:25", "compose"),
                ("worksheet:21", "material:90", "use"),
                ("worksheet:21", "worksheet:20", "remix"),
                ("worksheet:22", "worksheet:21", "remix"),
                ("worksheet:23", "worksheet:22", "remix"),
                ("worksheet:25", "worksheet:26", "compose"),
            ]
        );
        let drawn: HashSet<&str> = ids(&g).into_iter().collect();
        for absent in ["worksheet:24", "unit:10", "lesson:11"] {
            assert!(!drawn.contains(absent), "{absent} should not be drawn");
        }
        assert!(!links(&g).contains(&("teacher:1", "worksheet:21", "save")));
        assert!(links(&g).contains(&("teacher:1", "worksheet:20", "own")));
        assert!(g.edges.iter().all(|e| e.kind != "belong"));
    }

    #[test]
    fn worksheet_scope_of_a_lone_worksheet_has_its_owner() {
        let nodes = vec![
            node("teacher:1", "teacher", Some(1), 1),
            node("worksheet:5", "worksheet", Some(1), 2),
        ];
        let edges = vec![edge("teacher:1", "worksheet:5", "own")];
        let g = scoped(nodes, edges, Scope::Worksheet(5)).unwrap();
        assert_eq!(ids(&g), vec!["teacher:1", "worksheet:5"]);
        assert_eq!(links(&g), vec![("teacher:1", "worksheet:5", "own")]);
    }
}
