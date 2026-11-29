use std::cell::Cell;
use std::slice::ChunksMut;
use std::sync::{Mutex, PoisonError};
use std::thread;

use crate::error::{Error, Res};
use crate::tex::astc::encode::{self, Shape};
use crate::tex::astc::recolor::{Done, Tables, recolor_sized};
use crate::tex::astc::{self, MAX_TEXELS};
use crate::tex::bc7;
use crate::tex::bcn;
use crate::tex::bntx::{self, Tex};
use crate::tex::fit::Px;
use crate::tex::surface::{self, Kind};

/// A colour map: what each colour of the game's picture becomes.
pub type Map<'a> = &'a (dyn Fn([u8; 3]) -> [u8; 3] + Sync);

/// Blocks handed to a worker at a time. Hard blocks sit together, so the runs are short.
const SHARE: usize = 512;
const SLOTS: usize = 1 << 16;
const FILLED: u64 = 1 << 63;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub blocks: usize,
    pub changed: usize,
    pub skipped: usize,
}

/// Remembers what recent colours became: a texture asks for the same few over and over, and
/// the map turns each through OKLab.
struct Memo<'a> {
    f: Map<'a>,
    slots: Vec<Cell<u64>>,
}

impl Memo<'_> {
    fn get(&self, c: [u8; 3]) -> [u8; 3] {
        let key: u64 = u32::from_le_bytes([c[0], c[1], c[2], 0]) as u64;
        let slot: &Cell<u64> = &self.slots[(key.wrapping_mul(0x9e37_79b1) >> 12) as usize % SLOTS];
        let held: u64 = slot.get();
        if held & (FILLED | 0xff_ffff) == FILLED | key {
            let [r, g, b, ..]: [u8; 8] = (held >> 24).to_le_bytes();
            return [r, g, b];
        }
        let n: [u8; 3] = (self.f)(c);
        slot.set(FILLED | key | (u32::from_le_bytes([n[0], n[1], n[2], 0]) as u64) << 24);
        n
    }
}

/// How one texture's blocks are recoloured.
struct Job<'a> {
    kind: Kind,
    srgb: bool,
    shape: Option<Shape>,
    tb: &'a Tables,
}

impl Job<'_> {
    /// Recolours one block. The new colours are worked out on the texels the block shows; its
    /// endpoints, which may lie far outside them, only suggest where to start.
    fn block(&self, blk: &mut [u8], map: &dyn Fn([u8; 3]) -> [u8; 3]) -> Done {
        let mut px: [Px; MAX_TEXELS] = [[0; 4]; MAX_TEXELS];
        let mut four: [Px; 16] = [[0; 4]; 16];
        let (cw, ch): (usize, usize) = self.kind.cell();
        let texels: usize = cw * ch;
        let mut raw: [u8; 16] = [0; 16];
        raw[..blk.len()].copy_from_slice(blk);
        let read: bool = match self.kind {
            Kind::Bc1 => bcn::decode_bc1(blk, &mut four),
            Kind::Bc3 => bcn::decode_bc3(blk, &mut four),
            Kind::Bc7 => bc7::decode(blk, &mut four),
            Kind::Astc(..) => astc::decode_block(&raw, cw, ch, self.srgb, &mut px),
        };
        if !read {
            // Only the endpoints of a three subset BC7 block can be reached.
            return if self.kind == Kind::Bc7 && bc7::recolor(blk, map) { Done::Changed } else { Done::Skipped };
        }
        if !matches!(self.kind, Kind::Astc(..)) {
            px[..16].copy_from_slice(&four);
        }
        let mut same: bool = true;
        for p in &mut px[..texels] {
            // A see-through BC1 texel has no colour to change.
            if self.kind == Kind::Bc1 && p[3] == 0 {
                continue;
            }
            let n: [u8; 3] = map([p[0], p[1], p[2]]);
            same &= n == p[..3];
            p[..3].copy_from_slice(&n);
        }
        if same {
            return Done::Same;
        }
        four.copy_from_slice(&px[..16]);
        match self.kind {
            Kind::Bc1 => bcn::encode_bc1(blk, &four, map),
            Kind::Bc3 => bcn::encode_bc3(blk, &four, map),
            Kind::Bc7 => bc7::encode(blk, &four, map),
            Kind::Astc(..) => {
                let mut first: [u8; 16] = raw;
                recolor_sized(&mut first, cw, ch, self.tb, map);
                if let Some(s) = &self.shape {
                    first = encode::encode(&px[..texels], &raw, &first, self.srgb, s, self.tb);
                }
                blk.copy_from_slice(&first);
            }
        }
        if *blk == raw[..blk.len()] { Done::Same } else { Done::Changed }
    }

    /// Recolours runs of blocks until none are left.
    fn run(&self, runs: &Mutex<ChunksMut<u8>>, f: Map) -> Count {
        let memo: Memo = Memo { f, slots: vec![Cell::new(0); SLOTS] };
        let map = |c: [u8; 3]| memo.get(c);
        let mut n: Count = Count::default();
        loop {
            let next: Option<&mut [u8]> = runs.lock().unwrap_or_else(PoisonError::into_inner).next();
            let Some(data) = next else {
                return n;
            };
            for blk in data.chunks_exact_mut(self.kind.bytes()) {
                n.blocks += 1;
                match self.block(blk, &map) {
                    Done::Changed => n.changed += 1,
                    Done::Skipped => n.skipped += 1,
                    Done::Same => {}
                }
            }
        }
    }

    /// Runs over a texture's blocks, shared out between the machine's cores (the website's
    /// builder has only one). Each block stands alone, so the bytes do not depend on that.
    fn spread(&self, data: &mut [u8], f: Map) -> Count {
        let blocks: usize = data.len() / self.kind.bytes();
        let cores: usize = thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        let workers: usize = cores.min(blocks / SHARE);
        let runs: Mutex<ChunksMut<u8>> = Mutex::new(data.chunks_mut(SHARE * self.kind.bytes()));
        if workers < 2 {
            return self.run(&runs, f);
        }
        thread::scope(|s| {
            let hs: Vec<thread::ScopedJoinHandle<Count>> = (0..workers).map(|_| s.spawn(|| self.run(&runs, f))).collect();
            let mut n: Count = Count::default();
            for h in hs {
                match h.join() {
                    Ok(c) => n.add(c),
                    Err(e) => std::panic::resume_unwind(e),
                }
            }
            n
        })
    }
}

