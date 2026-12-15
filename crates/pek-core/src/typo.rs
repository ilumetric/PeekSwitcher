//! Typo correction with three strengths:
//!   0 — minimum: case accidents (ПРивет, lone "i") and the explicit misspelling lists;
//!   1 — balance: plus one-edit fixes of unknown words when the fix is clear and frequent;
//!   2 — maximum: plus looser edits (any substitution, two edits for long words, capitalized words).
//! Edits are keyboard-aware: neighbouring keys, swapped letters, doubled or missed letters.

use std::collections::HashMap;

use crate::layout::Lang;
use crate::model::LangData;
use crate::text::{apply_case, case_of, fold_str, Case};

pub const LEVEL_MIN: u8 = 0;
pub const LEVEL_BALANCE: u8 = 1;
pub const LEVEL_MAX: u8 = 2;

/// A trigram this unlikely (log-probability) marks a word as a probable typo.
pub const IMPLAUSIBLE_TRIGRAM: f32 = -8.5;
/// Two edits are tried only up to this total cost and for words no longer than this.
const TWO_EDITS_COST: f32 = 1.4;
const MAX_TWO_EDITS_LEN: usize = 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub word: String,
}

pub fn correct(d: &LangData, word: &str, level: u8) -> Option<Fix> {
    let chars: Vec<char> = word.chars().collect();
    if chars.is_empty() {
        return None;
    }
    if let Some(fix) = case_accident(d, &chars) {
        return Some(fix);
    }
    let folded = fold_str(word);
    let case = case_of(word);
    if let Some(right) = d.typos.get(&folded) {
        let fixed = if d.lang == Lang::En && right.starts_with("I'") { right.clone() } else { apply_case(right, case) };
        return (fixed != word).then_some(Fix { word: fixed });
    }
    if level == LEVEL_MIN || d.words.word(word).is_some() {
        return None;
    }
    let min_len = if level >= LEVEL_MAX { 3 } else { 4 };
    let case_ok = match case {
        Case::Lower => true,
        Case::Title => level >= LEVEL_MAX,
        _ => false,
    };
    if chars.len() < min_len || !case_ok || folded.contains(&['-', '\''][..]) {
        return None;
    }
    let best = suggest(d, &folded, level)?;
    Some(Fix { word: apply_case(&best, case) })
}

/// "ПРивет" -> "Привет", "i" -> "I".
fn case_accident(d: &LangData, c: &[char]) -> Option<Fix> {
    let word: String = c.iter().collect();
    if d.lang == Lang::En && (word == "i" || word.starts_with("i'")) {
        let fixed = format!("I{}", &word[1..]);
        return d.words.word(&fixed).is_some().then_some(Fix { word: fixed });
    }
    if c.len() < 3 || !c.iter().all(|ch| d.lang.is_letter(*ch)) {
        return None;
    }
    let rest_lower = c[2..].iter().all(|ch| ch.is_lowercase());
    let title = apply_case(&word.to_lowercase(), Case::Title);
    let known = d.words.get(&word).is_some();
    if c[0].is_uppercase() && c[1].is_uppercase() && rest_lower && known {
        // Plural acronyms like "PCs", "IDs" are fine.
        if c.len() == 3 && c[2] == 's' {
            return None;
        }
        return Some(Fix { word: title });
    }
    None
}

#[derive(Clone, Copy)]
struct Scored {
    zipf: f32,
    cost: f32,
    /// The edit changes one of the last two letters, where word forms differ
    /// ("проголосовали" / "проголосовал", "dreamer" / "dreamers").
    ending: bool,
}

impl Scored {
    fn score(self) -> f32 {
        self.zipf - 2.2 * self.cost
    }
}

