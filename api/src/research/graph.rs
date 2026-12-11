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
/// resources those worksheets use, the 課堂活動 planned from them, and who saved or put a
/// sticker on the worksheet itself.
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
    Some((ids, kept))
}

