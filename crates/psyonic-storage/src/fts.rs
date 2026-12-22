//! Safe `FTS5` query builder for instant prefix search.

/// Converts arbitrary user input into a safe `SQLite` `FTS5` prefix `MATCH` expression.
///
/// Extracts contiguous Unicode alphanumeric tokens and wraps each as `"<token>"*`. All `FTS5`
/// operators and punctuation (`"`, `*`, `:`, `^`, `(`, `)`, `-`, `+`) are stripped so malformed
/// user queries can never trigger `FTS5` syntax errors.
///
/// Returns `None` when the input contains no searchable alphanumeric characters.
#[must_use]
pub fn build_fts5_prefix_query(raw: &str) -> Option<String> {
    let mut terms = Vec::new();
    let mut current = String::new();

    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            current.push(ch);
        } else if !current.is_empty() {
            terms.push(format!("\"{}\"*", std::mem::take(&mut current)));
        }
    }

    if !current.is_empty() {
        terms.push(format!("\"{current}\"*"));
    }

    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_multi_word_prefix_query() {
        assert_eq!(
            build_fts5_prefix_query("boards canada"),
            Some(String::from("\"boards\"* \"canada\"*"))
        );
    }

    #[test]
    fn strips_fts5_syntax_and_punctuation() {
        assert_eq!(
            build_fts5_prefix_query("\"OR\" (foo:bar) -baz* ^2"),
            Some(String::from("\"OR\"* \"foo\"* \"bar\"* \"baz\"* \"2\"*"))
        );
    }

    #[test]
    fn preserves_unicode_and_diacritics() {
        assert_eq!(
            build_fts5_prefix_query("Café del Mar"),
            Some(String::from("\"Café\"* \"del\"* \"Mar\"*"))
        );
    }

    #[test]
    fn returns_none_for_empty_or_punctuation_only_input() {
        assert_eq!(build_fts5_prefix_query(""), None);
        assert_eq!(build_fts5_prefix_query("   *** :() - \"\"  "), None);
    }
}
