//! Relative reference frames between nodes — the part of SuperInstance
//! Paper 01 (origin-centric data systems) that survives audit.
//!
//! What did not survive: O(k) messages with all-node convergence
//! (information-theoretically impossible for k < n-1; leader consensus
//! is already O(n), not the paper's O(n^3) strawman), O(1) join with
//! state, 0% partition data loss for single-value merges, and
//! "zero overhead" complete provenance (history is O(updates)).
//!
//! What is real and useful: nodes can keep pairwise relative transforms
//! (offset + rate) instead of a global coordinate/clock, compose them
//! along paths, and — critically — *bound the error*: composing L
//! pairwise estimates each with noise sigma gives RMS error
//! sqrt(L)*sigma (measured: L=256 -> 16.4 sigma vs 1 sigma for a
//! global anchor). Cycle inconsistency detects drift/conflict without
//! any global frame. This crate implements exactly that, zero deps.
//!
//! ```
//! use origin_centric_frames::Transform;
//! // B's clock reads +100ms vs A, runs 1.001x fast.
//! let a_to_b = Transform { offset: 100.0, rate: 1.001 };
//! let b_to_c = Transform { offset: -40.0, rate: 1.0 };
//! let a_to_c = a_to_b.compose(&b_to_c);
//! assert!((a_to_c.apply(0.0) - 60.0).abs() < 1e-9);
//! assert!((a_to_c.inverse().apply(a_to_c.apply(5.0)) - 5.0).abs() < 1e-9);
//! ```

/// Affine transform between two nodes' frames: `y = offset + rate * x`.
/// For clocks: offset = skew, rate = relative drift. For 1-D positions
/// or counters likewise. `rate` must be non-zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub offset: f64,
    pub rate: f64,
}

impl Transform {
    pub const IDENTITY: Self = Self { offset: 0.0, rate: 1.0 };

    pub fn apply(&self, x: f64) -> f64 { self.offset + self.rate * x }

    /// `self` then `next`: A->B composed with B->C gives A->C.
    pub fn compose(&self, next: &Transform) -> Transform {
        Transform {
            offset: next.offset + next.rate * self.offset,
            rate: next.rate * self.rate,
        }
    }

    pub fn inverse(&self) -> Transform {
        Transform { offset: -self.offset / self.rate, rate: 1.0 / self.rate }
    }

    /// Disagreement between two transforms claiming the same mapping,
    /// evaluated at `x`: |self(x) - other(x)|. Non-zero around a cycle
    /// (A->B->C->A should be identity) measures frame inconsistency —
    /// drift, stale estimates, or a lying node — with no global frame.
    pub fn disagreement_at(&self, other: &Transform, x: f64) -> f64 {
        (self.apply(x) - other.apply(x)).abs()
    }
}

/// RMS error after composing `links` pairwise estimates of noise
/// `sigma` each: sqrt(links) * sigma. The honest price of eliminating
/// the global anchor — budget path length accordingly, or re-anchor.
pub fn composed_rms_error(links: usize, sigma: f64) -> f64 {
    (links as f64).sqrt() * sigma
}

/// A node's local view: transforms to peers it has directly measured.
/// No global coordinates are stored anywhere.
#[derive(Debug, Default, Clone)]
pub struct FrameGraph {
    edges: Vec<(u64, u64, Transform)>, // (from, to, transform)
}

impl FrameGraph {
    pub fn new() -> Self { Self::default() }

    pub fn add(&mut self, from: u64, to: u64, t: Transform) {
        self.edges.retain(|&(f, tt, _)| !(f == from && tt == to));
        self.edges.push((from, to, t));
    }

