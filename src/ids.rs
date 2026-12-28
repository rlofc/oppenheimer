//! Task ids, made by the scheme set under `[Ids]` in `config.toml`. Nothing
//! parses an id, so a board can mix ids of both schemes.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{IdConfig, IdScheme};

/// All ids are this long, so the `[id]` in a task's header line doesn't shift
/// what comes after it.
pub(crate) const ID_LEN: usize = 8;

const ID_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

const MAX_TRAILING_DIGITS: usize = 2;
const MIN_WORD_LEN: usize = ID_LEN - MAX_TRAILING_DIGITS;

/// The syllable tables skip a lone `c`, `q` or `y`, since each can be read in
/// more than one way. Single letters come first, then the clusters.
const ONSETS: &[&str] = &[
    "b", "d", "f", "g", "h", "j", "k", "l", "m", "n", "p", "r", "s", "t", "v", "w", "z", "br",
    "cr", "dr", "fl", "gl", "gr", "pl", "pr", "sl", "st", "tr",
];
const SIMPLE_ONSET_COUNT: usize = 17;

const NUCLEI: &[&str] = &["a", "e", "i", "o", "u", "ai", "ea", "ee", "oo", "ou"];

/// `x` counts as a cluster: it's read as /ks/.
const CODAS: &[&str] = &[
    "", "b", "d", "g", "k", "l", "m", "n", "p", "r", "s", "t", "x", "ck", "ld", "mp", "nd", "ng",
    "nk", "rk", "st",
];
const SIMPLE_CODA_COUNT: usize = 12;

/// Ids end up in branch names, commit messages and screen shares, so they must
/// not spell any of these.
const BLOCKED: &[&str] = &[
    "anal", "anus", "arse", "ass", "bast", "boob", "bum", "damn", "dick", "dik", "fag", "fart",
    "hell", "jiz", "kill", "kkk", "nig", "peni", "pis", "poo", "pube", "rape", "sex", "shit",
    "slut", "smeg", "spik", "tit", "turd", "twat", "wank", "wop",
];

/// `splitmix64`, which takes a seed so that tests don't depend on the clock.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn from_entropy() -> Self {
        // Keeps two ids made in the same clock tick apart.
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let mut seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or_default();
        seed ^= (std::process::id() as u64).wrapping_mul(0x9E3779B97F4A7C15);
        seed ^= COUNTER
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_mul(0xBF58476D1CE4E5B9);
        Self(seed)
    }

    #[cfg(test)]
    fn from_seed(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, len: usize) -> usize {
        // The modulo bias is too small to matter for tables this short.
        (self.next_u64() % len as u64) as usize
    }

    fn pick<'a>(&mut self, table: &[&'a str]) -> &'a str {
        table[self.below(table.len())]
    }
}

pub(crate) fn from_rng(rng: &mut Rng, config: &IdConfig) -> String {
    match config.scheme {
        IdScheme::Words => word_like(rng),
        IdScheme::Random => random(rng),
    }
}

fn random(rng: &mut Rng) -> String {
    (0..ID_LEN)
        .map(|_| ID_ALPHABET[rng.below(ID_ALPHABET.len())] as char)
        .collect()
}

fn word_like(rng: &mut Rng) -> String {
    loop {
        let mut word = String::with_capacity(ID_LEN);
        word.push_str(rng.pick(ONSETS));
        word.push_str(rng.pick(NUCLEI));
        // Clusters only go at the word's two ends. Where the syllables meet, they
        // make runs like `zildcree`, which can't be said.
        let seam = rng.pick(&CODAS[..SIMPLE_CODA_COUNT]);
        word.push_str(seam);
        word.push_str(if seam.is_empty() {
            rng.pick(ONSETS)
        } else {
            rng.pick(&ONSETS[..SIMPLE_ONSET_COUNT])
        });
        word.push_str(rng.pick(NUCLEI));
        word.push_str(rng.pick(CODAS));

        let has_fitting_length = (MIN_WORD_LEN..=ID_LEN).contains(&word.len());
        if !has_fitting_length || is_blocked(&word) {
            continue;
        }
        while word.len() < ID_LEN {
            word.push(char::from(b'0' + rng.below(10) as u8));
        }
        return word;
    }
}

fn is_blocked(word: &str) -> bool {
    BLOCKED.iter().any(|bad| word.contains(bad))
}

pub(crate) fn unique_in(dir: &Path, config: &IdConfig) -> String {
    unique_from(dir, config, &mut Rng::from_entropy())
}

