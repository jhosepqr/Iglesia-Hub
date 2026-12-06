//! Referencias de FreeShow. Véase el mapa del port en BIBLE-READ.md.

use std::{fmt::Write as _, str::FromStr};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerseId {
    id: f64,
    subverse: Option<u64>,
    end_number: Option<f64>,
}

impl VerseId {
    pub fn id(self) -> f64 {
        self.id
    }

    pub fn subverse(self) -> Option<u64> {
        self.subverse
    }

    pub fn end_number(self) -> Option<f64> {
        self.end_number
    }

    fn end(self) -> f64 {
        self.end_number.unwrap_or(self.id)
    }

    pub(crate) fn selects(self, stored: Self) -> bool {
        self.id <= stored.end()
            && stored.id <= self.end()
            && match (self.subverse, stored.subverse) {
                (Some(selected), Some(part)) => self.id != stored.id || selected == part,
                _ => true,
            }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("referencia inválida: {0}")]
pub struct ReferenceError(pub String);

fn positive_integer(text: &str) -> Option<u64> {
    text.parse::<u64>()
        .ok()
        .filter(|n| *n > 0 && text.bytes().all(|byte| byte.is_ascii_digit()))
}

fn verse_number(text: &str) -> Option<f64> {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|c| c.is_ascii_digit());
    let valid = match text.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(text),
    };
    text.parse::<f64>()
        .ok()
        .filter(|number| valid && number.is_finite())
}

impl FromStr for VerseId {
    type Err = ReferenceError;

    // scripture.ts:1431, getVerseIdParts.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || ReferenceError(text.to_owned());
        let (start, end_number) = match text.split_once('-') {
            Some((start, end)) => (start, Some(verse_number(end).ok_or_else(invalid)?)),
            None => (text, None),
        };
        let (base, subverse) = match start.split_once('_') {
            Some((base, part)) => (base, Some(positive_integer(part).ok_or_else(invalid)?)),
            None => (start, None),
        };
        let id = verse_number(base).ok_or_else(invalid)?;
        if end_number.is_some_and(|end| end < id) {
            return Err(invalid());
        }
        Ok(Self {
            id,
            subverse,
            end_number,
        })
    }
}

#[derive(Clone, Copy)]
struct Segment {
    chapter: Option<u64>,
    start: f64,
    end: f64,
}

fn parse_token(
    input: &str,
    chapter: Option<u64>,
) -> Result<(Option<u64>, VerseId), ReferenceError> {
    if let Some((prefix, verse)) = input.split_once(':') {
        let chapter = positive_integer(prefix).ok_or_else(|| ReferenceError(input.to_owned()))?;
        return Ok((Some(chapter), verse.parse()?));
    }
    Ok((chapter, input.parse()?))
}

fn segment(chapter: Option<u64>, verse: VerseId) -> Segment {
    Segment {
        chapter,
        start: verse.id,
        end: verse.end(),
    }
}

fn format_segments(mut parts: Vec<Segment>) -> String {
    parts.retain(|part| part.start != 0.0);
    parts.sort_by(|left, right| {
        left.chapter
            .cmp(&right.chapter)
            .then(left.start.total_cmp(&right.start))
    });
    let mut segments: Vec<Segment> = Vec::new();
    for part in parts {
        if let Some(last) = segments.last_mut()
            && last.chapter == part.chapter
            && part.start <= last.end + 1.0
        {
            last.end = last.end.max(part.end);
        } else {
            segments.push(part);
        }
    }

    let mut text = String::new();
    let mut previous = None;
    for part in segments {
        if previous == Some(part.chapter) {
            text.push('+');
        } else {
            if previous.is_some() {
                text.push_str(" ; ");
            }
            if let Some(chapter) = part.chapter {
                let _ = write!(text, "{chapter}:");
            }
        }
        let _ = write!(text, "{}", part.start);
        if part.start != part.end {
            let _ = write!(text, "-{}", part.end);
        }
        previous = Some(part.chapter);
    }
    text
}

/// Ordena y agrupa versículos. Los sufijos de subversículo no salen en la etiqueta.
/// Omite tokens inválidos, como scripture.ts:421, joinRange.
pub fn join_range(verses: &[&str]) -> Result<String, ReferenceError> {
    let mut parts = Vec::with_capacity(verses.len());
    for verse in verses {
        if let Ok((chapter, verse)) = parse_token(verse, None) {
            parts.push(segment(chapter, verse));
        }
    }
    Ok(format_segments(parts))
}

/// Agrupa la selección por capítulo. Un prefijo explícito conserva su capítulo.
/// scripture.ts:532, buildFullReferenceRange.
pub fn build_full_reference_range(selections: &[(u64, &[&str])]) -> Result<String, ReferenceError> {
    let mut parts = Vec::new();
    for &(chapter, verses) in selections {
        if chapter == 0 {
            return Err(ReferenceError(chapter.to_string()));
        }
        for verse in verses {
            if let Ok((chapter, verse)) = parse_token(verse, Some(chapter)) {
                parts.push(segment(chapter, verse));
            }
        }
    }
    Ok(format_segments(parts))
}

/// Etiqueta con los nombres únicos de las traducciones y la selección de la
/// primera. scripture.ts:1974, getReferenceText.
pub fn get_reference_text(
    books: &[&str],
    selections: &[(u64, &[&str])],
) -> Result<String, ReferenceError> {
    let mut names = Vec::new();
    for &book in books {
        if !book.is_empty() && !names.contains(&book) {
            names.push(book);
        }
    }
    let range = build_full_reference_range(selections)?;
    let label = if range.is_empty() {
        selections
            .first()
            .map_or_else(String::new, |(chapter, _)| chapter.to_string())
    } else {
        range
    };
    Ok(format!("{} {label}", names.join(" / ")).trim().to_owned())
}

/// Una selección de capítulo para buscar, con grupos de versículos opcionales.
pub(crate) fn parse_selection(input: &str) -> Result<(u64, Vec<VerseId>), ReferenceError> {
    let (chapter, groups) = input.split_once(':').unwrap_or((input, ""));
    let chapter =
        positive_integer(chapter.trim()).ok_or_else(|| ReferenceError(input.to_owned()))?;
    let mut verses = Vec::new();
    if !groups.is_empty() || input.contains(':') {
        for group in groups.split('+') {
            verses.push(group.trim().parse()?);
        }
    }
    Ok((chapter, verses))
}
