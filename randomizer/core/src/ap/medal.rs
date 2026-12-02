//! The shape of another player's item: a gold ring around the six pieces of the Archipelago logo.
//!
//! The pieces are raised enamel with open gaps between them. The mesh takes the place of the Fire
//! Medallion's in the model's own buffers, at each of its detail levels, so it uses no more
//! vertices or triangles than they have and stays inside the medallion's bounds.
//!
//! Colours come from a sheet of 3 by 3 cells ([`sheet_colour`]): one per piece, then gold. Each
//! cell runs from the colour of an edge to the colour of a raised middle.

/// The logo's circles, from back to front on its 512 wide picture, and their colours. A circle
/// cuts every one behind it, [`HALO`] around its centre. The colours are the logo's, stronger: it
/// is pastel, and looked washed out in the game.
pub const LOGO: [((f64, f64), [u8; 3]); 6] = [
    ((255.5, 102.0), [214, 54, 76]),
    ((110.0, 183.0), [246, 206, 40]),
    ((400.5, 183.0), [52, 176, 70]),
    ((111.0, 325.0), [62, 84, 214]),
    ((400.0, 325.0), [186, 82, 200]),
    ((255.5, 410.0), [238, 122, 40]),
];
pub const RADIUS: f64 = 100.0;
pub const HALO: f64 = 125.0;
pub const GOLD: [u8; 3] = [228, 176, 70];
/// The sheet's cells per row, and the cell of the ring's gold. The rest of its row is gold too.
pub const CELLS: usize = 3;
pub const GOLD_CELL: usize = 6;

const CENTRE: f64 = 256.0;
/// Metres per unit of the picture: the pieces' outer edges reach just into the ring.
const SCALE: f64 = 0.1505 / 262.0;
/// How far the point that sees a whole piece lies from its circle's centre, away from its cuts.
const AWAY: f64 = 28.0;
/// Half the thickness of a piece: in its middle, at the end of its slope, and at its edge.
const MIDDLE: f64 = 0.0178;
const FACE: f64 = 0.0165;
const EDGE: f64 = 0.0095;
/// The width of the slope around a piece.
const SLOPE: f64 = 0.0052;
const RING: f64 = 0.1625;
const RING_WIDE: f64 = 0.0175;
const RING_DEEP: f64 = 0.0225;

/// Where the raised middle, the slope's top and the edge lie in a colour's cell.
const LIGHT: f64 = 1.0;
const MAIN: f64 = 0.6;
const DARK: f64 = 0.0;

type P2 = [f64; 2];

#[derive(Clone, Copy, Debug)]
pub struct Vert {
    pub p: [f64; 3],
    pub n: [f64; 3],
    pub uv: P2,
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub verts: Vec<Vert>,
    pub tris: Vec<[usize; 3]>,
}

fn at(c: (f64, f64)) -> P2 {
    [(c.0 - CENTRE) * SCALE, (CENTRE - c.1) * SCALE]
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn unit(a: P2) -> P2 {
    let l: f64 = dot(a, a).sqrt().max(1e-12);
    [a[0] / l, a[1] / l]
}

fn unit3(a: [f64; 3]) -> [f64; 3] {
    let l: f64 = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-12);
    a.map(|x| x / l)
}

/// Where the ray from `o` along the unit vector `u` crosses a circle: the near and far distances.
fn cross(o: P2, u: P2, c: P2, r: f64) -> Option<(f64, f64)> {
    let m: P2 = sub(o, c);
    let (b, k): (f64, f64) = (dot(m, u), dot(m, m) - r * r);
    let q: f64 = b * b - k;
    (q >= 0.0).then(|| (-b - q.sqrt(), -b + q.sqrt()))
}

/// A piece of the logo: its circle's centre, the centres of the circles that cut it, and a point
/// that sees its whole outline.
struct Piece {
    c: P2,
    cuts: Vec<P2>,
    eye: P2,
}

impl Piece {
    fn new(i: usize) -> Piece {
        let c: P2 = at(LOGO[i].0);
        let near = |o: &P2| {
            let d: P2 = sub(*o, c);
            dot(d, d).sqrt() < (RADIUS + HALO) * SCALE
        };
        let cuts: Vec<P2> = LOGO[i + 1..].iter().map(|x| at(x.0)).filter(near).collect();
        let mut away: P2 = [0.0, 0.0];
        for o in &cuts {
            let u: P2 = unit(sub(c, *o));
            away = [away[0] + u[0], away[1] + u[1]];
        }
        let away: P2 = if cuts.is_empty() { [0.0, 0.0] } else { unit(away) };
        Piece { c, cuts, eye: [c[0] + away[0] * AWAY * SCALE, c[1] + away[1] * AWAY * SCALE] }
    }

