//! The text of a V2 policy's expressions, rewritten for V3 without parsing them: a
//! scanner that knows `FHIRPath`'s string literals, delimited identifiers and comments,
//! so a rewrite never reaches inside one.

/// What a V2 expression reads that V3 names differently.
pub(super) struct Rewrite<'a> {
    /// The V2 attributes that run a search. V2 gave them the search's Bundle, V3 gives
    /// them its resources.
    pub searches: &'a [&'a str],
}

/// The `FHIRPath` operators that bind more loosely than `+` and `&`, written as words.
const LOOSER_WORDS: &[&str] = &["is", "as", "in", "contains", "and", "or", "xor", "implies"];

impl Rewrite<'_> {
    /// `expression` as V3 reads it: `%user.id` is `%principal.user`, and of a search
    /// attribute `%x`, `%x.entry.resource` and `%x.entry` are `%x`.
    pub(super) fn expression(&self, expression: &str) -> String {
        let mut out = String::with_capacity(expression.len());
        let mut rest = expression;
        while let Some(c) = rest.chars().next() {
            if let Some(skipped) = opaque(rest) {
                out.push_str(&rest[..skipped]);
                rest = &rest[skipped..];
            } else if c == '%' {
                let name_end = 1 + identifier_len(&rest[1..]);
                let name = &rest[1..name_end];
                let after = &rest[name_end..];
                let (replacement, consumed) = self.variable(name, after);
                out.push('%');
                out.push_str(replacement);
                rest = &after[consumed..];
            } else {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        out
    }

    /// What `%name` followed by `after` becomes, and how much of `after` that takes.
    fn variable<'n>(&self, name: &'n str, after: &str) -> (&'n str, usize) {
        if name == "user"
            && let Some(taken) = member(after, ".id")
        {
            return ("principal.user", taken);
        }
        if self.searches.contains(&name) {
            for members in [".entry.resource", ".entry"] {
                if let Some(taken) = member(after, members) {
                    return (name, taken);
                }
            }
        }
        (name, 0)
    }

    /// The `{{ }}` expressions of the x-fhir-query `query`, rewritten. A `{{` that is not
    /// closed is left as written, for parsing to report.
    pub(super) fn query(&self, query: &str) -> String {
        let mut out = String::with_capacity(query.len());
        let mut rest = query;
        while let Some(open) = rest.find("{{") {
            let Some(close) = rest[open + 2..].find("}}") else {
                break;
            };
            let expression = &rest[open + 2..open + 2 + close];
            out.push_str(&rest[..open + 2]);
            out.push_str(&self.expression(expression));
            out.push_str("}}");
            rest = &rest[open + 2 + close + 2..];
        }
        out.push_str(rest);
        out
    }
}

/// How much of `after` is `members` (`.entry.resource`), when the next character does not
/// carry the last name on (`.entry.resourceType` is not `.entry.resource`).
fn member(after: &str, members: &str) -> Option<usize> {
    let rest = after.strip_prefix(members)?;
    (!rest.starts_with(is_identifier_char)).then_some(members.len())
}

fn is_identifier_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The length of the identifier `text` starts with; 0 when it starts with none.
fn identifier_len(text: &str) -> usize {
    if !text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        return 0;
    }
    text.find(|c: char| !is_identifier_char(c))
        .unwrap_or(text.len())
}

/// The length of the string literal, delimited identifier or comment `text` starts with,
/// to its end or the end of `text`. `None` when it starts with none of them.
fn opaque(text: &str) -> Option<usize> {
    match text.chars().next()? {
        quote @ ('\'' | '`') => Some(quoted(text, quote).unwrap_or(text.len())),
        '/' if text.starts_with("//") => Some(text.find('\n').unwrap_or(text.len())),
        '/' if text.starts_with("/*") => {
            Some(text[2..].find("*/").map_or(text.len(), |end| end + 4))
        }
        _ => None,
    }
}

/// The length of the `quote`-delimited text `text` starts with, both quotes included;
/// `None` when it is not closed.
fn quoted(text: &str, quote: char) -> Option<usize> {
    let mut escaped = false;
    for (at, c) in text.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            c if c == quote => return Some(at + c.len_utf8()),
            _ => {}
        }
    }
    None
}

