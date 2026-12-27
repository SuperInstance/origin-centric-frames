use origin_centric_frames::*;
fn main() {
    for l in [1usize, 4, 16, 64, 256] {
        println!("chain links={l:4} composed RMS error = {:.2} sigma (global anchor: 1.00)", composed_rms_error(l, 1.0));
    }
    for n in [100usize, 1000, 10000] {
        println!("n={n:6} converge-all lower bound={} leader~{} all-to-all(strawman)={}",
            convergence_message_lower_bound(n), 2*(n-1), n*(n-1));
    }
}
