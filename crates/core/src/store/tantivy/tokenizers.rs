//
// Copyright (c) 2025 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

use deunicode::deunicode;
use tantivy::query::{
    BooleanQuery, BoostQuery, EmptyQuery, EnableScoring, Explanation, Occur, Query, QueryParser,
    Scorer, TermQuery, Weight,
};
use tantivy::schema::{Field, IndexRecordOption};
use tantivy::tokenizer::*;
use tantivy::{DocId, DocSet, Index, Score, SegmentReader, TantivyError, Term, TERMINATED};

use crate::store::tantivy::filter::DeunicodeFilter;

/// Deterministic pipeline: SimpleTokenizer → RemoveLongFilter(40) → LowerCaser
/// → DeunicodeFilter.
///
/// No stemming and no language detection: the same word produces the same token
/// whether it arrives as part of a whole message or as a single query term, so
/// the index side and the query side always agree (the root fix for #361).
/// CJK is out of scope (deunicode transliterates; there is no CJK segmentation).
#[derive(Clone)]
pub struct EuroTokenizer {
    analyzer: TextAnalyzer,
}

impl EuroTokenizer {
    pub fn new() -> Self {
        Self {
            analyzer: TextAnalyzer::builder(SimpleTokenizer::default())
                .filter(RemoveLongFilter::limit(40))
                .filter(LowerCaser)
                .filter(DeunicodeFilter)
                .build(),
        }
    }
}

impl Default for EuroTokenizer {
    fn default() -> Self {
        Self::new()
    }
}

impl Tokenizer for EuroTokenizer {
    type TokenStream<'a> = BoxTokenStream<'a>;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> Self::TokenStream<'a> {
        self.analyzer.token_stream(text)
    }
}

/// Trigram analyzer: NgramTokenizer(3,3) → LowerCaser → DeunicodeFilter.
///
/// The normalization order must match [`trigrams`] exactly (window first, then
/// lowercase, then deunicode), or the query-side grams will not line up with the
/// terms written at index time.
pub fn tri_analyzer() -> TextAnalyzer {
    TextAnalyzer::builder(NgramTokenizer::new(3, 3, false).expect("ngram 3,3 is valid"))
        .filter(LowerCaser)
        .filter(DeunicodeFilter)
        .build()
}

/// Compute the 3-grams of a query term exactly as [`tri_analyzer`] would
/// (lowercase + deunicode). Fewer than 3 characters yields an empty vector — the
/// caller falls back to a pure word-level query in that case.
pub fn trigrams(term: &str) -> Vec<String> {
    let chars: Vec<char> = term.chars().collect();
    let mut out = Vec::new();
    if chars.len() < 3 {
        return out;
    }
    for w in chars.windows(3) {
        let g: String = w.iter().collect();
        let g = g.to_lowercase();
        let g = if g.is_ascii() { g } else { deunicode(&g) };
        out.push(g);
    }
    out
}

/// Fused thresholded trigram subquery on a single field.
///
/// Replaces the two-branch BooleanQuery (a `minimum_should_match = n - 1`
/// threshold branch plus a boosted all-grams branch) with one custom scorer
/// that merges the gram postings in a single pass and computes the same match
/// rule and the same BM25 score formula:
///
/// - match a document when at least `n - 1` of the `n` grams are present
///   (`n <= 2` requires every gram, preserving the exact 4-character substring
///   semantics);
/// - a document matching all `n` grams gets `score * (1 + (n - 1))`; a document
///   matching `n - 1` grams gets the sum of the matched gram scores.
///
/// For one or two grams the threshold would collapse to "any gram matches"
/// (`haus` would match `Mauser` on `aus`), so those keep the exact all-grams
/// requirement.
#[derive(Clone, Debug)]
struct FusedTriQuery {
    terms: Vec<Term>,
    required: usize,
    all_count: usize,
    all_boost: Option<f32>,
}

impl FusedTriQuery {
    fn from_field_term(field: Field, term: &str) -> Box<dyn Query> {
        let grams = trigrams(term);
        if grams.is_empty() {
            return Box::new(EmptyQuery);
        }
        let terms: Vec<Term> = grams
            .iter()
            .map(|g| Term::from_field_text(field, g))
            .collect();
        let n = terms.len();
        let (required, all_boost) = if n <= 2 {
            (n, None)
        } else {
            (n - 1, Some((n - 1) as f32))
        };
        Box::new(FusedTriQuery {
            terms,
            required,
            all_count: n,
            all_boost,
        })
    }
}

