//! The sums every block encoder shares: how far two sets of texels are apart, the line
//! through a set of texels, and the ends that suit it once every texel's place is fixed.
//! Only plain arithmetic and square roots, so every machine builds the same bytes.

/// Squared error per texel (summed over the four channels) at which a block is good enough.
pub const GOOD: u32 = 8;

pub type Px = [u8; 4];
pub type Vec4 = [f32; 4];

/// The summed squared difference of two sets of texels.
pub fn gap(a: &[Px], b: &[Px]) -> u32 {
    a.iter().zip(b).map(|(p, q)| (0..4).map(|c| (p[c] as i32 - q[c] as i32).pow(2) as u32).sum::<u32>()).sum()
}

pub fn dot(a: &Vec4, b: &Vec4) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

pub fn sub(a: &Vec4, b: &Vec4) -> Vec4 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

pub fn along(a: &Vec4, d: &Vec4, t: f32) -> Vec4 {
    [a[0] + d[0] * t, a[1] + d[1] * t, a[2] + d[2] * t, a[3] + d[3] * t]
}

pub fn whole(v: &Vec4) -> [i32; 4] {
    v.map(|x| (x + 0.5).clamp(0.0, 255.0) as i32)
}

/// The main axis of the texels of one side around `mid`, pointing at the brighter end.
fn axis(px: &[Vec4], side: &[u8], part: u8, mid: &Vec4) -> Vec4 {
    let mut cov: [Vec4; 4] = [[0.0; 4]; 4];
    for (p, _) in px.iter().zip(side).filter(|x| *x.1 == part) {
        let d: Vec4 = sub(p, mid);
        for (i, row) in cov.iter_mut().enumerate() {
            *row = along(row, &d, d[i]);
        }
    }
    let widest: usize = (0..4).max_by(|a, b| cov[*a][*a].total_cmp(&cov[*b][*b])).unwrap_or(0);
    let mut v: Vec4 = cov[widest];
    for _ in 0..6 {
        let n: Vec4 = [dot(&cov[0], &v), dot(&cov[1], &v), dot(&cov[2], &v), dot(&cov[3], &v)];
        let len: f32 = dot(&n, &n).sqrt();
        if len < 1e-6 {
            return [0.0; 4];
        }
        v = n.map(|x| x / len);
    }
    let up: f32 = v[0] + v[1] + v[2];
    if up < 0.0 || (up == 0.0 && v[3] < 0.0) { v.map(|x| -x) } else { v }
}

/// The two ends of the line through the texels of one side.
pub fn line(px: &[Vec4], side: &[u8], part: u8, scaled: bool) -> Option<(Vec4, Vec4)> {
    let mut mid: Vec4 = [0.0; 4];
    let mut n: f32 = 0.0;
    for (p, _) in px.iter().zip(side).filter(|x| *x.1 == part) {
        mid = along(&mid, p, 1.0);
        n += 1.0;
    }
    if n == 0.0 {
        return None;
    }
    mid = mid.map(|v| v / n);
    // A scaled endpoint pair lies on a line through black, with alpha free of it.
    let from: Vec4 = if scaled { [0.0, 0.0, 0.0, mid[3]] } else { mid };
    let d: Vec4 = axis(px, side, part, &from);
    let (mut lo, mut hi): (f32, f32) = (f32::MAX, f32::MIN);
    for (p, _) in px.iter().zip(side).filter(|x| *x.1 == part) {
        let t: f32 = dot(&sub(p, &from), &d);
        lo = lo.min(t);
        hi = hi.max(t);
    }
    Some((along(&from, &d, lo), along(&from, &d, hi)))
}

/// The ends that fit one side best once its weights are fixed.
pub fn refit(px: &[Vec4], side: &[u8], part: u8, w: &[u32], old: &(Vec4, Vec4)) -> (Vec4, Vec4) {
    let (mut aa, mut ab, mut bb): (f32, f32, f32) = (0.0, 0.0, 0.0);
    let (mut pa, mut pb): (Vec4, Vec4) = ([0.0; 4], [0.0; 4]);
    for (i, p) in px.iter().enumerate().filter(|x| side[x.0] == part) {
        let t: f32 = w[i] as f32 / 64.0;
        let s: f32 = 1.0 - t;
        aa += s * s;
        ab += s * t;
        bb += t * t;
        pa = along(&pa, p, s);
        pb = along(&pb, p, t);
    }
    let det: f32 = aa * bb - ab * ab;
    let n: f32 = aa + 2.0 * ab + bb;
    if n <= 0.0 {
        return *old;
    }
    if det < 1e-3 * n {
        let mid: Vec4 = along(&pa, &pb, 1.0).map(|v| v / n);
        return (mid, mid);
    }
    let a: Vec4 = along(&pa.map(|v| v * bb / det), &pb, -ab / det);
    let b: Vec4 = along(&pb.map(|v| v * aa / det), &pa, -ab / det);
    (a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_runs_from_the_dark_end_to_the_bright_end() {
        let px: Vec<Vec4> = [200.0, 50.0, 100.0].iter().map(|v| [*v, *v / 2.0, 10.0, 255.0]).collect();
        let (a, b): (Vec4, Vec4) = line(&px, &[0, 0, 0], 0, false).unwrap();
        assert_eq!((whole(&a), whole(&b)), ([50, 25, 10, 255], [200, 100, 10, 255]));
        assert!(line(&px, &[0, 0, 0], 1, false).is_none());
        let (a, b): (Vec4, Vec4) = line(&px[..1], &[0], 0, false).unwrap();
        assert_eq!((whole(&a), whole(&b)), ([200, 100, 10, 255], [200, 100, 10, 255]));
    }

    #[test]
    fn refitting_finds_the_ends_the_texels_were_mixed_from() {
        let (a, b): (Vec4, Vec4) = ([10.0, 20.0, 30.0, 255.0], [200.0, 90.0, 60.0, 255.0]);
        let w: [u32; 4] = [0, 20, 40, 64];
        let px: Vec<Vec4> = w.iter().map(|w| along(&a, &sub(&b, &a), *w as f32 / 64.0)).collect();
        let got: (Vec4, Vec4) = refit(&px, &[0; 4], 0, &w, &([0.0; 4], [0.0; 4]));
        assert_eq!((whole(&got.0), whole(&got.1)), (whole(&a), whole(&b)));
        let one: (Vec4, Vec4) = refit(&px[..1], &[0], 0, &w[1..2], &(a, b));
        assert_eq!(one.0, one.1, "a single weight gives one colour");
        assert_eq!(refit(&px, &[0; 4], 3, &w, &(a, b)), (a, b), "an empty side keeps its ends");
    }
}
