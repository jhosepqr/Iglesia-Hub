//! Tipos con los nombres de `ih-model` que la UI necesita para el spike.
//! No parsean JSON ni reemplazan el crate de la Etapa 1.
#![forbid(unsafe_code)]

/// Canción o presentación. En FreeShow es `Show` (`src/types/Show.ts`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Show {
    pub id: String,
    pub name: String,
    pub slides: Vec<Slide>,
}

/// Una diapositiva. En FreeShow es `Slide`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slide {
    pub id: String,
    pub group: Option<String>,
    pub items: Vec<Item>,
}

/// Bloque dentro del slide. En FreeShow es `Item`; acá solo guardamos el texto.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub text: String,
}

/// Biblia cargada. En FreeShow el archivo es `.fsb`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bible {
    pub id: String,
    pub name: String,
    pub abbreviation: String,
}

/// Orden del culto. En FreeShow es `Project` (`src/types/Projects.ts`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub show_ids: Vec<String>,
}

/// Salida lógica, no la ventana. En FreeShow es `Output` (`src/types/Output.ts`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub connected: bool,
    pub displaced: bool,
    pub kind: OutputKind,
}

/// A quién va la salida.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputKind {
    Audience,
    Stage,
}

/// Layout de escenario. En FreeShow es el documento de `src/types/Stage.ts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    pub id: String,
    pub name: String,
    pub output_id: Option<String>,
}
