//! Espejo mínimo de los tipos de `ih_model`. Este prototipo no depende de
//! ese crate. Se reemplazan por `ih_model::*` cuando se conecte el motor.
//! Los valores `Raw` y `Lenient` no hacen falta para mostrar el título y el
//! texto de cada diapositiva.
//!
//! En el modelo, `slides` es un `IndexMap` (orden de inserción) y el orden
//! de reproducción lo marca `Layout.slides`. Acá el `Vec` conserva ese
//! orden de inserción.

/// Show de prueba. El id de archivo, en el modelo, vive en el sobre y no acá.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Show {
    pub name: String,
    pub meta: Meta,
    pub slides: Vec<Slide>,
    pub layouts: Vec<Layout>,
}

/// Metadatos visibles. En el modelo hay más campos (`artist`, `CCLI`, …).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Meta {
    pub title: String,
    pub artist: String,
}

/// Diapositiva. `group` es el rótulo (verso, estribillo, aviso).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slide {
    pub id: String,
    pub group: String,
    pub items: Vec<Item>,
}

/// Ítem de una diapositiva. El mock solo guarda líneas de texto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub lines: Vec<Line>,
}

/// Línea. Cada [`TextRun`] es un tramo, como en el modelo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: Vec<TextRun>,
}

/// Tramo de texto. En el modelo el campo es `value`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRun {
    pub value: String,
}

/// Layout. El primero con diapositivas define el orden de reproducción.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub id: String,
    pub name: String,
    pub slides: Vec<SlideData>,
}

/// Referencia a una diapositiva dentro de un [`Layout`], como `SlideData`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideData {
    pub id: String,
}

impl Show {
    /// Título que ve el operador. Si `meta.title` está vacío, usa `name`.
    #[must_use]
    pub fn title(&self) -> &str {
        if self.meta.title.is_empty() {
            self.name.as_str()
        } else {
            self.meta.title.as_str()
        }
    }

    /// Diapositivas en el orden del primer layout con slides, no de
    /// `settings.activeLayout`. Sin layout, el orden del vec. Un id que no
    /// está en `slides` se saltea. BUGS.md M14.
    #[must_use]
    pub fn playback(&self) -> Vec<&Slide> {
        let Some(layout) = self.layouts.iter().find(|layout| !layout.slides.is_empty()) else {
            return self.slides.iter().collect();
        };
        layout
            .slides
            .iter()
            .filter_map(|data| self.slides.iter().find(|slide| slide.id == data.id))
            .collect()
    }
}

impl Slide {
    /// Texto visible, una entrada por línea, uniendo los tramos. Una línea
    /// vacía se descarta. BUGS.md M15.
    #[must_use]
    pub fn plain_lines(&self) -> Vec<String> {
        self.items
            .iter()
            .flat_map(|item| item.lines.iter())
            .map(|line| {
                line.text
                    .iter()
                    .map(|run| run.value.as_str())
                    .collect::<String>()
            })
            .filter(|line| !line.is_empty())
            .collect()
    }
}

/// Seis shows de prueba. Letras propias, con tildes y eñe. No son canciones
/// publicadas ni un versículo de una biblia editada.
#[must_use]
pub fn demo_shows() -> Vec<Show> {
    vec![
        show(
            "bienvenida",
            "Bienvenida",
            "Comunidad del prototipo",
            vec![
                slide(
                    "bienvenida-1",
                    "Entrada",
                    &["Qué bueno que llegaste", "Hoy hay lugar para vos"],
                ),
                slide(
                    "bienvenida-2",
                    "Inicio",
                    &["El culto ya empieza", "Quedate, también hay silencio"],
                ),
            ],
        ),
        show(
            "manana",
            "Mañana de luz",
            "Letra de prueba",
            vec![
                slide(
                    "manana-verso",
                    "Verso",
                    &[
                        "Señor, en la mañana te nombro",
                        "con la voz chiquita del niño",
                    ],
                ),
                slide(
                    "manana-estribillo",
                    "Estribillo",
                    &["Tu señal queda en el año", "y el corazón se aquieta"],
                ),
                slide(
                    "manana-puente",
                    "Puente",
                    &["No hace falta gritar", "alcanza con estar"],
                ),
            ],
        ),
        show(
            "semilla",
            "Semilla (paráfrasis de prueba)",
            "No es un texto publicado",
            vec![
                slide(
                    "semilla-1",
                    "Paráfrasis",
                    &[
                        "Alguien salió a tirar semilla",
                        "en el camino, entre piedras y en tierra buena",
                    ],
                ),
                slide(
                    "semilla-2",
                    "Paráfrasis",
                    &["La de la tierra buena creció", "y dio una cosecha grande"],
                ),
            ],
        ),
        show(
            "avisos",
            "Avisos del domingo",
            "",
            vec![
                slide(
                    "avisos-1",
                    "Coro",
                    &["El miércoles ensaya el coro, a las 19"],
                ),
                slide(
                    "avisos-2",
                    "Niños",
                    &["Los niños pasan a la sala de al lado"],
                ),
                slide(
                    "avisos-3",
                    "Jóvenes",
                    &["El sábado nos vemos en la reunión de jóvenes"],
                ),
            ],
        ),
        show(
            "oracion",
            "Oración de cierre",
            "",
            vec![
                slide("oracion-1", "Gracias", &["Gracias por este día"]),
                slide("oracion-2", "Envío", &["Acompañanos en la semana", "Amén"]),
            ],
        ),
        show(
            "ninos",
            "Canción de los niños",
            "Letra de prueba",
            vec![
                slide(
                    "ninos-1",
                    "Estrofa",
                    &["Los niños levantan la mano", "y cuentan hasta tres"],
                ),
                slide(
                    "ninos-2",
                    "Estrofa",
                    &["Una canción pequeña", "para empezar el año"],
                ),
            ],
        ),
    ]
}

pub(crate) fn show(name: &str, title: &str, artist: &str, slides: Vec<Slide>) -> Show {
    let layout_slides = slides
        .iter()
        .map(|slide| SlideData {
            id: slide.id.clone(),
        })
        .collect();
    Show {
        name: name.to_string(),
        meta: Meta {
            title: title.to_string(),
            artist: artist.to_string(),
        },
        layouts: vec![Layout {
            id: format!("{name}-principal"),
            name: "Principal".to_string(),
            slides: layout_slides,
        }],
        slides,
    }
}

pub(crate) fn slide(id: &str, group: &str, lines: &[&str]) -> Slide {
    Slide {
        id: id.to_string(),
        group: group.to_string(),
        items: vec![Item {
            lines: lines
                .iter()
                .map(|text| Line {
                    text: vec![TextRun {
                        value: (*text).to_string(),
                    }],
                })
                .collect(),
        }],
    }
}