impl Query for FusedTriQuery {
    fn weight(&self, enable_scoring: EnableScoring<'_>) -> tantivy::Result<Box<dyn Weight>> {
        let mut weights: Vec<Box<dyn Weight>> = Vec::with_capacity(self.terms.len());
        for term in &self.terms {
            let tq = TermQuery::new(term.clone(), IndexRecordOption::Basic);
            weights.push(tq.weight(enable_scoring)?);
        }
        Ok(Box::new(FusedTriWeight {
            weights,
            required: self.required,
            all_count: self.all_count,
            all_boost: self.all_boost,
            scoring_enabled: enable_scoring.is_scoring_enabled(),
        }))
    }

    fn query_terms<'a>(&'a self, visitor: &mut dyn FnMut(&'a Term, bool)) {
        for term in &self.terms {
            visitor(term, false);
        }
    }
}

struct FusedTriWeight {
    weights: Vec<Box<dyn Weight>>,
    required: usize,
    all_count: usize,
    all_boost: Option<f32>,
    scoring_enabled: bool,
}

impl Weight for FusedTriWeight {
    fn scorer(&self, reader: &SegmentReader, boost: Score) -> tantivy::Result<Box<dyn Scorer>> {
        let mut scorers: Vec<Box<dyn Scorer>> = Vec::with_capacity(self.weights.len());
        for weight in &self.weights {
            scorers.push(weight.scorer(reader, boost)?);
        }
        Ok(Box::new(FusedTriScorer::new(
            scorers,
            self.required,
            self.all_count,
            self.all_boost,
            self.scoring_enabled,
        )))
    }

    fn explain(&self, reader: &SegmentReader, doc: DocId) -> tantivy::Result<Explanation> {
        let mut scorer = self.scorer(reader, 1.0)?;
        if scorer.seek(doc) == doc {
            Ok(Explanation::new_with_string(
                "FusedTriQuery".to_string(),
                scorer.score(),
            ))
        } else {
            Err(TantivyError::InvalidArgument(format!(
                "document {doc} does not match FusedTriQuery"
            )))
        }
    }
}

struct FusedTriScorer {
    scorers: Vec<Box<dyn Scorer>>,
    current_doc: DocId,
    current_score: Score,
    required: usize,
    all_count: usize,
    all_boost: Option<f32>,
    scoring_enabled: bool,
}

impl FusedTriScorer {
    fn new(
        scorers: Vec<Box<dyn Scorer>>,
        required: usize,
        all_count: usize,
        all_boost: Option<f32>,
        scoring_enabled: bool,
    ) -> Self {
        let mut scorer = FusedTriScorer {
            scorers,
            current_doc: TERMINATED,
            current_score: 0.0,
            required,
            all_count,
            all_boost,
            scoring_enabled,
        };
        scorer.current_doc = scorer.next_match();
        scorer
    }

    /// Merge the gram postings in one pass: each term scorer is advanced once
    /// per matching doc, while counting matched grams and summing their scores.
    fn next_match(&mut self) -> DocId {
        loop {
            let mut min_doc = TERMINATED;
            for scorer in &self.scorers {
                let doc = scorer.doc();
                if doc < min_doc {
                    min_doc = doc;
                }
            }
            if min_doc == TERMINATED {
                self.current_doc = TERMINATED;
                return TERMINATED;
            }
            let mut count = 0usize;
            let mut sum: Score = 0.0;
            for scorer in &mut self.scorers {
                if scorer.doc() == min_doc {
                    count += 1;
                    if self.scoring_enabled {
                        sum += scorer.score();
                    }
                    scorer.advance();
                }
            }
            if count >= self.required {
                self.current_doc = min_doc;
                self.current_score = if !self.scoring_enabled {
                    1.0
                } else if count == self.all_count {
                    match self.all_boost {
                        Some(boost) => sum * (1.0 + boost),
                        None => sum,
                    }
                } else {
                    sum
                };
                return min_doc;
            }
        }
    }
}

impl DocSet for FusedTriScorer {
    fn advance(&mut self) -> DocId {
        if self.current_doc == TERMINATED {
            return TERMINATED;
        }
        self.next_match()
    }

    fn doc(&self) -> DocId {
        self.current_doc
    }