    /// The outline's point in the direction `a` from the eye.
    fn edge(&self, a: f64) -> P2 {
        let u: P2 = [a.cos(), a.sin()];
        let mut t: f64 = cross(self.eye, u, self.c, RADIUS * SCALE).map_or(0.0, |x| x.1);
        for o in &self.cuts {
            if let Some((near, _)) = cross(self.eye, u, *o, HALO * SCALE).filter(|x| x.0 > 0.0) {
                t = t.min(near);
            }
        }
        [self.eye[0] + u[0] * t, self.eye[1] + u[1] * t]
    }

    /// The directions of the outline's corners, where a cut meets the circle.
    fn corners(&self) -> Vec<f64> {
        let (r, h): (f64, f64) = (RADIUS * SCALE, HALO * SCALE);
        let mut out: Vec<f64> = Vec::new();
        for o in &self.cuts {
            let d: P2 = sub(*o, self.c);
            let l: f64 = dot(d, d).sqrt();
            let a: f64 = (l * l + r * r - h * h) / (2.0 * l);
            let b: f64 = (r * r - a * a).max(0.0).sqrt();
            let u: P2 = unit(d);
            for s in [b, -b] {
                let p: P2 = [self.c[0] + u[0] * a - u[1] * s, self.c[1] + u[1] * a + u[0] * s];
                let e: P2 = sub(p, self.eye);
                out.push(e[1].atan2(e[0]));
            }
        }
        out.sort_by(f64::total_cmp);
        out
    }

    /// `n` points around the outline, counter clockwise, its corners among them.
    fn outline(&self, n: usize) -> Vec<P2> {
        const STEPS: usize = 256;
        let mut marks: Vec<f64> = self.corners();
        if marks.is_empty() {
            marks.push(0.0);
        }
        let first: f64 = marks[0];
        marks.push(first + std::f64::consts::TAU);
        let arcs: Vec<Vec<P2>> = marks.windows(2).map(|w| (0..=STEPS).map(|k| self.edge(w[0] + (w[1] - w[0]) * k as f64 / STEPS as f64)).collect()).collect();
        let long = |a: &[P2]| -> f64 {
            a.windows(2)
                .map(|w| {
                    let d: P2 = sub(w[1], w[0]);
                    dot(d, d).sqrt()
                })
                .sum()
        };
        let lens: Vec<f64> = arcs.iter().map(|a| long(a)).collect();
        // One point per arc for its corner, and the others where the steps are longest.
        let mut counts: Vec<usize> = vec![1; arcs.len()];
        for _ in arcs.len()..n {
            let k: usize = (0..arcs.len()).max_by(|a, b| (lens[*a] / counts[*a] as f64).total_cmp(&(lens[*b] / counts[*b] as f64))).unwrap_or(0);
            counts[k] += 1;
        }
        let mut out: Vec<P2> = Vec::new();
        for ((a, len), k) in arcs.iter().zip(&lens).zip(&counts) {
            let (mut gone, mut s): (f64, usize) = (0.0, 0);
            for i in 0..*k {
                let want: f64 = len * i as f64 / *k as f64;
                while s + 1 < STEPS {
                    let d: P2 = sub(a[s + 1], a[s]);
                    let l: f64 = dot(d, d).sqrt();
                    if gone + l > want {
                        break;
                    }
                    gone += l;
                    s += 1;
                }
                out.push(a[s]);
            }
        }
        out
    }
}

/// The outward direction at each point of a counter clockwise outline, longer at a corner so that
/// a step along it moves both sides by the same width.
fn outward(o: &[P2]) -> Vec<P2> {
    let n: usize = o.len();
    let side = |a: P2, b: P2| {
        let e: P2 = unit(sub(b, a));
        [e[1], -e[0]]
    };
    (0..n)
        .map(|i| {
            let (a, b): (P2, P2) = (side(o[(i + n - 1) % n], o[i]), side(o[i], o[(i + 1) % n]));
            let m: P2 = unit([a[0] + b[0], a[1] + b[1]]);
            let k: f64 = (1.0 / dot(m, a).max(0.1)).min(1.8);
            [m[0] * k, m[1] * k]
        })
        .collect()
}

