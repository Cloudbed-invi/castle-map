//! The four zigzag border lines and how dragging edits them.

use crate::grid::{cell_number, cells, LAST};
use std::collections::BTreeMap;

/// A lattice corner. Values are always a whole number plus a half.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub u: f64,
    pub v: f64,
}

const fn n(u: f64, v: f64) -> Node {
    Node { u, v }
}

pub const MIN: f64 = -0.5;
pub const MAX: f64 = 13.5;

/// Lines in the order north, south, east, west.
pub type Lines = [Vec<Node>; 4];
pub const KEYS: [&str; 4] = ["n", "s", "e", "w"];

pub fn default_lines() -> Lines {
    [
        vec![n(3.5, 3.5), n(2.5, 3.5), n(2.5, 2.5), n(1.5, 2.5), n(1.5, 1.5), n(0.5, 1.5), n(0.5, 0.5), n(-0.5, 0.5)],
        vec![
            n(9.5, 9.5),
            n(10.5, 9.5),
            n(10.5, 10.5),
            n(11.5, 10.5),
            n(11.5, 11.5),
            n(12.5, 11.5),
            n(12.5, 12.5),
            n(13.5, 12.5),
        ],
        vec![
            n(9.5, 3.5),
            n(9.5, 2.5),
            n(10.5, 2.5),
            n(10.5, 1.5),
            n(11.5, 1.5),
            n(11.5, 0.5),
            n(12.5, 0.5),
            n(12.5, -0.5),
        ],
        vec![
            n(3.5, 9.5),
            n(3.5, 10.5),
            n(2.5, 10.5),
            n(2.5, 11.5),
            n(1.5, 11.5),
            n(1.5, 12.5),
            n(0.5, 12.5),
            n(0.5, 13.5),
        ],
    ]
}

/// The cells on each side of the map, in the order top left, top right, bottom
/// right, bottom left. A side is what can be reached from the middle of its edge
/// without crossing a border line. If a line was dragged away so that sides run
/// into each other, every cell belongs to the edge it is closest to.
pub fn sides(lines: &Lines) -> [Vec<u16>; 4] {
    let mut walls: Vec<(Node, Node)> = Vec::new();
    for line in lines {
        walls.extend(line.windows(2).map(|p| (p[0], p[1])));
    }
    // A wall between two neighbours lies halfway, along the other axis.
    let blocked = |a: (i32, i32), b: (i32, i32)| {
        let (mid_u, mid_v) = ((a.0 + b.0) as f64 / 2.0, (a.1 + b.1) as f64 / 2.0);
        walls.iter().any(|(p, q)| {
            if a.0 == b.0 {
                p.v == q.v && p.v == mid_v && (p.u.min(q.u)..p.u.max(q.u)).contains(&mid_u)
            } else {
                p.u == q.u && p.u == mid_u && (p.v.min(q.v)..p.v.max(q.v)).contains(&mid_v)
            }
        })
    };
    let starts = [(0, 6), (6, 0), (13, 6), (6, 13)];
    let mut owner: BTreeMap<(i32, i32), usize> = BTreeMap::new();
    let mut leaked = false;
    for (side, start) in starts.into_iter().enumerate() {
        leaked |= owner.contains_key(&start);
        let mut open = vec![start];
        while let Some(at) = open.pop() {
            if owner.contains_key(&at) {
                continue;
            }
            owner.insert(at, side);
            for next in [(at.0 - 1, at.1), (at.0 + 1, at.1), (at.0, at.1 - 1), (at.0, at.1 + 1)] {
                let on_map = (0..=LAST).contains(&next.0) && (0..=LAST).contains(&next.1);
                if on_map && cell_number(next.0, next.1).is_some() && !blocked(at, next) {
                    open.push(next);
                }
            }
        }
    }
    let mut found: [Vec<u16>; 4] = Default::default();
    for (n, u, v) in cells() {
        let edges = [u, v, LAST - u, LAST - v];
        let nearest = (0..4).min_by_key(|&i| edges[i]).unwrap_or(0);
        let side = if leaked { nearest } else { owner.get(&(u, v)).copied().unwrap_or(nearest) };
        found[side].push(n);
    }
    found
}

/// Nearest lattice corner to a fractional position, kept on the map.
pub fn snap(u: f64, v: f64) -> Node {
    n((u.floor() + 0.5).clamp(MIN, MAX), (v.floor() + 0.5).clamp(MIN, MAX))
}

