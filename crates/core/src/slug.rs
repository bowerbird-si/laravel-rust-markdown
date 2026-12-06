use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
};

use regex::Regex;

use crate::{SlugNormalizerConfig, SlugUniqueness};

static SPACE: LazyLock<Regex> = LazyLock::new(|| regex(r"\s+"));
static INVALID: LazyLock<Regex> = LazyLock::new(|| regex(r"[^\p{L}\p{Nd}\p{Nl}\p{M}-]+"));

fn regex(pattern: &str) -> Regex {
    match Regex::new(pattern) {
        Ok(re) => re,
        Err(error) => unreachable!("invalid static slug regex: {error}"),
    }
}

#[derive(Default)]
pub(crate) struct History(HashMap<String, usize>);

impl History {
    fn claim(&mut self, slug: String, reserved: &[String]) -> String {
        if let Some(next) = self
            .0
            .get(&slug)
            .copied()
            .or_else(|| reserved.contains(&slug).then_some(1))
        {
            for number in next.. {
                let candidate = format!("{slug}-{number}");
                if !self.0.contains_key(&candidate) && !reserved.contains(&candidate) {
                    self.0.insert(slug, number.saturating_add(1));
                    self.0.insert(candidate.clone(), 1);
                    return candidate;
                }
            }
        }
        self.0.insert(slug.clone(), 1);
        slug
    }
}

/// League's Unicode slug normalizer, with a collision history shared by clones.
///
/// ```
/// use laravel_rust_markdown_core::{SlugNormalizer, SlugNormalizerConfig};
/// let normalizer = SlugNormalizer::default();
/// assert_eq!(normalizer.normalize("Café & Résumé", &SlugNormalizerConfig::default()), "café--résumé");
/// ```
#[derive(Default, Clone)]
pub struct SlugNormalizer(Arc<Mutex<History>>);

impl SlugNormalizer {
    /// Normalize one slug. Use `Environment` scope to deduplicate across calls.
    ///
    /// Document scope starts a new document for each standalone call. A converter
    /// shares its per-document history across all headings in one conversion.
    pub fn normalize(&self, text: &str, config: &SlugNormalizerConfig) -> String {
        self.in_document(text, config, &mut History::default())
    }

    pub(crate) fn in_document(
        &self,
        text: &str,
        config: &SlugNormalizerConfig,
        document: &mut History,
    ) -> String {
        let combined = format!("{}{text}", config.prefix);
        let lower = combined
            .trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
            .to_lowercase();
        let spaced = SPACE.replace_all(&lower, "-");
        let filtered = INVALID.replace_all(&spaced, "");
        let slug = if config.max_length == 0 {
            filtered.into_owned()
        } else {
            filtered.chars().take(config.max_length).collect()
        };
        match config.unique {
            SlugUniqueness::None => slug,
            SlugUniqueness::Document => document.claim(slug, &config.reserved),
            SlugUniqueness::Environment => self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .claim(slug, &config.reserved),
        }
    }
}
