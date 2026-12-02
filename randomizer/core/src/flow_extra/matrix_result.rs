use std::collections::{BTreeMap as BM, BTreeSet as BS};
use std::io::Write as _;
use std::path::{Path as P, PathBuf as PB};
use std::sync::Mutex;

const VERSION: &str = "giver matrix result 2";
const HEAD: &str = "location\titem kind\tentry\tverdict\tclasses";
const OLD_HEAD: &str = "location\titem kind\tentry\tverdict";
const END: &str = "rows";
const INCOMPLETE: &str = "incomplete: the run that writes this file has not ended\n";
const SEP: &str = " ## ";

pub type Classes = BS<String>;
pub type Rows = BM<(String, String, String), (String, Classes)>;

pub fn say(s: &str) {
    let _ = writeln!(std::io::stderr(), "giver matrix: {s}");
}

pub fn path(var: &str) -> Option<PB> {
    std::env::var(var).ok().filter(|s| !s.is_empty()).map(PB::from)
}

fn rank(v: &str) -> Result<u8, String> {
    match v {
        "PASS" => Ok(0),
        "NO SCENE" | "NOT IN FLOW" | "NOT BUILDABLE" => Ok(1),
        "FAIL" => Ok(2),
        "IO ERROR" => Ok(3),
        _ => Err(format!("no verdict {v:?}")),
    }
}

fn cut(c: &str) -> String {
    let c: &str = c.split("; done gifts").next().unwrap_or(c);
    let keep: bool = c.starts_with("broken paths");
    let mut s: String = String::new();
    let mut depth: usize = 0;
    for ch in c.chars() {
        match ch {
            '(' if !keep => {
                if depth == 0 && s.ends_with(' ') {
                    s.pop();
                }
                depth += 1;
            }
            ')' if !keep && depth > 0 => depth -= 1,
            _ if depth == 0 => s.push(ch),
            _ => {}
        }
    }
    s
}

