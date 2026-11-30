use base64::{Engine, engine::general_purpose::STANDARD};
use ih_model::{ShowFile, parse_show};
use roxmltree::Document;
use rtf_parser::{ControlWord, Lexer, Parser, Token};
use serde_json::{Map, json};

#[derive(Debug, thiserror::Error)]
pub enum ProPresenterError {
    #[error("el id de la presentación está vacío")]
    EmptyId,
    #[error("el documento ProPresenter supera 8 MiB")]
    TooLarge,
    #[error("el documento no contiene diapositivas de texto de ProPresenter 4")]
    MissingSlides,
    #[error("el texto de una diapositiva no se pudo leer")]
    InvalidText,
    #[error(transparent)]
    Xml(#[from] roxmltree::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Model(#[from] ih_model::ParseError),
}

/// Importa la letra, el orden y las marcas de diapositivas deshabilitadas de un .pro4.
pub fn propresenter4(id: &str, title: &str, xml: &str) -> Result<ShowFile, ProPresenterError> {
    if id.trim().is_empty() {
        return Err(ProPresenterError::EmptyId);
    }
    if xml.len() > 8 * 1024 * 1024 {
        return Err(ProPresenterError::TooLarge);
    }
    let doc = Document::parse(xml.trim_start_matches('\u{feff}'))?;
    let root = doc.root_element();
    if !root.has_tag_name("RVPresentationDocument") {
        return Err(ProPresenterError::MissingSlides);
    }
    let mut slides = Map::new();
    let mut layout = Vec::new();
    for slide in root
        .children()
        .filter(|node| node.has_tag_name("slides"))
        .flat_map(|node| node.children())
        .filter(|node| node.has_tag_name("RVDisplaySlide"))
    {
        let mut items = Vec::new();
        for element in slide
            .children()
            .filter(|node| node.has_tag_name("displayElements"))
            .flat_map(|node| node.children())
            .filter(|node| node.has_tag_name("RVTextElement"))
        {
            let attribute = |name| {
                element
                    .children()
                    .find(|node| node.attribute("rvXMLIvarName") == Some(name))
                    .and_then(|node| node.text())
            };
            let plain = attribute("PlainText").map(decode_text);
            let rtf = attribute("RTFData").or_else(|| element.attribute("RTFData"));
            let text = match (rtf, plain) {
                (Some(rtf), Some(plain)) => rtf_text(rtf).or(plain)?,
                (Some(rtf), None) => rtf_text(rtf)?,
                (None, Some(plain)) => plain?,
                (None, None) => continue,
            };
            let lines: Vec<_> = text
                .trim()
                .lines()
                .map(|line| json!({"text": [{"value": line}]}))
                .collect();
            if !lines.is_empty() {
                items.push(json!({"lines": lines}));
            }
        }
        if items.is_empty() {
            continue;
        }
        let slide_id = format!("slide-{}", layout.len() + 1);
        let disabled = slide.attribute("enabled") == Some("false");
        layout.push(json!({"id": slide_id, "disabled": disabled}));
        slides.insert(
            slide_id,
            json!({"group": slide.attribute("name").unwrap_or_default(), "items": items}),
        );
    }
    if layout.is_empty() {
        return Err(ProPresenterError::MissingSlides);
    }
    let show = json!([id, {
        "name": title, "settings": {"activeLayout": "default"}, "slides": slides,
        "layouts": {"default": {"name": "Default", "slides": layout}}
    }]);
    Ok(parse_show(&serde_json::to_vec(&show)?)?)
}

fn decode_text(base64: &str) -> Result<String, ProPresenterError> {
    let encoded: Vec<_> = base64
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| ProPresenterError::InvalidText)?;
    String::from_utf8(bytes).map_err(|_| ProPresenterError::InvalidText)
}

fn rtf_text(base64: &str) -> Result<String, ProPresenterError> {
    let source = decode_text(base64)?;
    if !source.starts_with("{\\rtf") {
        return Err(ProPresenterError::InvalidText);
    }
    let mut tokens = Lexer::scan(source.trim_end()).map_err(|_| ProPresenterError::InvalidText)?;
    // The RTF library drops paragraph markers in plain-text output.
    for token in &mut tokens {
        if let Token::ControlSymbol((word @ ControlWord::Par, _)) = token {
            *word = ControlWord::Line;
        }
    }
    Parser::new(tokens)
        .parse()
        .map(|document| document.get_text())
        .map_err(|_| ProPresenterError::InvalidText)
}
