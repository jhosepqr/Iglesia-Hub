//! Modelo de los archivos de FreeShow (GPL-3.0, ChurchApps / Vassbo).
//!
//! `.show`, `.fsb`, proyectos, salidas, escenario, ajustes, overlays,
//! templates, temas y eventos. Las claves que este modelo no nombra vuelven
//! a salir en `extra`. Hay un solo [`Lenient`]: el de este crate. El parser
//! no toca el disco.
//!
//! `serde_json` entra con `preserve_order`, `float_roundtrip` y `raw_value`.
//! `arbitrary_precision` queda apagada: con `flatten` rompe números. El caso
//! que lo demuestra vive en `ih-serde-regression`, no acá.

#![forbid(unsafe_code)]

mod bible;
mod diag;
mod error;
mod event;
mod js_format;
mod json_value;
mod lenient;
mod output;
mod overlay;
mod parse;
mod playback;
mod presence;
mod project;
mod semantic;
mod settings;
mod show;
mod stage;
mod template;

pub use bible::{Bible, BibleFile, Book, Chapter, Verse, parse_bible, write_bible};
pub use diag::{CollectDiagnostics, Diagnostic, DiagnosticKind, Parsed};
pub use error::ParseError;
pub use event::{Event, EventFile, RepeatData, parse_events, write_events};
pub use indexmap::IndexMap;
pub use json_value::JsonValue;
pub use lenient::{Lenient, Open, OpenAny, OpenList, OpenMap, U64Field};
pub use output::{
    Blending, Bounds, Cropping, OutData, Output, RtmpData, RtmpDestination, WebrtcData,
};
pub use overlay::{Overlay, OverlayFile, parse_overlays, write_overlays};
pub use parse::{
    CompatShow, CompatWarning, FsbFile, ShowFile, parse_fsb, parse_show, parse_show_compat,
    parse_show_parsed, write_show,
};
pub use presence::Presence;
pub use project::{Folder, Project, ProjectFile, ProjectItem, parse_projects, write_projects};
pub use semantic::semantic_eq;
pub use settings::{
    Category, Drawer, Group, Ports, ResizedPanels, Scripture, ScriptureSettings, Settings,
    SyncedSettings, Theme, ThemeFile, ThemeFont, Timer, Variable, parse_settings,
    parse_synced_settings, parse_themes, write_settings, write_synced_settings, write_themes,
};
pub use show::{
    Chord, ChordStyle, CustomFont, Item, Layout, Line, Media, Meta, Metadata, Reference,
    Resolution, Show, ShowSettings, Slide, SlideData, SlideSettings, TextRun, Timestamps,
};
pub use stage::{
    StageChords, StageFile, StageItem, StageLayout, StageSettings, parse_stage, write_stage,
};
pub use template::{
    Template, TemplateFile, TemplateSettings, TemplateStyleOverride, parse_templates,
    write_templates,
};

/// Unidades UTF-16 de `text`.
///
/// `chords[].pos` es un offset en estas unidades (índice de string de
/// JavaScript), no un índice de `char` ni de grapheme. Un emoji en el medio
/// desplaza `pos` dos unidades.
#[must_use]
pub fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

pub use playback::{playback_slides, slide_lines};