impl Count {
    fn add(&mut self, c: Count) {
        self.blocks += c.blocks;
        self.changed += c.changed;
        self.skipped += c.skipped;
    }
}

/// Recolours every texel of every texture in the file, mips included, in place.
pub fn repaint(b: &mut [u8], f: Map) -> Res<Count> {
    let ts: Vec<Tex> = bntx::parse(b)?;
    let tb: Tables = Tables::new();
    let mut n: Count = Count::default();
    for t in &ts {
        let Some(k) = surface::kind(t.fmt) else {
            return Err(Error::Msg(format!("texture {} has format {:#x}, which cannot be recoloured", t.name, t.fmt)));
        };
        let end: usize = t.off.checked_add(t.size).filter(|e| *e <= b.len()).ok_or(Error::Format("the texture data leaves the file"))?;
        let shape: Option<Shape> = match k {
            Kind::Astc(w, h) => Some(Shape::new(w, h)),
            _ => None,
        };
        let job: Job = Job { kind: k, srgb: t.fmt & 0xff == 6, shape, tb: &tb };
        n.add(job.spread(&mut b[t.off..end], f));
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tex::bntx::fixture::{Fake, build};
    use crate::tex::image::Img;

    fn paint(bx: usize, by: usize) -> [u8; 4] {
        [(bx * 30 + 20) as u8, (by * 40) as u8, 9, 200]
    }

    fn fake() -> Vec<u8> {
        build(&[Fake { name: "A", fmt: bntx::ASTC_4X4_SRGB, w: 20, h: 12, layout: 0, comp: [2, 3, 4, 5], rgba: paint }])
    }

    #[test]
    fn an_identity_repaint_reproduces_the_file() {
        let old: Vec<u8> = fake();
        let mut b: Vec<u8> = old.clone();
        let n: Count = repaint(&mut b, &|c| c).unwrap();
        assert_eq!(b, old);
        assert_eq!(n.changed, 0);
        assert!(n.blocks >= 15);
    }

    #[test]
    fn every_texel_follows_the_colour_map_and_the_size_stays() {
        let old: Vec<u8> = fake();
        let mut b: Vec<u8> = old.clone();
        let n: Count = repaint(&mut b, &|c| [c[2], c[0], c[1]]).unwrap();
        assert_eq!(b.len(), old.len());
        assert_eq!(n.changed, 15);
        let t: Tex = bntx::parse(&b).unwrap().remove(0);
        let (was, now): (Img, Img) = (surface::decode(&old, &t).unwrap(), surface::decode(&b, &t).unwrap());
        for y in 0..12 {
            for x in 0..20 {
                let (p, q): ([u8; 4], [u8; 4]) = (was.at(x, y), now.at(x, y));
                assert_eq!(q, [p[2], p[0], p[1], p[3]]);
            }
        }
    }

    #[test]
    fn unknown_formats_are_refused() {
        let mut b: Vec<u8> = build(&[Fake { name: "A", fmt: 0x1d01, w: 8, h: 8, layout: 0, comp: [2, 3, 4, 5], rgba: paint }]);
        assert!(repaint(&mut b, &|c| c).is_err());
    }
}
