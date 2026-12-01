use rtf_parser::{ControlWord, Lexer, Parser, Token};

pub(crate) const SLIDE_SEPARATOR: char = '\u{001e}';

pub(crate) fn read(source: &str, easyworship: bool) -> Option<String> {
    let source = source.trim();
    if !source.starts_with("{\\rtf") {
        return None;
    }
    let mut tokens = Lexer::scan(source).ok()?;
    for token in &mut tokens {
        match token {
            // The RTF library drops paragraph markers in plain-text output.
            Token::ControlSymbol((word @ ControlWord::Par, _)) => *word = ControlWord::Line,
            Token::ControlSymbol((ControlWord::Unknown("\\sdslidemarker"), _)) if easyworship => {
                *token = Token::PlainText("\u{001e}");
            }
            _ => {}
        }
    }
    Some(Parser::new(tokens).parse().ok()?.get_text())
}
