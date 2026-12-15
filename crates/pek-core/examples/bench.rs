//! Times what runs at startup and inside the keyboard hook (it must stay far below the
//! 300 ms Windows allows a hook): cargo run -p pek-core --example bench --release
use std::path::PathBuf;
use std::time::Instant;

use pek_core::{typo, Lang, Layouts, Model};

fn main() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/dict");
    let t = Instant::now();
    let model = Model::load_dir(&dir, &Layouts::builtin()).unwrap();
    println!("load model: {:?}", t.elapsed());
    for (lang, word) in [
        (Lang::Ru, "проблмеа"),
        (Lang::Ru, "щшзжъхфыв"),
        (Lang::Ru, "переосвидетельствоввфние"),
        (Lang::En, "qwzxcvbnmasdf"),
        (Lang::En, "internationalizatoinxq"),
    ] {
        for level in [typo::LEVEL_BALANCE, typo::LEVEL_MAX] {
            let t = Instant::now();
            let mut fix = None;
            for _ in 0..10 {
                fix = typo::correct(model.lang(lang), word, level);
            }
            println!("{word} level {level}: {:?} -> {:?}", t.elapsed() / 10, fix.map(|f| f.word));
        }
    }
}
