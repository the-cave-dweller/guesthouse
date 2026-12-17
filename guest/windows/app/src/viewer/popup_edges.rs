//! Discover the visible rectangle of each popup in its own source pixels.
//! This runs before packing, so the same edges drive the thumbnail and hit testing.
const MAX_INSET: usize = 128;
const SCANS: usize = 9;
const QUORUM: usize = 6;

pub fn lum(px: u32) -> i32 {
    let px = px as i32;
    ((px >> 16) & 255) * 3 / 10 + ((px >> 8) & 255) * 6 / 10 + (px & 255) / 10
}

// The overlay is painted RGB(40,40,48). A black shadow preserves its blue
// tint, even when its brightness is almost identical to a dark menu.
fn overlay(px: u32) -> bool {
    let r = ((px >> 16) & 255) as i32;
    let g = ((px >> 8) & 255) as i32;
    let b = (px & 255) as i32;
    (16..=55).contains(&r) && (r - g).abs() <= 2 && (4..=12).contains(&(b - r))
}

pub fn edge_margin(line: &[u32]) -> i32 {
    if line.len() < 4 {
        return -1;
    }
    // Fractional scaling can mix the first pixel with whatever lies
    // behind the popup. Count it, but use the next two for the tint.
    let start = usize::from(!overlay(line[0]) && overlay(line[1]) && overlay(line[2]));
    let outer = line[start];
    let first = lum(outer);
    if first > 90 {
        return 0;
    }
    let tinted = overlay(outer);
    for i in start + 1..(line.len() / 2).min(MAX_INSET + 1) {
        let step = |px| (lum(px) - first).abs() > 12 || (tinted && !overlay(px));
        if step(line[i]) && step(line[i + 1]) {
            // PrintWindow puts transparent margins on black. A line
            // starting on menu paint can still cross a highlighted row
            // or text. Neither transition is an inset.
            return if !tinted && first > 18 { 0 } else { i as i32 };
        }
    }
    -1
}

// The middle line alone may cross an icon or a highlighted row. Require
// agreement across the central half of the edge, away from rounded corners.
fn measure(length: usize, across: usize, pixel: impl Fn(usize, usize) -> u32) -> i32 {
    let mut line = [0; 2 * (MAX_INSET + 1)];
    let line = &mut line[..length.min(2 * (MAX_INSET + 1))];
    let mut votes = [-1; SCANS];
    for (i, vote) in votes.iter_mut().enumerate() {
        let at = across / 4 + (across / 2) * i / (SCANS - 1);
        for (distance, value) in line.iter_mut().enumerate() {
            *value = pixel(distance, at);
        }
        *vote = edge_margin(line);
    }
    votes.sort_unstable();
    let median = votes[SCANS / 2];
    // A single pixel may be the menu outline. Keep it visible.
    if median == 1 {
        return 0;
    }
    if votes.iter().filter(|&&n| n >= 0 && (n - median).abs() <= 1).count() >= QUORUM { median } else { -1 }
}

pub fn margins_of(px: &[u32], w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (w, h) = (w as usize, h as usize);
    if !(8..=4096).contains(&w) || !(8..=4096).contains(&h) || px.len() != w * h {
        return (-1, -1, -1, -1);
    }
    let mut l = measure(w, h, |i, y| px[y * w + i]);
    let mut r = measure(w, h, |i, y| px[y * w + w - 1 - i]);
    let t = measure(h, w, |i, x| px[i * w + x]);
    let b = measure(h, w, |i, x| px[(h - 1 - i) * w + x]);
    // On a single-row menu the bottom shadow and rounded corners can
    // occupy most of the lower half. Repeat the lateral vote within the
    // measured vertical span. Accept only a consistent pair of sides.
    if (l < 0 || r < 0) && (t > 0 || b > 0) {
        let top = t.max(0) as usize;
        let body = h.saturating_sub(top + b.max(0) as usize);
        if body >= 8 {
            let left = measure(w, body, |i, y| px[(top + y) * w + i]);
            let right = measure(w, body, |i, y| px[(top + y) * w + w - 1 - i]);
            if left > 0 && right > 0 && left.abs_diff(right) <= 2 {
                (l, r) = (left, right);
            }
        }
    }
    // A flyout can be flush at the top (or bottom). A flat edge says
    // nothing about the other three. Preserve that edge in full.
    if [l, t, r, b].iter().filter(|&&n| n > 0).count() >= 3 {
        (l.max(0), t.max(0), r.max(0), b.max(0))
    } else {
        (l, t, r, b)
    }
}