    fn size_hint(&self) -> u32 {
        self.scorers
            .iter()
            .fold(0u32, |acc, scorer| acc.saturating_add(scorer.size_hint()))
    }

    fn cost(&self) -> u64 {
        self.scorers
            .iter()
            .fold(0u64, |acc, scorer| acc.saturating_add(scorer.cost()))
    }
}

impl Scorer for FusedTriScorer {
    fn score(&mut self) -> Score {
        self.current_score
    }
}

fn tri_field_subquery(field: Field, term: &str) -> Box<dyn Query> {
    FusedTriQuery::from_field_term(field, term)
}

/// Fuzzy subquery for a query text over the given trigram fields.
///
/// Terms are **AND**-ed and fields are OR-ed, mirroring the word-level parser
/// under conjunction: every term must match in at least one of the fields.
///
/// If any term is too short to produce grams (fewer than 3 characters) the
/// trigram layer cannot express that conjunction faithfully — an empty clause
/// would make the whole conjunct false — so it returns `EmptyQuery` and the word
/// layer answers the query alone. The same applies to an empty field list.
fn tri_query_with(tri_fields: &[Field], text: &str, match_all: bool) -> Box<dyn Query> {
    let terms: Vec<&str> = text.split_whitespace().collect();
    if tri_fields.is_empty() || terms.is_empty() {
        return Box::new(EmptyQuery);
    }
    // Under AND a gram-less term (fewer than 3 characters) would make the whole
    // conjunct false, so the trigram layer steps aside and the word layer
    // answers alone. Under OR such a term simply contributes nothing.
    if match_all && terms.iter().any(|t| trigrams(t).is_empty()) {
        return Box::new(EmptyQuery);
    }

    let term_occur = if match_all { Occur::Must } else { Occur::Should };
    let mut per_term: Vec<(Occur, Box<dyn Query>)> = Vec::new();
    for term in terms {
        let mut per_field: Vec<(Occur, Box<dyn Query>)> = Vec::new();
        for field in tri_fields {
            per_field.push((Occur::Should, tri_field_subquery(*field, term)));
        }
        per_term.push((term_occur, Box::new(BooleanQuery::new(per_field))));
    }
    Box::new(BooleanQuery::new(per_term))
}

/// Fuzzy subquery with terms AND-ed (the current default).
pub fn tri_query(tri_fields: &[Field], text: &str) -> Box<dyn Query> {
    tri_query_with(tri_fields, text, true)
}

/// Fuzzy subquery with terms OR-ed — used only for legacy saved searches that
/// were authored before the switch to AND.
pub fn tri_query_any(tri_fields: &[Field], text: &str) -> Box<dyn Query> {
    tri_query_with(tri_fields, text, false)
}

fn word_or_tri_with(
    word: Box<dyn Query>,
    tri_fields: &[Field],
    text: &str,
    match_all: bool,
) -> Box<dyn Query> {
    let tri = tri_query_with(tri_fields, text, match_all);
    Box::new(BooleanQuery::new(vec![
        (Occur::Should, Box::new(BoostQuery::new(word, 3.0))),
        (Occur::Should, Box::new(BoostQuery::new(tri, 1.0))),
    ]))
}

/// Word level (AND) OR trigram (AND).
pub fn word_or_tri(word: Box<dyn Query>, tri_fields: &[Field], text: &str) -> Box<dyn Query> {
    word_or_tri_with(word, tri_fields, text, true)
}

/// Word level (OR) OR trigram (OR) — legacy saved-search semantics.
pub fn word_or_tri_any(
    word: Box<dyn Query>,
    tri_fields: &[Field],
    text: &str,
) -> Box<dyn Query> {
    word_or_tri_with(word, tri_fields, text, false)
}

/// A `QueryParser` for free-text filters: space-separated terms are **AND**-ed,
/// matching how email clients behave (adding a word narrows the result rather
/// than widening it). Terms are still OR-ed across the supplied fields, and
/// explicit `OR`, quoted phrases and `-term` keep working.
pub fn text_parser(index: &Index, fields: Vec<Field>) -> QueryParser {
    let mut parser = QueryParser::for_index(index, fields);
    parser.set_conjunction_by_default();
    parser
}

/// The legacy `QueryParser` behaviour: space-separated terms are **OR**-ed.
pub fn any_term_parser(index: &Index, fields: Vec<Field>) -> QueryParser {
    QueryParser::for_index(index, fields)
}

