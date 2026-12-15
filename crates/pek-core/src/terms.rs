//! English terms written in Russian letters: «пивот» -> "pivot". A pair is given once, in its
//! dictionary form; the other forms of the Russian noun are generated here («пивота» ->
//! "pivot", «пивоты» -> "pivots"). English has no cases, so only the number matters.

use std::collections::HashMap;

use crate::dict::WordFreq;
use crate::text::fold_str;

/// A generated form more frequent than the term itself by this much (Zipf) is another word and
/// is left alone: «риг» is a rig, but «Риге» is a city.
const OTHER_WORD_MARGIN: f32 = 0.3;

/// The same for words missing from the frequency list: Riga and the magnifying glass.
const OTHER_WORDS: &[&str] = &["рига", "риге", "риги", "ригу", "ригой", "лупа", "лупе", "лупу", "лупой"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    pub ru: String,
    pub en: String,
    /// Given only when it is irregular.
    pub plural: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    pub en: String,
    /// Folded dictionary form of the Russian word.
    pub base: String,
    /// From the user's own list, which goes before the exceptions, not from a ready-made set.
    pub own: bool,
}

/// Folded Russian form -> term.
pub type Terms = HashMap<String, Term>;

/// Parses "russian<TAB>english[<TAB>plural]" lines; `#` starts a comment.
pub fn parse(text: &str) -> Vec<Pair> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let mut it = l.split('\t').map(str::trim);
            let (ru, en) = (it.next()?, it.next()?);
            let plural = it.next().filter(|p| !p.is_empty()).map(String::from);
            (!ru.is_empty() && !en.is_empty()).then(|| Pair { ru: ru.into(), en: en.into(), plural })
        })
        .collect()
}

/// Adds the pairs with all their forms. Words already present stay: add the most important
/// pairs first. Dictionary forms go before generated ones.
pub fn add(terms: &mut Terms, pairs: &[Pair], own: bool, words: &WordFreq) {
    for p in pairs {
        let base = fold_str(&p.ru);
        terms.entry(base.clone()).or_insert_with(|| Term { en: p.en.clone(), base, own });
    }
    for p in pairs {
        let base = fold_str(&p.ru);
        let plural = p.plural.clone().unwrap_or_else(|| pluralize(&p.en));
        let frequency = words.get(&base);
        for (form, many) in forms(&base) {
            let other_word = words.get(&form).is_some_and(|z| frequency.is_none_or(|f| z > f + OTHER_WORD_MARGIN));
            if terms.contains_key(&form) || other_word || OTHER_WORDS.contains(&form.as_str()) {
                continue;
            }
            let en = if many { plural.clone() } else { p.en.clone() };
            terms.insert(form, Term { en, base: base.clone(), own });
        }
    }
}

/// Forms of a folded Russian noun other than itself, with "is plural" flags. Where singular and
/// plural look the same («ноды»), the plural wins. Indeclinable words have none.
fn forms(word: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = word.chars().collect();
    let (Some(&last), true) = (chars.last(), chars.len() >= 3) else { return Vec::new() };
    let stem = |cut: usize| chars[..chars.len() - cut].iter().collect::<String>();
    let end = chars[chars.len() - 2];
    let velar = |c: char| "гкх".contains(c);
    let hushing = |c: char| "жшщч".contains(c);
    let (stem, one, many): (String, &[&str], &[&str]) = match last {
        'а' if velar(end) || hushing(end) => (stem(1), &["е", "у", "ой", "ей"], &["и", "", "ам", "ами", "ах"]),
        'а' => (stem(1), &["е", "у", "ой", "ей"], &["ы", "", "ам", "ами", "ах"]),
        'я' if end == 'и' => (stem(1), &["ю", "ей"], &["и", "й", "ям", "ями", "ях"]),
        'я' => (stem(1), &["е", "ю", "ей"], &["и", "ь", "ям", "ями", "ях"]),
        'й' => (stem(1), &["я", "ю", "ем", "е"], &["и", "ев", "ям", "ями", "ях"]),
        'ь' => (stem(1), &["я", "ю", "ем", "е"], &["и", "ей", "ям", "ями", "ях"]),
        c if velar(c) => (stem(0), &["а", "у", "ом", "е"], &["и", "ов", "ам", "ами", "ах"]),
        c if hushing(c) => (stem(0), &["а", "у", "ом", "ем", "е"], &["и", "ей", "ам", "ами", "ах"]),
        'ц' => (stem(0), &["а", "у", "ом", "ем", "е"], &["ы", "ов", "ев", "ам", "ами", "ах"]),
        c if "бвдзлмнпрстф".contains(c) => (stem(0), &["а", "у", "ом", "е"], &["ы", "ов", "ам", "ами", "ах"]),
        _ => return Vec::new(),
    };
    let with = |endings: &[&str], plural: bool| endings.iter().map(|e| (format!("{stem}{e}"), plural)).collect::<Vec<_>>();
    let mut out = with(many, true);
    out.extend(with(one, false));
    out
}

/// Regular English plural of the last word of `en`.
fn pluralize(en: &str) -> String {
    let lower = en.to_lowercase();
    if en.chars().any(char::is_alphabetic) && en.chars().all(|c| !c.is_lowercase()) {
        return format!("{en}s"); // UV, LOD
    }
    let before_y = lower.strip_suffix('y').and_then(|s| s.chars().last());
    if before_y.is_some_and(|c| !"aeiou".contains(c)) {
        return format!("{}ies", &en[..en.len() - 1]);
    }
    let es = ["s", "x", "z", "ch", "sh"].iter().any(|e| lower.ends_with(e));
    format!("{en}{}", if es { "es" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(text: &str, words: &str) -> Terms {
        let mut t = Terms::new();
        add(&mut t, &parse(text), true, &WordFreq::parse(words));
        t
    }

    #[test]
    fn forms_of_nouns() {
        let t = terms("# comment\nпивот\tpivot\nкьюб\tcube\nнода\tnode\nмеш\tmesh\nтег\ttag\nвертекс\tvertex\tvertices\nпревью\tpreview", "");
        for (ru, en) in [
            ("пивот", "pivot"), ("пивота", "pivot"), ("пивотом", "pivot"), ("пивоты", "pivots"), ("пивотов", "pivots"),
            ("кьюбов", "cubes"), ("кьюбами", "cubes"), ("ноду", "node"), ("ноды", "nodes"), ("нод", "nodes"),
            ("мешем", "mesh"), ("меши", "meshes"), ("мешей", "meshes"), ("теги", "tags"), ("вертексов", "vertices"),
            ("превью", "preview"),
        ] {
            assert_eq!(t.get(ru).map(|t| t.en.as_str()), Some(en), "{ru}");
        }
        assert!(!t.contains_key("превьюа"));
        assert_eq!(t["пивотами"].base, "пивот");
    }

    #[test]
    fn other_words_are_not_forms() {
        let t = terms("риг\trig\nрелиз\trelease", "ригам 500\nриг 1\nрелиз 90\nрелизы 50\n");
        assert_eq!(t["релизы"].en, "releases");
        assert!(t.contains_key("риг") && t.contains_key("ригов"));
        assert!(!t.contains_key("риге") && !t.contains_key("ригам"));
    }

    #[test]
    fn plurals() {
        for (one, many) in [("cube", "cubes"), ("mesh", "meshes"), ("query", "queries"), ("display", "displays"), ("UV", "UVs")] {
            assert_eq!(pluralize(one), many);
        }
    }
}
