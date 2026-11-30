use std::path::PathBuf as PB;

use super::nup::*;
use crate::settings::digest::sha256;

pub enum Item<'a> {
    Dir(&'a str, Vec<Item<'a>>),
    File(&'a str, &'a [u8], bool),
}

pub fn write(path: &PB, pkgs: &[(u64, u32, u8, u8, Vec<Item<'_>>, Vec<Item<'_>>)]) {
    let mut pool: Vec<u8> = Vec::new();
    let mut dirs: Vec<(u32, u32, Vec<u32>)> = Vec::new();
    let mut files: Vec<(u32, u32, Vec<u8>, bool)> = Vec::new();
    let mut dir_kids: Vec<Vec<(bool, usize)>> = Vec::new();
    fn add(pool: &mut Vec<u8>, s: &str) -> (u32, u32) {
        let o: u32 = pool.len() as u32;
        pool.extend_from_slice(s.as_bytes());
        (o, s.len() as u32)
    }
    fn put(it: &[Item<'_>], name: &str, pool: &mut Vec<u8>, dirs: &mut Vec<(u32, u32, Vec<u32>)>, files: &mut Vec<(u32, u32, Vec<u8>, bool)>, kids: &mut Vec<Vec<(bool, usize)>>) -> usize {
        let (o, l) = add(pool, name);
        let me: usize = dirs.len();
        dirs.push((o, l, Vec::new()));
        kids.push(Vec::new());
        for x in it {
            match x {
                Item::Dir(n, sub) => {
                    let d: usize = put(sub, n, pool, dirs, files, kids);
                    kids[me].push((true, d));
                }
                Item::File(n, b, z) => {
                    let (o, l) = add(pool, n);
                    files.push((o, l, b.to_vec(), *z));
                    kids[me].push((false, files.len() - 1));
                }
            }
        }
        me
    }
    let mut roots: Vec<(usize, Option<usize>, Option<usize>)> = Vec::new();
    for (_, _, _, _, rom, exe) in pkgs {
        let root: usize = put(&[], "", &mut pool, &mut dirs, &mut files, &mut dir_kids);
        let r: Option<usize> = (!rom.is_empty()).then(|| put(rom, "romfs", &mut pool, &mut dirs, &mut files, &mut dir_kids));
        let e: Option<usize> = (!exe.is_empty()).then(|| put(exe, "exefs", &mut pool, &mut dirs, &mut files, &mut dir_kids));
        for x in [r, e].into_iter().flatten() {
            dir_kids[root].push((true, x));
        }
        roots.push((root, r, e));
    }
    let dc: u32 = dirs.len() as u32;
    let mut children: Vec<u32> = Vec::new();
    for (i, k) in dir_kids.iter().enumerate() {
        dirs[i].2 = vec![children.len() as u32, k.len() as u32];
        children.extend(k.iter().map(|(d, j)| if *d { *j as u32 } else { dc + *j as u32 }));
    }
    let head: usize = TOC_HEAD + pkgs.len() * PKG + dirs.len() * DIR + files.len() * FILE + children.len() * 4;
    let toc_size: usize = head + pool.len();
    let blob: u64 = ((HEADER + toc_size) as u64).div_ceil(16) * 16;
    let mut data: Vec<u8> = Vec::new();
    let mut ext: Vec<(u64, u64, u8)> = Vec::new();
    for (_, _, b, z) in &files {
        if b.is_empty() {
            ext.push((0, 0, 0));
            continue;
        }
        while (blob + data.len() as u64) % 16 != 0 {
            data.push(0);
        }
        let stored: Vec<u8> = if *z { crate::zs::compress_raw(b, None).unwrap() } else { b.clone() };
        ext.push((blob + data.len() as u64, stored.len() as u64, *z as u8));
        data.extend_from_slice(&stored);
    }
    let mut toc: Vec<u8> = Vec::new();
    toc.extend_from_slice(b"TOC\x01");
    toc.extend_from_slice(&(pkgs.len() as u32).to_le_bytes());
    for v in [dirs.len() as u64, files.len() as u64, head as u64, pool.len() as u64, 0] {
        toc.extend_from_slice(&v.to_le_bytes());
    }
    for ((title, ver, kind, flags, _, _), (root, r, e)) in pkgs.iter().zip(&roots) {
        let mut p: Vec<u8> = Vec::new();
        p.extend_from_slice(&title.to_le_bytes());
        for v in [*root as u32, e.map(|x| x as u32).unwrap_or(NONE), r.map(|x| x as u32).unwrap_or(NONE), *ver] {
            p.extend_from_slice(&v.to_le_bytes());
        }
        p.extend_from_slice(&[*kind, *flags, 0, 0, 0, 0, 0, 0]);
        p.resize(PKG, 0);
        toc.extend_from_slice(&p);
    }
    for (o, l, k) in &dirs {
        for v in [*o, *l, k[0], k[1]] {
            toc.extend_from_slice(&v.to_le_bytes());
        }
        toc.extend_from_slice(&[0; 8]);
    }
    for ((o, l, b, _), (eo, es, c)) in files.iter().zip(&ext) {
        let mut r: Vec<u8> = Vec::new();
        r.extend_from_slice(&o.to_le_bytes());
        r.extend_from_slice(&l.to_le_bytes());
        for v in [b.len() as u64, *eo, *es] {
            r.extend_from_slice(&v.to_le_bytes());
        }
        r.extend_from_slice(&sha256(b));
        r.push(*c);
        r.resize(FILE, 0);
        toc.extend_from_slice(&r);
    }
    for c in &children {
        toc.extend_from_slice(&c.to_le_bytes());
    }
    toc.extend_from_slice(&pool);
    let total: u64 = blob + data.len() as u64;
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"NUP\x01");
    out.extend_from_slice(&(HEADER as u16).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(HEADER as u64).to_le_bytes());
    out.extend_from_slice(&(toc_size as u64).to_le_bytes());
    out.extend_from_slice(&sha256(&toc));
    out.extend_from_slice(&blob.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&(pkgs.len() as u32).to_le_bytes());
    out.resize(HEADER, 0);
    out.extend_from_slice(&toc);
    out.resize(blob as usize, 0);
    out.extend_from_slice(&data);
    std::fs::write(path, out).unwrap();
}