// Estimate the radius at the boundary of a measured menu. At the
// 45-degree diagonal the first visible pixel is r * (1 - 1/sqrt(2))
// from the corner. Require agreement at three independent corners.
pub fn menu_radius(px: &[u32], w: i32, h: i32, insets: (i32, i32, i32, i32)) -> i32 {
    let (l, t, r, b) = insets;
    if !(8..=4096).contains(&w)
        || !(8..=4096).contains(&h)
        || px.len() != (w * h) as usize
        || [l, t, r, b].iter().any(|&v| !(0..=128).contains(&v))
    {
        return 0;
    }
    let side = (w - l - r).min(h - t - b);
    if side < 10 {
        return 0;
    }
    // PrintWindow provides black instead of the tinted overlay.
    let shadow = |px| overlay(px) || px & 0x00f8_f8f8 == 0;
    let mut cuts = [0i32; 4];
    for (n, cut) in cuts.iter_mut().enumerate() {
        let at = |d| {
            let x = if n & 1 == 0 { l + d } else { w - r - 1 - d };
            let y = if n & 2 == 0 { t + d } else { h - b - 1 - d };
            px[(y * w + x) as usize]
        };
        if !shadow(at(0)) {
            continue;
        }
        for d in 1..(side / 2 - 1).min(20) {
            if !shadow(at(d)) && !shadow(at(d + 1)) {
                *cut = d;
                break;
            }
        }
    }
    cuts.sort_unstable();
    let cut = cuts[2];
    if cut < 2 || cuts.iter().filter(|&&n| n > 0 && n.abs_diff(cut) <= 1).count() < 3 {
        return 0;
    }
    ((cut as f32 / (1. - std::f32::consts::FRAC_1_SQRT_2)).round() as i32).min(64).min((side - 1) / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(w: usize, h: usize, [l, t, r, b]: [usize; 4], bg: u32, body: u32) -> Vec<u32> {
        let mut px = vec![bg; w * h];
        for row in px.chunks_exact_mut(w).take(h - b).skip(t) {
            row[l..w - r].fill(body);
        }
        px
    }

    #[test]
    fn short_menu_excludes_its_shadow_before_voting_on_sides() {
        for factor in [1, 2, 3] {
            let (w, h, r) = (383 * factor, 76 * factor, 16 * factor);
            let pad = 12 * factor;
            let body = 48 * factor;
            let mut image = menu(w, h, [pad, 0, pad, h - body], 0x282830, 0x1f1f1f);
            for x in 0..r {
                for y in 0..r {
                    if (r - x) * (r - x) + (r - y) * (r - y) > r * r {
                        for i in [pad + x, w - 1 - pad - x] {
                            for j in [y, body - 1 - y] {
                                image[j * w + i] = 0x25252c;
                            }
                        }
                    }
                }
            }
            let edges = margins_of(&image, w as i32, h as i32);
            assert_eq!(edges, (pad as i32, 0, pad as i32, (h - body) as i32));
            assert!(menu_radius(&image, w as i32, h as i32, edges).abs_diff(r as i32) <= 3);
        }
        assert_eq!(menu_radius(&[], 10, 10, (0, 0, 0, 0)), 0);
        assert_eq!(menu_radius(&[0x282830; 100], 10, 10, (0, 0, 0, 0)), 0);
    }

    #[test]
    fn printed_flyout_preserves_the_first_row_and_tightly_rounded_corners() {
        for scale in [1, 2, 3] {
            let (w, h) = (298 * scale, 108 * scale);
            let (pad, body, r) = (12 * scale, 80 * scale, 16 * scale);
            for y in [8, 23, 40] {
                let mut px = menu(w, h, [pad, 0, pad, h - body], 0, 0x1f1f1f);
                for row in px.chunks_exact_mut(w).skip(y * scale).take(8 * scale) {
                    row[20 * scale..w - 20 * scale].fill(0x3a3a3a);
                }
                for i in 0..r {
                    for j in 0..r {
                        if (r - i).pow(2) + (r - j).pow(2) > r * r {
                            for x in [pad + i, w - 1 - pad - i] {
                                px[j * w + x] = 0;
                                px[(body - 1 - j) * w + x] = 0;
                            }
                        }
                    }
                }
                let edges = margins_of(&px, w as i32, h as i32);
                assert_eq!(edges, (pad as i32, 0, pad as i32, (h - body) as i32));
                assert!(menu_radius(&px, w as i32, h as i32, edges).abs_diff(r as i32) <= 3);
            }
        }
    }

    #[test]
    fn dark_flyouts_on_either_side_with_one_flush_edge() {
        for (l, t, r, b) in [(18, 0, 18, 42), (12, 28, 12, 0), (27, 0, 25, 63)] {
            let mut px = menu(400, 300, [l, t, r, b], 0x2c2c33, 0x242424);
            for x in 120..280 {
                px[299 * 400 + x] = 0x433c43;
            }
            // A separator, a bright glyph and a selection through the centre.
            px[150 * 400..151 * 400].fill(0xffffff);
            px[200] = 0xffffff;
            px[120 * 400 + l..121 * 400 - r].fill(0x414141);
            assert_eq!(margins_of(&px, 400, 300), (l as i32, t as i32, r as i32, b as i32));
        }
    }

    #[test]
    fn no_inference_from_an_icon_or_a_missing_picture() {
        let mut px = vec![0x242424; 80 * 80];
        px[40 * 80 + 6..40 * 80 + 20].fill(0xffffff);
        assert_eq!(margins_of(&px, 80, 80), (-1, -1, -1, -1));
        assert_eq!(margins_of(&[], 80, 80), (-1, -1, -1, -1));
        assert_eq!(margins_of(&[0xffffff; 64], 8, 8), (0, 0, 0, 0));
    }

    #[test]
    fn successive_popups_have_independent_geometry() {
        for n in 2..18 {
            let px = menu(140, 160, [n, 4, 7, n * 2], 0x101010, 0xf0f0f0);
            assert_eq!(margins_of(&px, 140, 160), (n as i32, 4, 7, 2 * n as i32));
        }
    }
}
