//! Checks the ready-made sets of English terms: lists dictionary forms that are also frequent
//! Russian words (each deserves a look), and how many forms are recognized in total.
//! Run: cargo run -p pek-core --example terms --release
use std::path::PathBuf;
use std::time::Instant;

use pek_core::dict::WordFreq;
use pek_core::terms::{self, Terms};
use pek_core::{Layouts, Model};

fn main() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/dict");
    let model = Model::load_dir(&dir, &Layouts::builtin()).unwrap();
    for (name, set) in [("3d", &model.terms_3d), ("dev", &model.terms_dev)] {
        let mut all = Terms::new();
        let t = Instant::now();
        terms::add(&mut all, set, false, &model.ru.words);
        println!("{name}: {} terms, {} forms, built in {:?}", set.len(), all.len(), t.elapsed());
        let mut common: Vec<_> = set.iter().filter_map(|p| Some((model.ru.words.get(&p.ru)?, &p.ru))).collect();
        common.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("  known Russian words: {}", common.iter().map(|(z, w)| format!("{w} {z:.1}")).collect::<Vec<_>>().join(", "));
        let mut forms: Vec<_> = all.keys().filter(|f| all[*f].base != **f).filter_map(|f| Some((model.ru.words.get(f)?, f))).collect();
        forms.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut blind = Terms::new();
        terms::add(&mut blind, set, false, &WordFreq::default());
        let mut skipped: Vec<_> = blind.iter().filter(|(f, _)| !all.contains_key(*f)).map(|(f, t)| format!("{f} ({})", t.base)).collect();
        skipped.sort();
        println!("  skipped as other words: {}", skipped.join(", "));
        println!("  generated forms in the dictionary: {}", forms.iter().map(|(z, w)| format!("{w} {z:.1}")).collect::<Vec<_>>().join(", "));
    }
}