fn uv(cell: usize, t: f64) -> P2 {
    let (x, y): (f64, f64) = ((cell % CELLS) as f64, (cell / CELLS) as f64);
    [(x + 0.5) / CELLS as f64, (y + 0.2 + 0.6 * t) / CELLS as f64]
}

impl Mesh {
    fn add(&mut self, p: [f64; 3], n: [f64; 3], uv: P2) -> usize {
        self.verts.push(Vert { p, n: unit3(n), uv });
        self.verts.len() - 1
    }

    /// A loop of vertices: at `pts` moved outwards by `grow`, at height `z`, facing `lean` up.
    #[allow(clippy::too_many_arguments)]
    fn round(&mut self, pts: &[P2], out: &[P2], grow: f64, z: f64, side: f64, lean: f64, uv: P2) -> Vec<usize> {
        pts.iter()
            .zip(out)
            .map(|(p, o)| {
                let u: P2 = unit(*o);
                self.add([p[0] + o[0] * grow, p[1] + o[1] * grow, z], [u[0] * side, u[1] * side, lean], uv)
            })
            .collect()
    }

    /// The band between two loops, `a` the one further up on an upward face.
    fn band(&mut self, a: &[usize], b: &[usize]) {
        let n: usize = a.len();
        for i in 0..n {
            let j: usize = (i + 1) % n;
            self.tris.push([a[i], b[i], b[j]]);
            self.tris.push([a[i], b[j], a[j]]);
        }
    }

    fn fan(&mut self, mid: usize, a: &[usize], up: bool) {
        let n: usize = a.len();
        for i in 0..n {
            let j: usize = (i + 1) % n;
            self.tris.push(if up { [mid, a[i], a[j]] } else { [mid, a[j], a[i]] });
        }
    }

    /// A piece with a slope around both faces: 4n + 2 vertices and 8n triangles.
    fn piece(&mut self, i: usize, n: usize) {
        let p: Piece = Piece::new(i);
        let pts: Vec<P2> = p.outline(n);
        let out: Vec<P2> = outward(&pts);
        let (light, main, dark): (P2, P2, P2) = (uv(i, LIGHT), uv(i, MAIN), uv(i, DARK));
        let top: usize = self.add([p.eye[0], p.eye[1], MIDDLE], [0.0, 0.0, 1.0], light);
        let a: Vec<usize> = self.round(&pts, &out, -SLOPE, FACE, 0.3, 1.0, main);
        let b: Vec<usize> = self.round(&pts, &out, 0.0, EDGE, 1.0, 0.45, dark);
        let c: Vec<usize> = self.round(&pts, &out, 0.0, -EDGE, 1.0, -0.45, dark);
        let e: Vec<usize> = self.round(&pts, &out, -SLOPE, -FACE, 0.3, -1.0, main);
        let low: usize = self.add([p.eye[0], p.eye[1], -MIDDLE], [0.0, 0.0, -1.0], light);
        self.fan(top, &a, true);
        self.band(&a, &b);
        self.band(&b, &c);
        self.band(&c, &e);
        self.fan(low, &e, false);
    }

    /// A piece seen from afar: 2n + 2 vertices and 4n triangles.
    fn far_piece(&mut self, i: usize, n: usize) {
        let p: Piece = Piece::new(i);
        let pts: Vec<P2> = p.outline(n);
        let out: Vec<P2> = outward(&pts);
        let main: P2 = uv(i, MAIN);
        let top: usize = self.add([p.eye[0], p.eye[1], MIDDLE], [0.0, 0.0, 1.0], main);
        let a: Vec<usize> = self.round(&pts, &out, 0.0, EDGE, 0.5, 1.0, main);
        let b: Vec<usize> = self.round(&pts, &out, 0.0, -EDGE, 0.5, -1.0, main);
        let low: usize = self.add([p.eye[0], p.eye[1], -MIDDLE], [0.0, 0.0, -1.0], main);
        self.fan(top, &a, true);
        self.band(&a, &b);
        self.fan(low, &b, false);
    }

    /// A piece as a flat shape with two sides: n vertices and 2n - 4 triangles.
    fn flat_piece(&mut self, i: usize, n: usize) {
        let pts: Vec<P2> = Piece::new(i).outline(n);
        let out: Vec<P2> = outward(&pts);
        let a: Vec<usize> = self.round(&pts, &out, 0.0, 0.0, 0.0, 1.0, uv(i, MAIN));
        for k in 1..n - 1 {
            self.tris.push([a[0], a[k], a[k + 1]]);
            self.tris.push([a[0], a[k + 1], a[k]]);
        }
    }