pub fn class(c: &str) -> String {
    let s: Vec<char> = cut(c).chars().collect();
    let mut out: String = String::new();
    let mut i: usize = 0;
    while i < s.len() {
        let word: bool = i > 0 && (s[i - 1].is_alphanumeric() || s[i - 1] == '_');
        if s[i].is_ascii_digit() && !word {
            while i < s.len() && s[i].is_ascii_digit() {
                i += 1;
            }
            out.push('N');
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    out
}

pub fn put(rows: &mut Rows, key: (String, String, String), v: &str, cl: &Classes) -> Result<(), String> {
    let n: u8 = rank(v)?;
    let old: &mut (String, Classes) = rows.entry(key).or_insert_with(|| (v.to_string(), cl.clone()));
    let o: u8 = rank(&old.0)?;
    if o < n {
        *old = (v.to_string(), cl.clone());
    } else if o == n {
        old.1.extend(cl.iter().cloned());
    }
    Ok(())
}

pub fn text(rows: &Rows) -> String {
    let mut out: Vec<String> = vec![VERSION.to_string(), HEAD.to_string()];
    out.extend(rows.iter().map(|((l, k, e), (v, c))| format!("{l}\t{k}\t{e}\t{v}\t{}", if c.is_empty() { "-".to_string() } else { c.iter().cloned().collect::<Vec<String>>().join(SEP) })));
    out.push(format!("{END}\t{}\n", rows.len()));
    out.join("\n")
}

pub fn read(t: &str) -> Result<Rows, String> {
    let ls: Vec<&str> = t.lines().collect();
    if ls.first() == Some(&OLD_HEAD) {
        return Err("renew the stored file: it is in the old format, without the classes".to_string());
    }
    if ls.len() < 3 || ls[0] != VERSION || ls[1] != HEAD {
        return Err("not a finished giver matrix result".to_string());
    }
    let mut rows: Rows = Rows::new();
    for l in &ls[2..ls.len() - 1] {
        let p: Vec<&str> = l.split('\t').collect();
        let [loc, kind, entry, v, cl] = p[..] else { return Err(format!("not a row: {l:?}")) };
        rank(v)?;
        let c: Classes = if cl == "-" { Classes::new() } else { cl.split(SEP).map(|x| x.to_string()).collect() };
        if rows.insert((loc.to_string(), kind.to_string(), entry.to_string()), (v.to_string(), c)).is_some() {
            return Err(format!("row twice: {l:?}"));
        }
    }
    if rows.is_empty() || ls[ls.len() - 1] != format!("{END}\t{}", rows.len()) {
        return Err("the result is cut short".to_string());
    }
    Ok(rows)
}

pub fn worse(old: &Rows, new: &Rows, whole: bool) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    let cells: BS<(&str, &str)> = new.keys().map(|(l, k, _)| (l.as_str(), k.as_str())).collect();
    for (key, (was, wc)) in old {
        let (l, k, e) = key;
        match new.get(key) {
            Some((now, _)) if rank(now)? > rank(was)? => out.push(format!("{was} to {now}: {l} x {k} @ {e}")),
            Some((now, nc)) if now == "FAIL" && was == "FAIL" => {
                let gained: Vec<&String> = nc.difference(wc).collect();
                if !gained.is_empty() {
                    out.push(format!("FAIL gained a class: {l} x {k} @ {e}: {}", gained.iter().map(|g| g.as_str()).collect::<Vec<&str>>().join(SEP)));
                }
            }
            None if rank(was)? == 0 && (whole || cells.contains(&(l.as_str(), k.as_str()))) => out.push(format!("{was} to no row: {l} x {k} @ {e}")),
            _ => {}
        }
    }
    Ok(out)
}

pub fn absent(stored: Option<&P>) -> Option<String> {
    stored.filter(|p| !p.is_file()).map(|p| format!("no file {} (OOTRR_MATRIX_NIGHTLY is set to it): the run can't be compared", p.display()))
}

fn real(p: &P) -> PB {
    let dir: PB = p.parent().filter(|d| !d.as_os_str().is_empty()).map(|d| d.to_path_buf()).unwrap_or_else(|| PB::from("."));
    match (dir.canonicalize(), p.file_name()) {
        (Ok(d), Some(n)) => d.join(n),
        _ => p.to_path_buf(),
    }
}

pub fn same_file(result: Option<&P>, stored: Option<&P>) -> Option<String> {
    match (result, stored) {
        (Some(a), Some(b)) if real(a) == real(b) => Some("OOTRR_MATRIX_RESULT and OOTRR_MATRIX_NIGHTLY are the same file".to_string()),
        _ => None,
    }
}

pub fn compare(stored: Option<&P>, new: &Rows, whole: bool) -> Result<(String, Vec<String>), String> {
    let Some(p) = stored else {
        return Ok(("OOTRR_MATRIX_NIGHTLY isn't set: NOT compared with a stored nightly run".to_string(), Vec::new()));
    };
    if let Some(e) = absent(stored) {
        return Err(e);
    }
    let t: String = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let old: Rows = read(&t).map_err(|e| format!("{}: {e}", p.display()))?;
    let w: Vec<String> = worse(&old, new, whole)?;
    Ok((format!("compared {} rows with {} stored ones: {} changed for the worse", new.len(), old.len(), w.len()), w))
}

pub fn store(p: &P, t: &str) -> Result<(), String> {
    let mut tmp: std::ffi::OsString = p.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, t).and_then(|()| std::fs::rename(&tmp, p)).map_err(|e| format!("{}: {e}", p.display()))
}

pub struct Run {
    pub parts: BS<String>,
    pub rows: Rows,
    pub notes: Vec<String>,
}

pub static RUN: Mutex<Run> = Mutex::new(Run { parts: BS::new(), rows: Rows::new(), notes: Vec::new() });

pub type Out<'a> = (String, String, String, &'a str, Classes);

impl Run {
    pub fn add(&mut self, part: &str, rows: &[Out], all: usize, result: Option<&P>) -> Result<bool, String> {
        if self.parts.is_empty() {
            if let Some(p) = result {
                store(p, INCOMPLETE)?;
            }
        }
        for (l, k, e, v, c) in rows {
            put(&mut self.rows, (l.clone(), k.clone(), e.clone()), v, c)?;
        }
        Ok(self.parts.insert(part.to_string()) && self.parts.len() == all)
    }