/// Parse a free-text filter without turning ordinary punctuation into a 400.
///
/// Tantivy's strict parser reads `'`, `:`, an unmatched quote and other
/// grammar characters as query syntax. Users type mail subjects, names and
/// file names, so a name like `Rapport d'activité.pdf`, `O'Brien` or
/// `RE: invoice` must be a search, not an `InvalidParameter` error (#474).
///
/// 1. Parse leniently first. When it reports no problems, keep the full query
///    semantics — quoted phrases, `OR`, `-term` and `field:value` all work.
/// 2. When it does report problems (an unmatched quote, a `:` read as a field
///    that does not exist, a range without a field), retry with the grammar
///    characters replaced by spaces. The tokenizer splits those characters
///    anyway, so the remaining words still describe what the user typed.
///
/// A query that is only punctuation becomes an empty query (matches nothing)
/// rather than an error; the WebUI can then show "no results" honestly.
/// Maximum number of recursive query constructs (`(` groups and `NOT`
/// operators) accepted from a user query.
///
/// Tantivy's query grammar is a recursive-descent parser with no depth limit:
/// each nested `(` group or `NOT` prefix adds stack frames in
/// `leaf`/`leaf_infallible`, and the resulting AST is also walked and dropped
/// recursively. A few kilobytes of `(((…` or `NOT NOT …` therefore overflows
/// the worker thread's stack, which aborts the whole server in Rust. Legitimate
/// mail searches use a handful of groups at most, so anything past this bound
/// is rejected before it reaches the parser.
pub const MAX_QUERY_RECURSION_OPERATORS: usize = 50;

/// Whether `raw` contains more than [`MAX_QUERY_RECURSION_OPERATORS`] `(` or
/// standalone `NOT` tokens.
///
/// Deliberately conservative: `(` and `NOT` inside quotes or escapes are still
/// counted. Over-counting only rejects absurd queries (50+ literal
/// parentheses or NOT words), whereas under-counting would let a crafted query
/// reach the recursive parser through the lenient or sanitized fallback path
/// (which strips quotes and punctuation and can expose `NOT` tokens).
pub fn query_exceeds_recursion_limit(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            count += 1;
        } else if bytes[i..].starts_with(b"NOT") {
            let before_boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let after = i + 3;
            let after_boundary = after >= bytes.len() || !bytes[after].is_ascii_alphanumeric();
            if before_boundary && after_boundary {
                count += 1;
                i = after;
                if count > MAX_QUERY_RECURSION_OPERATORS {
                    return true;
                }
                continue;
            }
        }
        if count > MAX_QUERY_RECURSION_OPERATORS {
            return true;
        }
        i += 1;
    }
    false
}

pub fn parse_user_query(parser: &QueryParser, raw: &str) -> Box<dyn Query> {
    // Reject pathological nesting before handing the text to Tantivy's
    // recursive-descent grammar parser. Returning an empty query keeps the
    // existing "no results" behaviour for unusable input without letting the
    // request abort the process.
    if query_exceeds_recursion_limit(raw) {
        return Box::new(EmptyQuery);
    }
    // A hyphen inside a word (`Re-issue`) is a literal, not the exclude
    // operator; the grammar treats `-` as syntax unless escaped. A leading
    // `-word` keeps its documented exclusion meaning.
    let protected = protect_intra_word_hyphens(raw);
    let (query, errors) = parser.parse_query_lenient(protected.as_ref());
    if errors.is_empty() {
        return query;
    }
    let sanitized = sanitize_query_text(raw);
    if sanitized.is_empty() {
        return Box::new(EmptyQuery);
    }
    parser
        .parse_query(&sanitized)
        .unwrap_or_else(|_| Box::new(EmptyQuery))
}

/// Escape `-` when it joins two parts of a word, leaving the leading exclude
/// operator alone. `Re-issue` becomes `Re\-issue`; `-word` and `(-word)` keep
/// their meaning.
fn protect_intra_word_hyphens(raw: &str) -> std::borrow::Cow<'_, str> {
    if !raw.contains('-') {
        return std::borrow::Cow::Borrowed(raw);
    }
    let mut out = String::with_capacity(raw.len() + 4);
    let mut at_term_start = true;
    for ch in raw.chars() {
        if ch == '-' && !at_term_start {
            out.push('\\');
        }
        out.push(ch);
        at_term_start = ch.is_whitespace() || matches!(ch, '(' | '[' | '{' | '"');
    }
    std::borrow::Cow::Owned(out)
}