/// A V2 search's parameters, written as a `FHIRPath` expression that makes the query
/// string, as an x-fhir-query: the expression must be string literals and other terms
/// joined by `+` or `&`, so the literals are the query's text and each term an
/// expression in it. `'subject=Patient/' + %principal.user` is
/// `subject=Patient/{{%principal.user}}`.
///
/// # Errors
///
/// The expression is anything else: an operator binding more loosely than `+` sits
/// outside parentheses, a term is empty, or a literal holds `{{` or `}}`.
pub(super) fn concatenation_query(expression: &str) -> Result<String, String> {
    let refuse = |why: &str| {
        Err(format!(
            "'{expression}' {why}; write the query as x-fhir-query, or as string literals \
             and terms joined by '+'"
        ))
    };
    let mut terms = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let mut previous = None;
    let mut at = 0;
    while at < expression.len() {
        let rest = &expression[at..];
        if let Some(skipped) = opaque(rest) {
            at += skipped;
            previous = Some('\'');
            continue;
        }
        let c = rest.chars().next().unwrap_or_default();
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            '+' | '&' if depth == 0 => {
                terms.push(&expression[start..at]);
                start = at + 1;
            }
            '-' | '=' | '!' | '~' | '<' | '>' | '|' if depth == 0 => {
                return refuse(&format!("has '{c}' outside parentheses"));
            }
            _ if depth == 0 && identifier_len(rest) > 0 => {
                let word = &rest[..identifier_len(rest)];
                if LOOSER_WORDS.contains(&word) && !matches!(previous, Some('.' | '%')) {
                    return refuse(&format!("has '{word}' outside parentheses"));
                }
                at += word.len();
                previous = word.chars().last();
                continue;
            }
            _ => {}
        }
        if !c.is_whitespace() {
            previous = Some(c);
        }
        at += c.len_utf8();
    }
    terms.push(&expression[start..]);

    let mut query = String::new();
    for term in terms {
        let term = term.trim();
        if term.is_empty() {
            return refuse("has an empty term");
        }
        match string_literal(term) {
            Some(text) if text.contains("{{") || text.contains("}}") => {
                return refuse("has '{{' or '}}' in a literal");
            }
            Some(text) => query.push_str(&text),
            None => {
                query.push_str("{{");
                query.push_str(term);
                query.push_str("}}");
            }
        }
    }
    Ok(query)
}

/// The text of `term` when it is one `FHIRPath` string literal and nothing else, its
/// escapes resolved.
pub(super) fn string_literal(term: &str) -> Option<String> {
    if !term.starts_with('\'') || quoted(term, '\'') != Some(term.len()) {
        return None;
    }
    let body = &term[1..term.len() - 1];
    let mut text = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        match chars.next()? {
            'f' => text.push('\u{c}'),
            'n' => text.push('\n'),
            'r' => text.push('\r'),
            't' => text.push('\t'),
            'u' => {
                let hex: String = chars.by_ref().take(4).collect();
                text.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
            }
            escaped => text.push(escaped),
        }
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewrite(expression: &str) -> String {
        Rewrite {
            searches: &["teams"],
        }
        .expression(expression)
    }

    #[test]
    fn user_id_is_the_principals_user() {
        assert_eq!(
            rewrite("%target.subject.reference = 'Patient/' + %user.id"),
            "%target.subject.reference = 'Patient/' + %principal.user"
        );
        // Not a member access of `%user`, and not inside a literal or comment.
        assert_eq!(rewrite("%user.identifier"), "%user.identifier");
        assert_eq!(rewrite("'%user.id' = %x"), "'%user.id' = %x");
        assert_eq!(rewrite("true // %user.id"), "true // %user.id");
        assert_eq!(rewrite("%`user`.id"), "%`user`.id");
    }

    #[test]
    fn a_search_attributes_bundle_is_its_resources() {
        assert_eq!(
            rewrite("%teams.entry.resource.where(status = 'active').exists()"),
            "%teams.where(status = 'active').exists()"
        );
        assert_eq!(rewrite("%teams.entry.count() > 0"), "%teams.count() > 0");
        assert_eq!(rewrite("%teams.entryway"), "%teams.entryway");
        assert_eq!(rewrite("%other.entry.resource"), "%other.entry.resource");
    }

    #[test]
    fn a_query_rewrites_its_expressions_only() {
        let rewrite = Rewrite { searches: &[] };
        assert_eq!(
            rewrite.query("subject=Patient/{{ %user.id }}&_tag=%user.id"),
            "subject=Patient/{{ %principal.user }}&_tag=%user.id"
        );
        assert_eq!(rewrite.query("a={{%user.id"), "a={{%user.id");
    }

    #[test]
    fn a_concatenation_is_a_query() {
        assert_eq!(
            concatenation_query("'subject=Patient/' + %principal.user + '&status=final'"),
            Ok("subject=Patient/{{%principal.user}}&status=final".to_string())
        );
        assert_eq!(
            concatenation_query("'name=' & %request.resource.name.first().family"),
            Ok("name={{%request.resource.name.first().family}}".to_string())
        );
        assert_eq!(
            concatenation_query("'code=a\\'b'"),
            Ok("code=a'b".to_string())
        );
        // A `+` inside parentheses or a literal is the term's own.
        assert_eq!(
            concatenation_query("'n=' + (%a + 'x') + 'b+c'"),
            Ok("n={{(%a + 'x')}}b+c".to_string())
        );
        // Members named like operators are not operators.
        assert_eq!(
            concatenation_query("'a=' + %x.contains('y').toString()"),
            Ok("a={{%x.contains('y').toString()}}".to_string())
        );
    }

    #[test]
    fn anything_else_is_not_a_query() {
        for expression in [
            "'a=' + %x = 'y'",
            "'a=' + %x - 1",
            "'a=' + %x and true",
            "'a=' + ",
            "'a={{%x}}'",
            "%x | %y",
        ] {
            assert!(
                concatenation_query(expression).is_err(),
                "{expression} is refused"
            );
        }
    }

    #[test]
    fn string_literals_resolve_their_escapes() {
        assert_eq!(string_literal("'Patient'"), Some("Patient".to_string()));
        assert_eq!(string_literal("'a\\u0041\\n'"), Some("aA\n".to_string()));
        assert_eq!(string_literal("'a' + 'b'"), None);
        assert_eq!(string_literal("%x"), None);
    }
}