    pub fn finish(&mut self, known: &[(&str, &str)], whole: bool, result: Option<&P>, stored: Option<&P>) -> Result<Vec<String>, String> {
        let mut out: Vec<String> = Vec::new();
        let mut n: BM<&str, usize> = BM::new();
        for (v, _) in self.rows.values() {
            *n.entry(v.as_str()).or_insert(0) += 1;
        }
        self.notes.push(format!("{} rows {n:?}", self.rows.len()));
        if whole {
            let cells: BS<(&str, &str)> = self.rows.keys().map(|(l, k, _)| (l.as_str(), k.as_str())).collect();
            out.extend(known.iter().filter(|c| !cells.contains(c)).map(|(l, k)| format!("in KNOWN, but the run has no such row: {l} x {k}")));
            if let Some(p) = result {
                store(p, &text(&self.rows))?;
                self.notes.push(format!("{} rows written to {}", self.rows.len(), p.display()));
            }
        } else {
            self.notes.push("only chosen rows ran: no result is written".to_string());
        }
        let (note, w): (String, Vec<String>) = compare(stored, &self.rows, whole)?;
        self.notes.push(note);
        out.extend(w.into_iter().map(|w| format!("worse than the stored nightly run: {w}")));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cl(c: &[&str]) -> Classes {
        c.iter().map(|x| x.to_string()).collect()
    }

    fn rows(x: &[(&str, &str, &str, &str, &[&str])]) -> Rows {
        let mut r: Rows = Rows::new();
        for (l, k, e, v, c) in x {
            put(&mut r, (l.to_string(), k.to_string(), e.to_string()), v, &cl(c)).unwrap();
        }
        r
    }

    fn dir(name: &str) -> PB {
        let p: PB = std::env::temp_dir().join(format!("ootrr_matrix_{name}_{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn giver_matrix_rule_result_reads_back() {
        let r: Rows = rows(&[("b", "k", "e", "PASS", &[]), ("a", "k", "e", "NO SCENE", &["x"]), ("a", "k", "e", "FAIL", &["y"]), ("a", "k", "e", "FAIL", &["x"]), ("a", "k", "e", "PASS", &["z"])]);
        let t: String = text(&r);
        assert_eq!(t, format!("{VERSION}\n{HEAD}\na\tk\te\tFAIL\tx{SEP}y\nb\tk\te\tPASS\t-\nrows\t2\n"));
        assert_eq!(read(&t).unwrap(), r);
        for bad in ["", INCOMPLETE, HEAD, VERSION, &t.replace("rows\t2", "rows\t3"), &t.replace("rows\t2\n", ""), &t.replace("a\tk\te\tFAIL\tx ## y\n", ""), &t.replace("PASS", "OK"), &t.replace("b\tk\te", "b\tk"), &t.replace("\tPASS\t-", "\tPASS")] {
            assert!(read(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn giver_matrix_rule_old_stored_file_is_refused() {
        let old: String = format!("{OLD_HEAD}\na\tk\te\tFAIL\nrows\t1\n");
        let e: String = read(&old).unwrap_err();
        assert!(e.starts_with("renew the stored file"), "{e}");
        let d: PB = dir("old");
        store(&d.join("o.tsv"), &old).unwrap();
        let e: String = compare(Some(&d.join("o.tsv")), &rows(&[("a", "k", "e", "FAIL", &[])]), true).unwrap_err();
        assert!(e.contains("renew the stored file"), "{e}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn giver_matrix_rule_clause_classes_drop_counts() {
        for (c, w) in [
            ("2 of 3 paying paths do not write HavePlayedEvent.Dm_StaffCredit_0028", "N of N paying paths do not write HavePlayedEvent.Dm_StaffCredit_0028"),
            ("467 paths grant it more than once (most 31: Item_Ocarina_Fairy=2,Obj_Ocarina_Fairy=1)", "N paths grant it more than once"),
            ("a return visit grants it again (1: push Item_Bottle_Milk=1) although the edit adds the once flag [\"HavePlayedEvent.Dm_StaffCredit_0023\"]", "a return visit grants it again although the edit adds the once flag [\"HavePlayedEvent.Dm_StaffCredit_0023\"]"),
            ("a return visit grants it again (1: ); vanilla's return visit gives nothing", "a return visit grants it again; vanilla's return visit gives nothing"),
            ("no Done path grants [\"Item_Bottle_Milk\"] once; done gifts: [ | push Item_Bottle_Milk=1]", "no Done path grants [\"Item_Bottle_Milk\"] once"),
            ("broken paths where vanilla has none (loop Flow_X event 12)", "broken paths where vanilla has none (loop Flow_X event N)"),
        ] {
            assert_eq!(class(c), w, "{c}");
        }
    }

    #[test]
    fn giver_matrix_rule_worse_rows_are_listed() {
        let all: [&str; 6] = ["PASS", "NO SCENE", "NOT IN FLOW", "NOT BUILDABLE", "FAIL", "IO ERROR"];
        let mut n: usize = 0;
        for a in all {
            for b in all {
                let w: Vec<String> = worse(&rows(&[("l", "k", "e", a, &[])]), &rows(&[("l", "k", "e", b, &[])]), true).unwrap();
                let want: bool = (a == "PASS" && b != "PASS") || (!matches!(a, "FAIL" | "IO ERROR") && matches!(b, "FAIL" | "IO ERROR")) || (a == "FAIL" && b == "IO ERROR");
                assert_eq!(w, if want { vec![format!("{a} to {b}: l x k @ e")] } else { Vec::new() });
                n += w.len();
            }
        }
        assert_eq!(n, 12);
        let old: Rows = rows(&[("l", "k", "e1", "PASS", &[]), ("l", "k", "e2", "FAIL", &[]), ("m", "k", "e", "PASS", &[])]);
        let new: Rows = rows(&[("l", "k", "-", "NOT BUILDABLE", &[])]);
        assert_eq!(worse(&old, &new, true).unwrap(), vec!["PASS to no row: l x k @ e1", "PASS to no row: m x k @ e"]);
        assert_eq!(worse(&old, &new, false).unwrap(), vec!["PASS to no row: l x k @ e1"]);
    }

    #[test]
    fn giver_matrix_rule_a_fail_that_gains_a_class_is_worse() {
        let old: Rows = rows(&[("l", "k", "e", "FAIL", &["a", "b"]), ("m", "k", "e", "FAIL", &["a"]), ("n", "k", "e", "FAIL", &["a"])]);
        let new: Rows = rows(&[("l", "k", "e", "FAIL", &["a"]), ("m", "k", "e", "FAIL", &["a", "c"]), ("n", "k", "e", "FAIL", &["a"])]);
        assert_eq!(worse(&old, &new, true).unwrap(), vec!["FAIL gained a class: m x k @ e: c"]);
        assert!(worse(&new, &old, true).unwrap().len() == 1);
    }

    #[test]
    fn giver_matrix_rule_a_set_but_absent_stored_file_fails() {
        let d: PB = dir("absent");
        let gone: PB = d.join("absent.tsv");
        let r: Rows = rows(&[("l", "k", "e", "PASS", &[])]);
        let e: String = compare(Some(&gone), &r, true).unwrap_err();
        assert!(e.contains("can't be compared"), "{e}");
        assert!(absent(Some(&gone)).is_some() && absent(Some(&d)).is_some() && absent(None).is_none());
        let (n, w): (String, Vec<String>) = compare(None, &r, true).unwrap();
        assert!(n.contains("NOT compared") && w.is_empty());
        let mut run: Run = Run { parts: BS::new(), rows: r, notes: Vec::new() };
        assert!(run.finish(&[], true, None, Some(&gone)).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn giver_matrix_rule_the_same_file_is_refused() {
        let d: PB = dir("same");
        let a: PB = d.join("a.tsv");
        let sub: PB = d.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let round: PB = sub.join("..").join("a.tsv");
        assert!(same_file(Some(&a), Some(&a)).is_some());
        assert!(same_file(Some(&a), Some(&round)).is_some(), "the same file by another spelling");
        assert!(same_file(Some(&a), Some(&d.join("b.tsv"))).is_none());
        assert!(same_file(Some(&a), None).is_none() && same_file(None, Some(&a)).is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn giver_matrix_rule_run_ends_after_its_last_part() {
        let d: PB = dir("run");
        let (res, stored): (PB, PB) = (d.join("result.tsv"), d.join("nightly.tsv"));
        let old: Rows = rows(&[("l", "k", "e", "PASS", &[]), ("m", "k", "e", "FAIL", &[])]);
        store(&stored, &text(&old)).unwrap();
        let row = |l: &str, v: &'static str| (l.to_string(), "k".to_string(), "e".to_string(), v, Classes::new());
        let mut r: Run = Run { parts: BS::new(), rows: Rows::new(), notes: Vec::new() };
        assert!(!r.add("p0", &[row("l", "FAIL")], 2, Some(&res)).unwrap());
        assert!(read(&std::fs::read_to_string(&res).unwrap()).is_err());
        assert!(!r.add("p0", &[], 2, Some(&res)).unwrap());
        assert!(r.add("p1", &[row("m", "PASS")], 2, Some(&res)).unwrap());
        let out: Vec<String> = r.finish(&[("l", "k"), ("gone", "k")], true, Some(&res), Some(&stored)).unwrap();
        assert_eq!(out, vec!["in KNOWN, but the run has no such row: gone x k", "worse than the stored nightly run: PASS to FAIL: l x k @ e"]);
        assert_eq!(read(&std::fs::read_to_string(&res).unwrap()).unwrap(), r.rows);
        assert_eq!(r.finish(&[("gone", "k")], false, Some(&res), Some(&stored)).unwrap().len(), 1);
        assert!(r.finish(&[], true, None, None).unwrap().is_empty());
        assert!(r.notes.last().unwrap().contains("NOT compared"), "{:?}", r.notes);
        store(&stored, INCOMPLETE).unwrap();
        assert!(r.finish(&[], true, None, Some(&stored)).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
