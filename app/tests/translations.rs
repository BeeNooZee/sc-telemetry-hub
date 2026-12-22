//! Every text shown through `tr("…")` must have an English version.

use std::path::Path;

/// Contents of the string literals that directly follow `start` in `src`.
fn literals_after(src: &str, start: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, _) in src.match_indices(start) {
        let before = src[..i].chars().next_back();
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let Some(rest) = src[i + start.len()..].trim_start().strip_prefix('"') else { continue };
        let mut text = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => text.push('\n'),
                    // A line continuation also drops the indentation.
                    Some('\n') => {
                        let rest = chars.as_str().trim_start();
                        chars = rest.chars();
                    }
                    Some(c) => text.push(c),
                    None => break,
                },
                c => text.push(c),
            }
        }
        out.push(text);
    }
    out
}

fn visit(dir: &Path, f: &mut impl FnMut(&Path, &str)) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            visit(&p, f);
        } else if p.extension().is_some_and(|x| x == "rs") {
            // Git may check the sources out with Windows line endings.
            f(&p, &std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n"));
        }
    }
}

#[test]
fn every_text_has_an_english_version() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut n = 0;
    let mut missing = Vec::new();
    for dir in [root.join("src"), root.join("../crates/sc-core/src")] {
        visit(&dir, &mut |p, src| {
            if p.ends_with("i18n.rs") || p.ends_with("tests.rs") {
                return;
            }
            for t in literals_after(src, "tr(") {
                n += 1;
                if !sc_core::i18n::has_translation(&t) {
                    missing.push(format!("{}: {t}", p.display()));
                }
            }
        });
    }
    assert!(n > 700, "only {n} texts found");
    assert!(missing.is_empty(), "{missing:#?}");
}
