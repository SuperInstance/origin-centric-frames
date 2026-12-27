# origin-centric-frames

Relative reference frames between nodes: pairwise affine transforms
(offset + rate), path composition, cycle-consistency checks, and honest
error bounds. Zero dependencies, MIT.

Born from a 2026-12-27 audit of SuperInstance Paper 01 (origin-centric data
systems). The paper's headline claims do not survive: O(k) messages cannot
converge n>k+1 nodes (lower bound n-1; leader consensus is O(n), not the
paper's O(n^3) baseline), partition merges of concurrent single-value
writes discard one value, and complete provenance history is O(updates),
not zero-overhead. What survives is the relative-frame primitive itself —
with its price stated: composing L pairwise estimates of noise sigma gives
sqrt(L)*sigma RMS error (measured L=256 -> 16.4 sigma).

```rust
use origin_centric_frames::{FrameGraph, Transform};
let mut g = FrameGraph::new();
g.add(1, 2, Transform { offset: 100.0, rate: 1.001 }); // B vs A clock
let (t, links) = g.transform(1, 2).unwrap();
```

Full audit: SuperInstance/synergy-brainstorming
`NOTES/2026-12-27-papers-audit-p01-p06.md`.
