//! Compares both stemmers against pinned official Snowball vocabulary pairs.
use std::{env, error::Error, fs, path::Path};

use oxiquery::stem::{BuiltInStemmer, Stemmer};

fn verify(
    root: &Path,
    language: &str,
    expected_count: usize,
    stemmer: BuiltInStemmer,
) -> Result<bool, Box<dyn Error>> {
    let vocabulary = fs::read_to_string(root.join(language).join("voc.txt"))?;
    let output = fs::read_to_string(root.join(language).join("output.txt"))?;
    if vocabulary.lines().count() != expected_count || output.lines().count() != expected_count {
        return Err(format!("{language}: expected {expected_count} aligned lines per file").into());
    }
    let mut mismatches = 0;
    for (input, expected) in vocabulary.lines().zip(output.lines()) {
        let actual = stemmer.stem(input);
        if actual != expected {
            if mismatches < 20 {
                eprintln!("{language}: {input:?} -> {actual:?}, expected {expected:?}");
            }
            mismatches += 1;
        }
    }
    println!("{language}: {expected_count} words, {mismatches} mismatches");
    Ok(mismatches == 0)
}

fn main() -> Result<(), Box<dyn Error>> {
    let root = env::args_os()
        .nth(1)
        .ok_or("pass the Snowball data directory")?;
    let root = Path::new(&root);
    let russian = verify(root, "russian", 49_785, BuiltInStemmer::RussianSnowball)?;
    let english = verify(root, "english", 42_649, BuiltInStemmer::EnglishPorter2)?;
    if russian && english {
        Ok(())
    } else {
        Err("Snowball vocabulary comparison failed".into())
    }
}