    /// The ring, `around` steps of a rounded section with `sides` points: around * sides vertices
    /// and twice as many triangles.
    fn ring(&mut self, around: usize, sides: usize) {
        let full: f64 = std::f64::consts::TAU;
        let mut first: Vec<Vec<usize>> = Vec::new();
        let bend = |v: f64| v.signum() * v.abs().powf(0.8);
        for k in 0..around {
            let (s, c): (f64, f64) = (full * k as f64 / around as f64).sin_cos();
            first.push(
                (0..sides)
                    .map(|j| {
                        let (z, x): (f64, f64) = (full * j as f64 / sides as f64).sin_cos();
                        let r: f64 = RING + RING_WIDE * bend(x);
                        let side: f64 = x / RING_WIDE;
                        let t: f64 = if x < -0.5 { DARK } else { MAIN + (LIGHT - MAIN) * z.abs() };
                        self.add([r * c, r * s, RING_DEEP * bend(z)], [side * c, side * s, z / RING_DEEP], uv(GOLD_CELL, t))
                    })
                    .collect(),
            );
        }
        for k in 0..around {
            let (a, b): (&[usize], &[usize]) = (&first[k], &first[(k + 1) % around]);
            for j in 0..sides {
                let l: usize = (j + 1) % sides;
                self.tris.push([a[j], b[j], b[l]]);
                self.tris.push([a[j], b[l], a[l]]);
            }
        }
    }
}

/// The meshes of the model's six detail levels, the closest first.
pub fn levels() -> Vec<Mesh> {
    type Make = fn(&mut Mesh, usize, usize);
    let of = |make: Make, n: usize, ring: (usize, usize)| {
        let mut m: Mesh = Mesh::default();
        m.ring(ring.0, ring.1);
        for i in 0..LOGO.len() {
            make(&mut m, i, n);
        }
        m
    };
    vec![
        of(Mesh::piece, 20, (48, 8)),
        of(Mesh::piece, 11, (24, 6)),
        of(Mesh::piece, 8, (20, 6)),
        of(Mesh::far_piece, 10, (16, 6)),
        of(Mesh::far_piece, 6, (16, 3)),
        of(Mesh::flat_piece, 4, (6, 3)),
    ]
}

fn mix(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    let t: f64 = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|k| (a[k] as f64 + (b[k] as f64 - a[k] as f64) * t).round() as u8)
}

fn cell(x: f64, y: f64, size: f64) -> (usize, f64) {
    let one = |v: f64| ((v / size * CELLS as f64).max(0.0) as usize).min(CELLS - 1);
    let row: usize = one(y);
    (row * CELLS + one(x), y / size * CELLS as f64 - row as f64)
}

/// The colour at a place on the square sheet, `size` wide.
pub fn sheet_colour(x: f64, y: f64, size: f64) -> [u8; 3] {
    let (c, down): (usize, f64) = cell(x, y, size);
    let t: f64 = ((down - 0.2) / 0.6).clamp(0.0, 1.0);
    let (main, dark, light): ([u8; 3], f64, f64) = match LOGO.get(c) {
        Some(l) => (l.1, 0.62, 0.16),
        None => (GOLD, 0.45, 0.3),
    };
    if t < MAIN {
        return mix(mix(main, [0, 0, 0], dark), main, t / MAIN);
    }
    mix(main, mix(main, [255, 255, 255], light), (t - MAIN) / (LIGHT - MAIN))
}

