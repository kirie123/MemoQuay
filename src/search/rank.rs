//! Rank documents by distinct complete query terms. A document may have
//! evidence in several passages, but evidence never crosses document IDs.
use super::{Terms, OVERLAP};
use crate::{error, Result};
use rusqlite::{params, Connection};
use std::cmp::Ordering;

#[derive(Default)]
pub(crate) struct SearchInfo {
    pub words: Vec<String>,
    pub best_count: usize,
    pub available: u32,
    pub hits: Vec<Hit>,
    pub brief: bool,
    pub empty_index: bool,
    pub category_counts: Vec<usize>,
}

pub(crate) struct Hit {
    pub offset: usize,
    pub terms: u32,
    pub other: Vec<(usize, u32)>,
}

impl SearchInfo {
    // Apply the preview policy to the query as a whole. Splitting first could
    // separate a sensitive value from the marker that identifies it.
    pub fn prepare_labels(&mut self, query: &str) {
        if self.words.is_empty() {
            return;
        }
        let normalized = self.words.join(" ");
        let hide = crate::history::redact(query) != query
            || crate::history::redact(&normalized) != normalized;
        for (i, word) in self.words.iter_mut().enumerate() {
            if hide || word.chars().count() > 40 {
                *word = format!("词{}", i + 1);
            }
        }
    }

    pub fn names(&self, mask: u32) -> Vec<&str> {
        self.words
            .iter()
            .enumerate()
            .filter_map(|(i, word)| (mask & (1 << i) != 0).then_some(word.as_str()))
            .collect()
    }
}

impl Terms {
    // At most 24 distinct words survive query parsing. Fragments still help
    // discovery but never count as independent evidence of complete terms.
    pub(super) fn coverage(&self, fields: &[&str]) -> u32 {
        if self.words.len() < 2 {
            return 0;
        }
        self.words.iter().enumerate().fold(0, |mask, (i, word)| {
            if fields.iter().any(|field| field.contains(word.as_str())) {
                mask | (1 << i)
            } else {
                mask
            }
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Passage {
    pub id: i64,
    pub terms: u32,
    pub score: usize,
    pub rank: f64,
}

impl Passage {
    fn compare(self, other: Self) -> Ordering {
        self.terms
            .count_ones()
            .cmp(&other.terms.count_ones())
            .then_with(|| self.score.cmp(&other.score))
            .then_with(|| other.rank.total_cmp(&self.rank))
    }
}

pub(super) struct Document {
    best: Passage,
    terms: u32,
    updated: String,
    // Only retain the first witness for each NEW term, not every matching body.
    witnesses: Vec<(i64, u32)>,
}

impl Document {
    pub fn new(first: Passage, updated: String) -> Self {
        Self {
            best: first,
            terms: first.terms,
            updated,
            witnesses: Vec::new(),
        }
    }

    pub fn add(&mut self, part: Passage, keep_offsets: bool) {
        if keep_offsets && part.terms & !self.terms != 0 {
            if self.witnesses.is_empty() && self.best.terms != 0 {
                self.witnesses.push((self.best.id, self.best.terms));
            }
            self.witnesses.push((part.id, part.terms));
        }
        self.terms |= part.terms;
        if part
            .compare(self.best)
            .then_with(|| self.best.id.cmp(&part.id))
            .is_gt()
        {
            self.best = part;
        }
    }

    pub fn id(&self) -> i64 {
        self.best.id
    }

    pub fn hit(&self, db: &Connection, slug: &str, seq: usize) -> Result<Hit> {
        let mut remaining = self.terms & !self.best.terms;
        let mut other = Vec::new();
        for &(id, mask) in &self.witnesses {
            if remaining == 0 || other.len() == 2 {
                break;
            }
            if remaining & mask == 0 {
                continue;
            }
            let seq = db
                .query_row(
                    "SELECT seq FROM parts WHERE id=?1 AND slug=?2",
                    params![id, slug],
                    |row| row.get(0),
                )
                .map_err(error)?;
            other.push((offset(db, slug, seq)?, remaining & mask));
            remaining &= !mask;
        }
        Ok(Hit {
            offset: offset(db, slug, seq)?,
            terms: self.terms,
            other,
        })
    }
}

fn offset(db: &Connection, slug: &str, seq: usize) -> Result<usize> {
    if seq == 0 {
        return Ok(0);
    }
    // Count Unicode scalar values, subtracting the fixed shared text between
    // successive chunks. Resolve only returned hits on the ranking snapshot.
    db.query_row(
        "SELECT COALESCE(SUM(length(body)-?3),0) FROM parts WHERE slug=?1 AND seq<?2",
        params![slug, seq, OVERLAP],
        |row| row.get::<_, usize>(0),
    )
    .map_err(error)
}

pub(super) fn order(
    matches: &mut [(String, Document)],
    details: Option<&mut SearchInfo>,
    terms: &Terms,
) {
    matches.sort_by(|(key_a, a), (key_b, b)| {
        let count = |d: &Document| d.terms.count_ones();
        // The first term is the topic when an equal number of words match.
        count(b)
            .cmp(&count(a))
            .then_with(|| (b.terms & 1).cmp(&(a.terms & 1)))
            .then_with(|| b.best.compare(a.best))
            .then_with(|| b.updated.cmp(&a.updated))
            .then_with(|| key_a.cmp(key_b))
    });
    if terms.words.len() < 2 {
        return;
    }
    let available = matches.iter().fold(0, |found, (_, d)| found | d.terms);
    let best_count = matches
        .first()
        .map_or(0, |(_, d)| d.terms.count_ones() as usize);
    if let Some(info) = details {
        info.words.clone_from(&terms.words);
        info.available = available;
        info.best_count = best_count;
    }
    // When no document joins two words, interleave the first hits of distinct
    // terms. This order is independent of page size and offset.
    if best_count == 1 {
        let mut seen = 0;
        let mut head = 0;
        for i in 0..matches.len() {
            let mask = matches[i].1.terms;
            if seen & mask != 0 || mask == 0 {
                continue;
            }
            matches[head..=i].rotate_right(1);
            head += 1;
            seen |= mask;
            if seen == available {
                break;
            }
        }
    }
}

// Compact clients can explicitly continue into weaker matches. Avoid filling
// the same page with unrelated single-word hits when a stronger tier exists.
pub(super) fn page_limit(matches: &[(String, Document)], offset: usize, limit: usize) -> usize {
    let Some((_, head)) = matches.get(offset) else {
        return limit;
    };
    let strongest = head.terms.count_ones();
    if strongest < 2 {
        return limit;
    }
    matches[offset..]
        .iter()
        .take(limit)
        .take_while(|(_, d)| d.terms.count_ones() == strongest)
        .count()
}
