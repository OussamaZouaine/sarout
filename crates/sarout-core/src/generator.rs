//! Password generator, as specified in docs/CRYPTO.md ("Password generator").

use std::sync::LazyLock;

use serde::Deserialize;
use zeroize::Zeroizing;

use crate::error::{Error, Result};

const UPPER: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const LOWER: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
const DIGITS: &[u8] = b"0123456789";
const SYMBOLS: &[u8] = b"!#$%&*+-.:=?@^_~";
const LOOKALIKES: &[u8] = b"0O1lI";

const MIN_LENGTH: usize = 4;
const MAX_LENGTH: usize = 256;
const MIN_WORDS: usize = 3;
const MAX_WORDS: usize = 20;
const MAX_ATTEMPTS: usize = 10_000;

// Kept byte-for-byte as published (dice roll, tab, word) so its SHA-256 can be checked against eff.org.
const EFF_LARGE_WORDLIST: &str = include_str!("../data/eff_large_wordlist.txt");

static WORDS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    EFF_LARGE_WORDLIST
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(_, word)| word)
        .collect()
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GeneratorOptions {
    Characters(CharacterOptions),
    Passphrase(PassphraseOptions),
}

impl Default for GeneratorOptions {
    fn default() -> Self {
        Self::Characters(CharacterOptions::default())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct CharacterOptions {
    pub length: usize,
    pub upper: bool,
    pub lower: bool,
    pub digits: bool,
    pub symbols: bool,
    pub exclude_lookalikes: bool,
}

impl Default for CharacterOptions {
    fn default() -> Self {
        Self {
            length: 20,
            upper: true,
            lower: true,
            digits: true,
            symbols: true,
            exclude_lookalikes: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct PassphraseOptions {
    pub words: usize,
    pub separator: char,
    pub capitalize: bool,
}

impl Default for PassphraseOptions {
    fn default() -> Self {
        Self {
            words: 5,
            separator: '-',
            capitalize: false,
        }
    }
}

/// `max_length` is the target field's `maxlength`; the output is ASCII, so bytes, characters and
/// UTF-16 units all count the same.
pub fn generate(
    options: &GeneratorOptions,
    max_length: Option<usize>,
) -> Result<Zeroizing<String>> {
    match options {
        GeneratorOptions::Characters(options) => characters(options, max_length),
        GeneratorOptions::Passphrase(options) => passphrase(options, max_length),
    }
}

fn characters(options: &CharacterOptions, max_length: Option<usize>) -> Result<Zeroizing<String>> {
    if !(MIN_LENGTH..=MAX_LENGTH).contains(&options.length) {
        return Err(Error::InvalidGeneratorOptions("length must be 4 to 256"));
    }
    let length = match max_length {
        Some(max) if max < MIN_LENGTH => {
            return Err(Error::InvalidGeneratorOptions(
                "max_length must be at least 4",
            ));
        }
        Some(max) => options.length.min(max),
        None => options.length,
    };
    let classes = character_classes(options);
    if classes.is_empty() {
        return Err(Error::InvalidGeneratorOptions(
            "select at least one character class",
        ));
    }
    let alphabet = classes.concat();

    // Redrawing the whole password, rather than patching in a missing class, keeps the result
    // uniform over all passwords that contain every class.
    for _ in 0..MAX_ATTEMPTS {
        let mut password = Zeroizing::new(String::with_capacity(length));
        for _ in 0..length {
            password.push(char::from(alphabet[uniform_index(alphabet.len())?]));
        }
        if classes
            .iter()
            .all(|class| password.bytes().any(|byte| class.contains(&byte)))
        {
            return Ok(password);
        }
    }
    Err(Error::InvalidGeneratorOptions(
        "no password contained every class; use a longer length",
    ))
}

fn character_classes(options: &CharacterOptions) -> Vec<Vec<u8>> {
    [
        (options.upper, UPPER),
        (options.lower, LOWER),
        (options.digits, DIGITS),
        (options.symbols, SYMBOLS),
    ]
    .into_iter()
    .filter(|(selected, _)| *selected)
    .map(|(_, class)| {
        class
            .iter()
            .copied()
            .filter(|byte| !(options.exclude_lookalikes && LOOKALIKES.contains(byte)))
            .collect()
    })
    .collect()
}

fn passphrase(options: &PassphraseOptions, max_length: Option<usize>) -> Result<Zeroizing<String>> {
    if !(MIN_WORDS..=MAX_WORDS).contains(&options.words) {
        return Err(Error::InvalidGeneratorOptions("words must be 3 to 20"));
    }
    if !(options.separator == ' ' || options.separator.is_ascii_punctuation()) {
        return Err(Error::InvalidGeneratorOptions(
            "separator must be ASCII punctuation or a space",
        ));
    }
    let words = &*WORDS;
    let shortest = words.iter().map(|word| word.len()).min().unwrap_or(0);
    let longest = words.iter().map(|word| word.len()).max().unwrap_or(0);
    let separators = options.words - 1;
    let max = max_length.unwrap_or(usize::MAX);
    if options.words * shortest + separators > max {
        return Err(Error::InvalidGeneratorOptions(
            "max_length is too short for this many words",
        ));
    }

    // Redrawing passphrases that are too long, rather than picking only short words, keeps the
    // result uniform over every passphrase that fits.
    for _ in 0..MAX_ATTEMPTS {
        let mut phrase =
            Zeroizing::new(String::with_capacity(options.words * longest + separators));
        for index in 0..options.words {
            if index > 0 {
                phrase.push(options.separator);
            }
            let word = words[uniform_index(words.len())?];
            if options.capitalize {
                phrase.push(char::from(word.as_bytes()[0].to_ascii_uppercase()));
                phrase.push_str(&word[1..]);
            } else {
                phrase.push_str(word);
            }
        }
        if phrase.len() <= max {
            return Ok(phrase);
        }
    }
    Err(Error::InvalidGeneratorOptions(
        "no passphrase fit max_length; use fewer words or a character password",
    ))
}

fn uniform_index(n: usize) -> Result<usize> {
    assert!(n > 0 && n <= u32::MAX as usize, "range must fit in a u32");
    let n = n as u64;
    // The largest multiple of n that fits in 2^32: values at or above it would make `x % n`
    // favour the low indices.
    let limit = (1u64 << 32) / n * n;
    loop {
        let mut bytes = [0u8; 4];
        getrandom::fill(&mut bytes)?;
        let x = u64::from(u32::from_le_bytes(bytes));
        if x < limit {
            return Ok((x % n) as usize);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use sha2::{Digest, Sha256};

    use super::*;

    #[test]
    fn options_parse_from_the_desktop_json() {
        let chars: GeneratorOptions = serde_json::from_str(
            r#"{"kind":"characters","length":12,"upper":true,"lower":false,"digits":true,"symbols":false,"exclude_lookalikes":true}"#,
        )
        .unwrap();
        assert!(matches!(chars, GeneratorOptions::Characters(c) if c.length == 12 && !c.lower));
        let words: GeneratorOptions = serde_json::from_str(
            r#"{"kind":"passphrase","words":4,"separator":" ","capitalize":true}"#,
        )
        .unwrap();
        assert_eq!(
            words,
            GeneratorOptions::Passphrase(PassphraseOptions {
                words: 4,
                separator: ' ',
                capitalize: true
            })
        );
    }

    // Wilson–Hilferty approximation of the chi-square quantile at z = 4.75 (p ≈ 1e-6), so a
    // correct generator fails this test about once in a million runs.
    fn chi_square_limit(degrees_of_freedom: f64) -> f64 {
        let a = 2.0 / (9.0 * degrees_of_freedom);
        degrees_of_freedom * (1.0 - a + 4.75 * a.sqrt()).powi(3)
    }

    fn chars(options: CharacterOptions) -> GeneratorOptions {
        GeneratorOptions::Characters(options)
    }

    fn words(options: PassphraseOptions) -> GeneratorOptions {
        GeneratorOptions::Passphrase(options)
    }

    #[test]
    fn bundled_wordlist_is_the_eff_original() {
        let digest = Sha256::digest(EFF_LARGE_WORDLIST.as_bytes());
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(
            hex,
            "addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e"
        );
        assert_eq!(WORDS.len(), 7776);
        assert_eq!(WORDS.iter().collect::<HashSet<_>>().len(), 7776);
    }

    #[test]
    fn default_password_has_every_class_and_no_lookalikes() {
        for _ in 0..200 {
            let password = generate(&GeneratorOptions::default(), None).unwrap();
            assert_eq!(password.len(), 20);
            for class in [UPPER, LOWER, DIGITS, SYMBOLS] {
                assert!(password.bytes().any(|byte| class.contains(&byte)));
            }
            assert!(!password.bytes().any(|byte| LOOKALIKES.contains(&byte)));
        }
    }

    #[test]
    fn short_password_still_has_every_class() {
        let options = chars(CharacterOptions {
            length: 4,
            ..CharacterOptions::default()
        });
        for _ in 0..200 {
            let password = generate(&options, None).unwrap();
            for class in [UPPER, LOWER, DIGITS, SYMBOLS] {
                assert!(password.bytes().any(|byte| class.contains(&byte)));
            }
        }
    }

    #[test]
    fn only_selected_classes_are_used() {
        let options = chars(CharacterOptions {
            length: 64,
            upper: false,
            lower: false,
            symbols: false,
            exclude_lookalikes: false,
            ..CharacterOptions::default()
        });
        let mut seen = HashSet::new();
        for _ in 0..50 {
            let password = generate(&options, None).unwrap();
            assert!(password.bytes().all(|byte| byte.is_ascii_digit()));
            seen.extend(password.bytes());
        }
        assert!(seen.contains(&b'0') && seen.contains(&b'1'));
    }

    #[test]
    fn max_length_shortens_the_password() {
        let password = generate(&GeneratorOptions::default(), Some(12)).unwrap();
        assert_eq!(password.len(), 12);
        let password = generate(&GeneratorOptions::default(), Some(100)).unwrap();
        assert_eq!(password.len(), 20);
    }

    #[test]
    fn invalid_character_options_are_rejected() {
        let invalid = [
            (
                CharacterOptions {
                    length: 3,
                    ..CharacterOptions::default()
                },
                None,
            ),
            (
                CharacterOptions {
                    length: 257,
                    ..CharacterOptions::default()
                },
                None,
            ),
            (CharacterOptions::default(), Some(3)),
            (
                CharacterOptions {
                    upper: false,
                    lower: false,
                    digits: false,
                    symbols: false,
                    ..CharacterOptions::default()
                },
                None,
            ),
        ];
        for (options, max_length) in invalid {
            assert!(matches!(
                generate(&chars(options), max_length),
                Err(Error::InvalidGeneratorOptions(_))
            ));
        }
    }

    #[test]
    fn character_frequencies_are_uniform() {
        let options = CharacterOptions {
            length: 64,
            ..CharacterOptions::default()
        };
        let alphabet = character_classes(&options).concat();
        let mut counts: HashMap<u8, u64> = alphabet.iter().map(|&byte| (byte, 0)).collect();
        for _ in 0..2_000 {
            for byte in generate(&chars(options), None).unwrap().bytes() {
                *counts.get_mut(&byte).expect("only alphabet characters") += 1;
            }
        }
        let total: u64 = counts.values().sum();
        let expected = total as f64 / alphabet.len() as f64;
        let chi_square: f64 = counts
            .values()
            .map(|&observed| (observed as f64 - expected).powi(2) / expected)
            .sum();
        let limit = chi_square_limit((alphabet.len() - 1) as f64);
        assert!(
            chi_square < limit,
            "chi-square {chi_square:.1} >= {limit:.1}"
        );
    }

    #[test]
    fn uniform_index_has_no_modulo_bias() {
        // With n = 3 * 2^30, plain `x % n` would land in the lowest third half of the time.
        let n = 3usize << 30;
        let draws = 30_000;
        let low = (0..draws)
            .filter(|_| uniform_index(n).unwrap() < n / 3)
            .count();
        let share = low as f64 / draws as f64;
        assert!((0.31..0.36).contains(&share), "lowest third share {share}");
    }

    #[test]
    fn passphrase_uses_wordlist_words() {
        let options = PassphraseOptions {
            separator: ' ',
            ..PassphraseOptions::default()
        };
        for _ in 0..50 {
            let phrase = generate(&words(options), None).unwrap();
            let parts: Vec<&str> = phrase.split(' ').collect();
            assert_eq!(parts.len(), 5);
            assert!(parts.iter().all(|part| WORDS.contains(part)));
        }
    }

    #[test]
    fn passphrase_can_be_capitalized() {
        let options = PassphraseOptions {
            separator: '.',
            capitalize: true,
            ..PassphraseOptions::default()
        };
        let phrase = generate(&words(options), None).unwrap();
        for part in phrase.split('.') {
            assert!(part.as_bytes()[0].is_ascii_uppercase());
            assert!(WORDS.contains(&part.to_ascii_lowercase().as_str()));
        }
    }

    #[test]
    fn passphrase_respects_max_length() {
        for _ in 0..50 {
            let phrase = generate(&words(PassphraseOptions::default()), Some(30)).unwrap();
            assert!(phrase.len() <= 30);
        }
    }

    #[test]
    fn invalid_passphrase_options_are_rejected() {
        let invalid = [
            (
                PassphraseOptions {
                    words: 2,
                    ..PassphraseOptions::default()
                },
                None,
            ),
            (
                PassphraseOptions {
                    words: 21,
                    ..PassphraseOptions::default()
                },
                None,
            ),
            (
                PassphraseOptions {
                    separator: 'a',
                    ..PassphraseOptions::default()
                },
                None,
            ),
            (
                PassphraseOptions {
                    separator: 'é',
                    ..PassphraseOptions::default()
                },
                None,
            ),
            // Three of the shortest (3-letter) words and two separators need 11 characters.
            (
                PassphraseOptions {
                    words: 3,
                    ..PassphraseOptions::default()
                },
                Some(10),
            ),
        ];
        for (options, max_length) in invalid {
            assert!(matches!(
                generate(&words(options), max_length),
                Err(Error::InvalidGeneratorOptions(_))
            ));
        }
    }
}