/// Whether a place on the square sheet is gold, the only metal.
pub fn is_gold(x: f64, y: f64, size: f64) -> bool {
    cell(x, y, size).0 >= GOLD_CELL
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The medallion's vertices and triangles at each detail level, and how far it reaches.
    const ROOM: [(usize, usize); 6] = [(990, 1742), (525, 840), (414, 635), (306, 433), (195, 243), (77, 65)];
    const REACH: f64 = 0.1811;
    const LOW: f64 = -0.0259;
    const HIGH: f64 = 0.0449;

    fn area(o: &[P2]) -> f64 {
        (0..o.len()).map(|i| o[i][0] * o[(i + 1) % o.len()][1] - o[(i + 1) % o.len()][0] * o[i][1]).sum::<f64>() / 2.0
    }

    #[test]
    fn every_level_fits_the_medallion_it_takes_the_place_of() {
        let all: Vec<Mesh> = levels();
        assert_eq!(all.len(), ROOM.len());
        for (k, (m, (verts, tris))) in all.iter().zip(ROOM).enumerate() {
            assert!(m.verts.len() <= verts && m.tris.len() <= tris, "{k}: {} of {verts}, {} of {tris}", m.verts.len(), m.tris.len());
            for v in &m.verts {
                assert!((v.p[0].powi(2) + v.p[1].powi(2)).sqrt() <= REACH && v.p[2] >= LOW && v.p[2] <= HIGH, "{k}: {:?}", v.p);
                assert!(v.uv.iter().all(|x| *x > 0.0 && *x < 1.0));
                assert!((v.n.iter().map(|x| x * x).sum::<f64>() - 1.0).abs() < 1e-9, "{k}: {:?}", v.n);
            }
            let used: std::collections::BTreeSet<usize> = m.tris.iter().flatten().copied().collect();
            assert_eq!(used.len(), m.verts.len(), "{k}");
        }
    }

    #[test]
    fn triangles_face_the_way_their_vertices_do() {
        for (k, m) in levels().iter().enumerate().take(5) {
            for t in &m.tris {
                let [a, b, c]: [[f64; 3]; 3] = t.map(|i| m.verts[i].p);
                let (e, f): ([f64; 3], [f64; 3]) = ([0, 1, 2].map(|x| b[x] - a[x]), [0, 1, 2].map(|x| c[x] - a[x]));
                let n: [f64; 3] = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]];
                let up: f64 = t.iter().map(|i| (0..3).map(|x| n[x] * m.verts[*i].n[x]).sum::<f64>()).sum();
                assert!(up > 0.0, "level {k} {t:?}");
            }
        }
    }

    #[test]
    fn the_pieces_are_the_logo_s_and_leave_its_gaps_open() {
        for i in 0..LOGO.len() {
            let p: Piece = Piece::new(i);
            assert_eq!(p.cuts.len(), [2, 1, 1, 1, 1, 0][i], "piece {i}");
            let o: Vec<P2> = p.outline(400);
            assert_eq!(o.len(), 400);
            // Every point of the cuts and the circle is seen from the eye, so none is left out.
            let (mut inside, mut all): (f64, f64) = (0.0, 0.0);
            for y in 0..512 {
                for x in 0..512 {
                    let here = |k: usize, r: f64| {
                        let c: (f64, f64) = LOGO[k].0;
                        (x as f64 + 0.5 - c.0).powi(2) + (y as f64 + 0.5 - c.1).powi(2) <= r * r
                    };
                    if here(i, RADIUS) {
                        all += 1.0;
                        inside += f64::from(u8::from(!(i + 1..LOGO.len()).any(|k| here(k, HALO))));
                    }
                }
            }
            let got: f64 = area(&o) / (SCALE * SCALE);
            assert!((got - inside).abs() < 0.01 * all, "piece {i}: {got} of {inside}");
            for c in p.corners() {
                let want: P2 = p.edge(c);
                assert!(o.iter().any(|q| dot(sub(*q, want), sub(*q, want)).sqrt() < 1e-6), "piece {i} keeps its corners");
            }
            let wide: f64 = o.iter().map(|q| dot(*q, *q).sqrt()).fold(0.0, f64::max);
            assert!(wide > RING - RING_WIDE && wide < RING, "piece {i} reaches into the ring: {wide}");
        }
    }

    #[test]
    fn each_piece_has_its_own_colour_and_only_the_ring_is_gold() {
        let m: Mesh = levels().remove(0);
        let mut seen: std::collections::BTreeSet<[u8; 3]> = Default::default();
        for v in &m.verts {
            let (x, y): (f64, f64) = (v.uv[0] * 576.0, v.uv[1] * 576.0);
            let ring: bool = (v.p[0].powi(2) + v.p[1].powi(2)).sqrt() > RING - RING_WIDE - 1e-9 && v.p[2].abs() > FACE + 1e-6;
            assert!(!ring || is_gold(x, y, 576.0), "{v:?}");
            if v.n[2] == 1.0 && !is_gold(x, y, 576.0) {
                seen.insert(sheet_colour(x, y, 576.0));
            }
        }
        assert_eq!(seen.len(), LOGO.len(), "{seen:?}");
        assert_eq!(sheet_colour(576.0 / 6.0, 576.0 / 3.0 * (0.2 + 0.6 * MAIN), 576.0), LOGO[0].1);
    }
}
