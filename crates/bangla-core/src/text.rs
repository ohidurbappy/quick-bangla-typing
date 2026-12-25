//! Splitting running text into what the language model sees. The trainer and
//! the engine share this, so contexts mean the same thing to both.

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Token<'a> {
    Word(&'a str),
    Number,
    /// Letters of another script.
    Foreign,
    /// End of a sentence or line.
    Stop,
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || ('০'..='৯').contains(&c)
}

pub fn is_bangla(c: char) -> bool {
    ('\u{0981}'..='\u{09E3}').contains(&c) || c == '\u{200D}'
}

/// Spaces, commas, quotes and other punctuation are skipped.
pub fn tokens(text: &str) -> impl Iterator<Item = Token<'_>> {
    let mut rest = text;
    std::iter::from_fn(move || loop {
        let c = rest.chars().next()?;
        let run = |f: &dyn Fn(char) -> bool| rest.find(|c| !f(c)).unwrap_or(rest.len());
        let (len, token) = if is_bangla(c) {
            let n = run(&is_bangla);
            (n, Some(Token::Word(&rest[..n])))
        } else if is_digit(c) {
            (run(&|c| is_digit(c) || c == '.' || c == ','), Some(Token::Number))
        } else if matches!(c, '।' | '?' | '!' | '\n' | '॥') {
            (c.len_utf8(), Some(Token::Stop))
        } else if c.is_alphabetic() {
            (run(&|c| c.is_alphabetic() && !is_bangla(c)), Some(Token::Foreign))
        } else {
            (c.len_utf8(), None)
        };
        rest = &rest[len..];
        if token.is_some() {
            return token;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{Token::*, *};

    #[test]
    fn splits() {
        let t: Vec<_> = tokens("আমি, ৩টি app কিনেছি। হ্যাঁ").collect();
        assert_eq!(t, [Word("আমি"), Number, Word("টি"), Foreign, Word("কিনেছি"), Stop, Word("হ্যাঁ")]);
    }
}
