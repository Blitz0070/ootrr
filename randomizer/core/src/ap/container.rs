//! Reads one file out of an `.apootrr` zip.
//!
//! The OOTRR world stores its patch without compression, so no inflater is needed. A room on
//! archipelago.gg writes the zip again when it is downloaded. It keeps how each file is stored,
//! except its own `archipelago.json`, which is not read here.

use crate::error::{Error as E, Res};
use crate::tex::png::crc32;

const LOCAL: usize = 0x0403_4b50;
const CENTRAL: usize = 0x0201_4b50;
const END: usize = 0x0605_4b50;
const END_LEN: usize = 22;
/// The end record can be followed by a comment this long.
const COMMENT: usize = 0xffff;
const STORED: usize = 0;

fn bad(m: &str) -> E {
    E::Msg(format!("archipelago patch: {m}"))
}

fn part(b: &[u8], at: usize, n: usize) -> Res<&[u8]> {
    at.checked_add(n).and_then(|end| b.get(at..end)).ok_or_else(|| bad("the file is cut off or damaged"))
}

fn num(b: &[u8], at: usize, n: usize) -> Res<usize> {
    Ok(part(b, at, n)?.iter().rev().fold(0, |v, x| v << 8 | usize::from(*x)))
}

/// The contents of the stored file `name` in the zip `b`.
pub fn entry(b: &[u8], name: &str) -> Res<Vec<u8>> {
    let last: usize = b.len().checked_sub(END_LEN).ok_or_else(|| bad("the file is cut off or damaged"))?;
    let end: usize = (last.saturating_sub(COMMENT)..=last).rev().find(|at| num(b, *at, 4).is_ok_and(|v| v == END)).ok_or_else(|| bad("the file is cut off or damaged"))?;
    let count: usize = num(b, end + 10, 2)?;
    let mut at: usize = num(b, end + 16, 4)?;
    for _ in 0..count {
        if num(b, at, 4)? != CENTRAL {
            return Err(bad("the file is cut off or damaged"));
        }
        let (method, crc) = (num(b, at + 10, 2)?, num(b, at + 16, 4)?);
        let (packed, size) = (num(b, at + 20, 4)?, num(b, at + 24, 4)?);
        let (named, extra, note) = (num(b, at + 28, 2)?, num(b, at + 30, 2)?, num(b, at + 32, 2)?);
        let start: usize = num(b, at + 42, 4)?;
        if part(b, at + 46, named)? != name.as_bytes() {
            at += 46 + named + extra + note;
            continue;
        }
        if method != STORED || packed != size {
            return Err(bad("the file was packed again by another program. Use the .apootrr file as the room or the host gave it"));
        }
        if num(b, start, 4)? != LOCAL {
            return Err(bad("the file is cut off or damaged"));
        }
        let from: usize = start + 30 + num(b, start + 26, 2)? + num(b, start + 28, 2)?;
        let data: &[u8] = part(b, from, size)?;
        if crc32(data) as usize != crc {
            return Err(bad("the file is damaged"));
        }
        return Ok(data.to_vec());
    }
    Err(bad("this zip is not an .apootrr file. If it is the host's whole zip, take your own .apootrr file out of it"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        super::super::world::zip(&[("archipelago.json".to_string(), b"{}".to_vec()), ("patch.json".to_string(), b"the patch".to_vec())]).unwrap()
    }

    #[test]
    fn a_stored_file_reads_back_even_with_a_comment_after_it() {
        assert_eq!(entry(&sample(), "patch.json").unwrap(), b"the patch");
        let mut b: Vec<u8> = sample();
        let n: usize = b.len();
        b[n - 2] = 4;
        b.extend(b"note");
        assert_eq!(entry(&b, "patch.json").unwrap(), b"the patch");
    }

    #[test]
    fn a_missing_packed_or_damaged_file_is_refused_and_no_cut_panics() {
        let b: Vec<u8> = sample();
        assert!(entry(&b, "nothing.json").unwrap_err().to_string().contains("not an .apootrr file"));
        let at: usize = b.windows(9).position(|w| w == b"the patch").unwrap();
        let mut broken: Vec<u8> = b.clone();
        broken[at] ^= 1;
        assert!(entry(&broken, "patch.json").unwrap_err().to_string().contains("damaged"));
        let dir: usize = b.windows(4).rposition(|w| w == [0x50, 0x4b, 1, 2]).unwrap();
        let mut packed: Vec<u8> = b.clone();
        packed[dir + 10] = 8;
        assert!(entry(&packed, "patch.json").unwrap_err().to_string().contains("packed again"));
        for n in 0..b.len() {
            assert!(entry(&b[..n], "patch.json").is_err(), "{n}");
            let mut x: Vec<u8> = b.clone();
            x[n] = 0xff;
            let _ = entry(&x, "patch.json");
        }
    }
}