fn suggest(d: &LangData, word: &str, level: u8) -> Option<String> {
    let chars: Vec<char> = word.chars().collect();
    let loose = level >= LEVEL_MAX;
    let implausible = d.chars.min(word) < IMPLAUSIBLE_TRIGRAM;
    let mut found: HashMap<String, Scored> = HashMap::new();
    let add = |cand: &[char], cost: f32, ending: bool, found: &mut HashMap<String, Scored>| {
        if let Some(zipf) = d.words.get_chars(cand) {
            let e = found.entry(cand.iter().collect()).or_insert(Scored { zipf, cost, ending });
            if cost < e.cost {
                e.cost = cost;
                e.ending = ending;
            }
        }
    };
    edits(d, &chars, loose, f32::MAX, &mut |cand, cost, ending| add(cand, cost, ending, &mut found));
    // This runs inside the keyboard hook, so the search for two edits is bounded.
    if found.is_empty() && loose && implausible && (6..=MAX_TWO_EDITS_LEN).contains(&chars.len()) {
        edits(d, &chars, false, f32::MAX, &mut |cand, cost, ending| {
            edits(d, cand, false, TWO_EDITS_COST - cost, &mut |cand2, cost2, ending2| {
                add(cand2, cost + cost2, ending || ending2, &mut found)
            });
        });
    }
    let mut ranked: Vec<(String, Scored)> = found.into_iter().collect();
    ranked.sort_by(|a, b| b.1.score().total_cmp(&a.1.score()));
    let (best, top) = ranked.first()?.clone();
    let second = ranked.get(1).map_or(f32::MIN, |r| r.1.score());
    // Endings are only touched when the word looks broken or the fix is a very common word.
    let ending_ok = !top.ending || implausible || top.zipf >= 4.5;
    let ok = if loose {
        let clear = implausible || top.cost <= 0.7 || top.zipf >= 4.0;
        top.zipf >= 2.0 && top.score() - second >= 0.5 && clear
    } else {
        // Very common words ("спасибо", "because") may take a neighbouring-key fix even when the
        // typo looks like a plausible word; rarer ones need a swap or an odd letter combination.
        let clear = implausible || top.cost <= 0.5 || (top.zipf >= 4.5 && top.cost <= 0.7);
        top.zipf >= 3.0 && top.score() - second >= 0.8 && clear
    };
    (ok && ending_ok).then_some(best)
}

/// Enumerates single edits of `w` with their costs and whether they touch the word ending.
/// `loose` also allows replacing a letter with one from a non-neighbouring key.
/// Edits that cost more than `budget` are skipped.
fn edits(d: &LangData, w: &[char], loose: bool, budget: f32, f: &mut dyn FnMut(&[char], f32, bool)) {
    let n = w.len();
    // Float sums like 0.9 + 0.5 must not miss the budget by a rounding error.
    let affordable = |cost: f32| cost <= budget + 1e-4;
    let near = |a: char, b: char| d.neighbors.get(&a).is_some_and(|v| v.contains(&b));
    let mut c = w.to_vec();
    // Swapped neighbours: "teh" -> "the".
    if affordable(0.5) {
        for i in 0..n.saturating_sub(1) {
            if w[i] != w[i + 1] {
                c.swap(i, i + 1);
                f(&c, 0.5, false);
                c.swap(i, i + 1);
            }
        }
    }
    // A wrong letter: a neighbouring key, or any key in loose mode.
    if affordable(0.7) {
        for i in 0..n {
            for &l in &d.alphabet {
                if l == w[i] {
                    continue;
                }
                let cost = if near(w[i], l) { 0.7 } else if loose { 1.4 } else { continue };
                if affordable(cost) {
                    c[i] = l;
                    f(&c, cost, i + 2 >= n);
                }
            }
            c[i] = w[i];
        }
    }
    // An extra letter.
    for i in 0..n {
        let dup = (i > 0 && w[i - 1] == w[i]) || (i + 1 < n && w[i + 1] == w[i]);
        let fat = (i > 0 && near(w[i - 1], w[i])) || (i + 1 < n && near(w[i + 1], w[i]));
        let cost = if dup { 0.4 } else if fat { 0.7 } else { 1.0 };
        if affordable(cost) {
            c.remove(i);
            f(&c, cost, !dup && i + 2 >= n);
            c.insert(i, w[i]);
        }
    }
    // A missed letter.
    if affordable(0.6) {
        for i in 0..=n {
            c.insert(i, ' ');
            for &l in &d.alphabet {
                let dup = (i > 0 && w[i - 1] == l) || (i < n && w[i] == l);
                let cost = if dup { 0.6 } else { 0.9 };
                if affordable(cost) {
                    c[i] = l;
                    f(&c, cost, !dup && i + 1 >= n);
                }
            }
            c.remove(i);
        }
    }
}