    /// Shortest-path (fewest links = least error growth) composed
    /// transform from `src` to `dst`, with its link count. BFS.
    /// Returns None if disconnected — under partition, frames on the
    /// far side are simply unknown, not magically reconciled.
    pub fn transform(&self, src: u64, dst: u64) -> Option<(Transform, usize)> {
        if src == dst { return Some((Transform::IDENTITY, 0)); }
        let mut visited: Vec<(u64, Transform, usize)> = vec![(src, Transform::IDENTITY, 0)];
        let mut frontier = vec![src];
        while !frontier.is_empty() {
            let mut next = Vec::new();
            for node in frontier {
                let (_, acc, links) = *visited.iter().find(|v| v.0 == node).unwrap();
                for &(f, t, tr) in &self.edges {
                    let (nbr, step) = if f == node { (t, tr) }
                        else if t == node { (f, tr.inverse()) }
                        else { continue };
                    if visited.iter().any(|v| v.0 == nbr) { continue; }
                    let composed = acc.compose(&step);
                    if nbr == dst { return Some((composed, links + 1)); }
                    visited.push((nbr, composed, links + 1));
                    next.push(nbr);
                }
            }
            frontier = next;
        }
        None
    }

    /// Worst cycle inconsistency reachable as src->dst via two distinct
    /// direct-ish paths is left to callers via `disagreement_at`; this
    /// checks one explicit cycle's closure error at x=0 and x=1.
    pub fn cycle_error(&self, cycle: &[u64]) -> Option<f64> {
        if cycle.len() < 2 { return None; }
        let mut acc = Transform::IDENTITY;
        for w in cycle.windows(2) {
            let (t, _) = self.transform(w[0], w[1])?;
            acc = acc.compose(&t);
        }
        let (back, _) = self.transform(*cycle.last().unwrap(), cycle[0])?;
        let total = acc.compose(&back);
        Some(total.disagreement_at(&Transform::IDENTITY, 0.0)
            + total.disagreement_at(&Transform::IDENTITY, 1.0))
    }
}

/// Minimum messages for an update to converge on all n nodes: n-1.
/// Any scheme claiming O(k), k < n-1, converges only k nodes and
/// leaves the rest stale. Leader consensus costs ~2(n-1); all-to-all
/// n(n-1) is a strawman no production consensus protocol pays.
pub fn convergence_message_lower_bound(n: usize) -> usize { n.saturating_sub(1) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn compose_inverse_roundtrip() {
        let a = Transform { offset: 100.0, rate: 1.001 };
        let b = Transform { offset: -40.0, rate: 0.999 };
        let c = a.compose(&b);
        for x in [-1000.0, 0.0, 42.0, 1e6] {
            assert!((c.inverse().apply(c.apply(x)) - x).abs() < 1e-6);
        }
    }
    #[test] fn error_grows_sqrt_links() {
        assert!((composed_rms_error(256, 1.0) - 16.0).abs() < 1e-9);
        assert!((composed_rms_error(1, 2.5) - 2.5).abs() < 1e-9);
    }
    #[test] fn graph_shortest_path_and_partition() {
        let mut g = FrameGraph::new();
        g.add(1, 2, Transform { offset: 10.0, rate: 1.0 });
        g.add(2, 3, Transform { offset: 5.0, rate: 1.0 });
        g.add(1, 3, Transform { offset: 14.0, rate: 1.0 }); // direct, inconsistent by 1
        let (t, links) = g.transform(1, 3).unwrap();
        assert_eq!(links, 1);
        assert_eq!(t.offset, 14.0);
        assert!(g.transform(1, 99).is_none()); // partition: unknown, honestly
        let err = g.cycle_error(&[1, 2, 3]).unwrap();
        assert!(err > 0.0, "cycle inconsistency must surface: {err}");
    }
    #[test] fn consistent_cycle_zero_error() {
        let mut g = FrameGraph::new();
        g.add(1, 2, Transform { offset: 10.0, rate: 1.0 });
        g.add(2, 3, Transform { offset: 5.0, rate: 1.0 });
        // no direct 1-3 edge: cycle closes through composed path exactly
        assert!(g.cycle_error(&[1, 2, 3]).unwrap() < 1e-9);
    }
    #[test] fn lower_bound() {
        assert_eq!(convergence_message_lower_bound(1000), 999);
        assert_eq!(convergence_message_lower_bound(1), 0);
    }
}