/// Move the last node to `to`, growing or shortening the line as needed.
fn drag_tail(points: &mut Vec<Node>, to: Node) {
    let Some(&tail) = points.last() else { return };
    if to == tail {
        return;
    }
    // Dragging back over the line trims it.
    if let Some(i) = points.iter().position(|p| *p == to) {
        points.truncate(i + 1);
        return;
    }
    let along_v = points.len() < 2 || points[points.len() - 2].u == tail.u;
    if to.u != tail.u && to.v != tail.v {
        points.push(if along_v { n(to.u, tail.v) } else { n(tail.u, to.v) });
        points.push(to);
    } else if (along_v && to.u == tail.u) || (!along_v && to.v == tail.v) {
        *points.last_mut().unwrap() = to;
    } else {
        points.push(to);
    }
}

pub fn drag_end(points: &mut Vec<Node>, start: bool, to: Node) {
    if start {
        points.reverse();
    }
    drag_tail(points, to);
    if start {
        points.reverse();
    }
}

/// Slide segment `i` sideways. `moves_u` says which axis it slides along.
pub fn drag_segment(points: &mut [Node], i: usize, moves_u: bool, to: Node) {
    if i + 1 >= points.len() {
        return;
    }
    for p in &mut points[i..=i + 1] {
        if moves_u {
            p.u = to.u;
        } else {
            p.v = to.v;
        }
    }
}

/// Drop repeated nodes and nodes in the middle of a straight run. Without this
/// a later drag could tear the line into a diagonal.
pub fn simplify(points: &mut Vec<Node>) {
    let mut out: Vec<Node> = Vec::with_capacity(points.len());
    for &p in points.iter() {
        if out.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = out[..] {
            if (a.u == b.u && b.u == p.u) || (a.v == b.v && b.v == p.v) {
                out.pop();
                if out.last() == Some(&p) {
                    continue;
                }
            }
        }
        out.push(p);
    }
    *points = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn right_angled(points: &[Node]) -> bool {
        points.windows(2).all(|w| (w[0].u == w[1].u) != (w[0].v == w[1].v))
    }

    #[test]
    fn defaults_are_already_simple() {
        for line in default_lines() {
            let mut copy = line.clone();
            simplify(&mut copy);
            assert_eq!(copy, line);
            assert!(right_angled(&line));
        }
    }

    #[test]
    fn snap_stays_on_the_map() {
        assert_eq!(snap(3.2, 7.9), n(3.5, 7.5));
        assert_eq!(snap(-40.0, 99.0), n(MIN, MAX));
    }

    #[test]
    fn ends_grow_and_trim() {
        for start in [false, true] {
            let mut line = default_lines()[0].clone();
            let original = line.clone();
            let keep = if start { line[line.len() - 1] } else { line[0] };
            drag_end(&mut line, start, n(6.5, 1.5));
            assert!(right_angled(&line));
            assert!(line.contains(&n(6.5, 1.5)) && line.contains(&keep));
            // Dragging back onto an original node removes the extra part.
            drag_end(&mut line, start, original[3]);
            assert!(line.len() <= original.len());
        }
    }

    #[test]
    fn sides_follow_the_borders() {
        let found = sides(&default_lines());
        assert_eq!(found.iter().map(Vec::len).sum::<usize>(), 160);
        assert!(found.iter().all(|s| s.len() == 40), "{:?}", found.iter().map(Vec::len).collect::<Vec<_>>());
        assert!(found[1].contains(&115) && found[2].contains(&127) && found[0].contains(&154));
        // Without borders the sides would run together.
        let open = sides(&Default::default());
        assert_eq!(open.iter().map(Vec::len).sum::<usize>(), 160);
        assert!(open.iter().all(|s| s.len() > 30));
    }

    #[test]
    fn random_drags_never_break_the_line() {
        let mut seed = 7u32;
        let mut rnd = |max: u32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 16) % max
        };
        for _ in 0..500 {
            let mut line = default_lines()[rnd(4) as usize].clone();
            for _ in 0..30 {
                let to = snap(rnd(18) as f64 - 2.0, rnd(18) as f64 - 2.0);
                if rnd(2) == 0 || line.len() < 2 {
                    drag_end(&mut line, rnd(2) == 0, to);
                } else {
                    let i = rnd(line.len() as u32 - 1) as usize;
                    let moves_u = line[i].u == line[i + 1].u;
                    drag_segment(&mut line, i, moves_u, to);
                }
                simplify(&mut line);
                assert!(!line.is_empty());
                assert!(right_angled(&line), "{line:?}");
                assert!(line.iter().all(|p| (MIN..=MAX).contains(&p.u) && (MIN..=MAX).contains(&p.v)));
            }
        }
    }
}