/// Replace query-grammar characters with spaces while keeping words intact.
///
/// Also drops `-`: in a fallback the user typed a word, and keeping the
/// exclusion operator would silently remove matches instead of finding them.
fn sanitize_query_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(
            ch,
            '+' | '^' | '`' | ':' | '{' | '}' | '"' | '\'' | '[' | ']' | '(' | ')' | '!' | '\\'
                | '*' | '-'
        ) || ch.is_control()
        {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(text: &str) -> Vec<String> {
        let mut tokenizer = EuroTokenizer::new();
        let mut stream = tokenizer.token_stream(text);
        let mut out = Vec::new();
        while stream.advance() {
            out.push(stream.token().text.clone());
        }
        out
    }

    /// #361 core: a whole subject and a single query term must produce the same
    /// token. Under the old tokenizer the whole string was detected as Danish
    /// (stemmed) while the single word was detected as another language, so the
    /// two tokens differed — this assertion necessarily fails on the old code.
    #[test]
    fn deterministic_across_context() {
        let full = tokens("VS: Sejlerferie i Kroatien med skipper");
        let word = tokens("Sejlerferie");
        assert!(
            full.contains(&"sejlerferie".to_string()),
            "full-text tokens: {full:?}"
        );
        assert!(
            word.contains(&"sejlerferie".to_string()),
            "single-word tokens: {word:?}"
        );
    }

    /// Tokens longer than 40 characters are dropped by RemoveLongFilter.
    #[test]
    fn removes_long_tokens() {
        let long = "a".repeat(41);
        assert!(tokens(&long).is_empty());
    }

    /// Accented characters are normalized by DeunicodeFilter.
    #[test]
    fn deunicode_accents() {
        assert_eq!(tokens("Étoiles"), vec!["etoiles".to_string()]);
    }

    /// Query-side gram computation must match the tri analyzer: window →
    /// lowercase → deunicode for non-ASCII.
    #[test]
    fn trigrams_normalized_like_analyzer() {
        assert!(trigrams("ab").is_empty(), "shorter than 3 chars has no grams");
        assert_eq!(
            trigrams("Kroatiens"),
            vec!["kro", "roa", "oat", "ati", "tie", "ien", "ens"]
        );
        assert_eq!(trigrams("Été"), vec!["ete"]);
    }

    #[test]
    fn recursion_limit_counts_only_grammar_operators() {
        assert!(!query_exceeds_recursion_limit("invoice (paid OR pending)"));
        assert!(!query_exceeds_recursion_limit("NOT paid"));
        assert!(!query_exceeds_recursion_limit(&"NOTIFY ".repeat(100)));
        let at_limit = "NOT ".repeat(MAX_QUERY_RECURSION_OPERATORS);
        assert!(!query_exceeds_recursion_limit(&at_limit));
        let over_not = "NOT ".repeat(MAX_QUERY_RECURSION_OPERATORS + 1);
        assert!(query_exceeds_recursion_limit(&over_not));
        let over_parens = "(".repeat(MAX_QUERY_RECURSION_OPERATORS + 1);
        assert!(query_exceeds_recursion_limit(&over_parens));
        let deep = format!("{}a{}", "(".repeat(2000), ")".repeat(2000));
        assert!(query_exceeds_recursion_limit(&deep));
    }

    /// Regression: deeply nested queries used to overflow the stack inside
    /// Tantivy's recursive-descent query grammar and abort the whole server.
    #[test]
    fn parse_user_query_rejects_pathological_nesting() {
        let mut builder = tantivy::schema::Schema::builder();
        let field = builder.add_text_field("body", tantivy::schema::TEXT);
        let index = Index::create_in_ram(builder.build());
        let parser = QueryParser::for_index(&index, vec![field]);

        let deep_parens = format!("{}a{}", "(".repeat(2000), ")".repeat(2000));
        let _ = parse_user_query(&parser, &deep_parens);
        let repeated_not = format!("{}a", "NOT ".repeat(3000));
        let _ = parse_user_query(&parser, &repeated_not);
        // The sanitized fallback path must also stay bounded.
        let quoted_not = format!("\"{}a", "NOT ".repeat(3000));
        let _ = parse_user_query(&parser, &quoted_not);
        // Ordinary queries still parse.
        let _ = parse_user_query(&parser, "invoice (paid OR pending)");
    }
}