/// Takes the generator, so that a test can seed it and force a collision.
#[cfg_attr(not(test), inline)]
fn unique_from(dir: &Path, config: &IdConfig, rng: &mut Rng) -> String {
    let is_taken = |name: &str| dir.join(name).exists();
    loop {
        let id = from_rng(rng, config);
        // A task with a sub-board also has a folder named after its id.
        if !is_taken(&format!("{id}.md")) && !is_taken(&id) {
            return id;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> IdConfig {
        IdConfig {
            scheme: IdScheme::Words,
        }
    }

    fn random_scheme() -> IdConfig {
        IdConfig {
            scheme: IdScheme::Random,
        }
    }

    fn sample(config: &IdConfig, count: u64) -> Vec<String> {
        (0..count)
            .map(|seed| from_rng(&mut Rng::from_seed(seed), config))
            .collect()
    }

    #[test]
    fn test_same_seed_yields_same_id() {
        assert_eq!(
            from_rng(&mut Rng::from_seed(42), &words()),
            from_rng(&mut Rng::from_seed(42), &words())
        );
        assert_ne!(
            from_rng(&mut Rng::from_seed(42), &words()),
            from_rng(&mut Rng::from_seed(43), &words())
        );
    }

    #[test]
    fn test_ids_are_filename_safe_and_fixed_width() {
        for config in [words(), random_scheme()] {
            for id in sample(&config, 500) {
                assert_eq!(id.len(), ID_LEN, "{id}");
                assert!(
                    id.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
                    "{id}"
                );
            }
        }
    }

    #[test]
    fn test_word_like_ids_end_in_at_most_two_digits() {
        for id in sample(&words(), 500) {
            let digits = id.chars().rev().take_while(char::is_ascii_digit).count();
            assert!(digits <= MAX_TRAILING_DIGITS, "{id}");
            let word = &id[..id.len() - digits];
            assert!(word.chars().all(|c| c.is_ascii_lowercase()), "{id}");
            assert!(word.len() >= MIN_WORD_LEN, "{id}");
        }
    }

    #[test]
    fn test_table_split_points_hold() {
        assert!(ONSETS[..SIMPLE_ONSET_COUNT].iter().all(|o| o.len() == 1));
        assert!(ONSETS[SIMPLE_ONSET_COUNT..].iter().all(|o| o.len() == 2));
        assert!(
            CODAS[..SIMPLE_CODA_COUNT]
                .iter()
                .all(|c| c.len() <= 1 && *c != "x")
        );
        assert!(CODAS[SIMPLE_CODA_COUNT..].iter().all(|c| !c.is_empty()));
    }

    #[test]
    fn test_word_like_ids_have_no_unsayable_consonant_runs() {
        let longest_sayable_run = 2;
        for id in sample(&words(), 500) {
            let mut run = 0;
            for c in id.chars().filter(|c| c.is_ascii_alphabetic()) {
                run = if "aeiou".contains(c) { 0 } else { run + 1 };
                assert!(run <= longest_sayable_run, "{id}");
            }
        }
    }

    #[test]
    fn test_word_like_ids_are_pronounceable() {
        let syllables = 2;
        for id in sample(&words(), 500) {
            assert!(id.starts_with(|c: char| c.is_ascii_alphabetic()), "{id}");
            let vowels = id.chars().filter(|c| "aeiou".contains(*c)).count();
            assert!(vowels >= syllables, "{id}");
        }
    }

    #[test]
    fn test_blocked_words_are_rerolled() {
        assert!(is_blocked("dickel"));
        assert!(is_blocked("blasshit"));
        assert!(!is_blocked("marbek"));
        for id in sample(&words(), 500) {
            assert!(!is_blocked(&id), "{id}");
        }
    }

    #[test]
    fn test_random_scheme_has_no_word_structure() {
        let ids = sample(&random_scheme(), 500);
        assert!(
            ids.iter()
                .any(|id| !id.chars().any(|c| "aeiou".contains(c))),
            "expected at least one vowel-free id among {}",
            ids.len()
        );
    }

    #[test]
    fn test_unique_in_skips_taken_names() {
        let dir = std::env::temp_dir().join(format!("oppenheimer_ids_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut rng = Rng::from_seed(7);
        let taken_by_a_task = from_rng(&mut rng, &words());
        let taken_by_a_sub_board = from_rng(&mut rng, &words());
        let free = from_rng(&mut rng, &words());
        std::fs::write(dir.join(format!("{taken_by_a_task}.md")), "").unwrap();
        std::fs::create_dir(dir.join(&taken_by_a_sub_board)).unwrap();

        let id = unique_from(&dir, &words(), &mut Rng::from_seed(7));
        assert_eq!(id, free);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
