//! Estado local de la consola.
//!
//! No habla con el motor. Un click elige la previa, «Mandar a programa»
//! copia esa previa, y las flechas se mueven solo dentro del show elegido.

use crate::mock::{Show, demo_shows};

/// Show y diapositiva elegidos. Los índices siguen el orden de [`Show::playback`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub show: usize,
    pub slide: usize,
}

/// Lo que un monitor tiene que pintar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Monitor {
    /// Todavía no hay previa.
    Empty,
    /// Programa en negro, después de limpiar o antes del primer envío.
    Black,
    /// Una diapositiva del show.
    Slide {
        title: String,
        group: String,
        lines: Vec<String>,
        /// Índice dentro de [`Show::playback`], desde cero.
        index: usize,
        count: usize,
    },
}

/// Previa, programa y el catálogo de shows de mentira.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleState {
    shows: Vec<Show>,
    preview: Option<Slot>,
    program: Option<Slot>,
}

impl ConsoleState {
    #[must_use]
    pub fn new(shows: Vec<Show>) -> Self {
        Self {
            shows,
            preview: None,
            program: None,
        }
    }

    #[must_use]
    pub fn demo() -> Self {
        Self::new(demo_shows())
    }

    #[must_use]
    pub fn shows(&self) -> &[Show] {
        &self.shows
    }

    #[must_use]
    pub fn preview_slot(&self) -> Option<Slot> {
        self.preview
    }

    #[must_use]
    pub fn program_slot(&self) -> Option<Slot> {
        self.program
    }

    #[must_use]
    pub fn preview_monitor(&self) -> Monitor {
        paint(&self.shows, self.preview, false)
    }

    #[must_use]
    pub fn program_monitor(&self) -> Monitor {
        paint(&self.shows, self.program, true)
    }

    /// Pone el show en la previa, en la primera diapositiva.
    ///
    /// Si ya era la previa, deja la diapositiva donde estaba.
    /// Un índice fuera de rango no cambia nada.
    pub fn select(&mut self, show: usize) -> bool {
        if show >= self.shows.len() {
            return false;
        }
        if self.preview.is_some_and(|slot| slot.show == show) {
            return true;
        }
        self.preview = Some(Slot { show, slide: 0 });
        true
    }

    /// Copia la previa al programa. Sin previa, el programa queda igual.
    pub fn take(&mut self) -> bool {
        let Some(preview) = self.preview else {
            return false;
        };
        self.program = Some(preview);
        true
    }

    /// Programa en negro. La previa no se toca.
    pub fn clear(&mut self) {
        self.program = None;
    }

    /// Click doble: elige el show y lo manda al programa.
    pub fn send(&mut self, show: usize) -> bool {
        if !self.select(show) {
            return false;
        }
        self.take()
    }

    /// Diapositiva siguiente de la previa. En la última, no se mueve.
    pub fn preview_next(&mut self) -> bool {
        self.step(1)
    }

    /// Diapositiva anterior de la previa. En la primera, no se mueve.
    pub fn preview_prev(&mut self) -> bool {
        self.step(-1)
    }

    fn step(&mut self, delta: i32) -> bool {
        let Some(slot) = self.preview else {
            return false;
        };
        let Some(show) = self.shows.get(slot.show) else {
            return false;
        };
        let count = show.playback().len();
        if count == 0 {
            return false;
        }
        let next = i64::from(delta) + i64::try_from(slot.slide).unwrap_or(i64::MAX);
        if next < 0 || next >= i64::try_from(count).unwrap_or(i64::MAX) {
            return false;
        }
        let Some(slide) = usize::try_from(next).ok() else {
            return false;
        };
        self.preview = Some(Slot {
            show: slot.show,
            slide,
        });
        true
    }
}

fn paint(shows: &[Show], slot: Option<Slot>, black_if_empty: bool) -> Monitor {
    let Some(slot) = slot else {
        return if black_if_empty {
            Monitor::Black
        } else {
            Monitor::Empty
        };
    };
    let Some(show) = shows.get(slot.show) else {
        return if black_if_empty {
            Monitor::Black
        } else {
            Monitor::Empty
        };
    };
    let slides = show.playback();
    let count = slides.len();
    let Some(slide) = slides.get(slot.slide) else {
        return Monitor::Slide {
            title: show.title().to_string(),
            group: String::new(),
            lines: Vec::new(),
            index: slot.slide,
            count,
        };
    };
    Monitor::Slide {
        title: show.title().to_string(),
        group: slide.group.clone(),
        lines: slide.plain_lines(),
        index: slot.slide,
        count,
    }
}

#[cfg(test)]
mod tests {
    use super::{ConsoleState, Monitor, Slot};
    use crate::mock::{Layout, Show, SlideData, show, slide};

    fn dos() -> ConsoleState {
        ConsoleState::new(vec![
            show(
                "a",
                "Primero",
                "",
                vec![
                    slide("a1", "Uno", &["alfa"]),
                    slide("a2", "Dos", &["beta"]),
                    slide("a3", "Tres", &["gamma"]),
                ],
            ),
            show("b", "Segundo", "", vec![slide("b1", "Solo", &["delta"])]),
        ])
    }

    fn slide_de(monitor: &Monitor) -> (usize, Vec<String>) {
        match monitor {
            Monitor::Slide { index, lines, .. } => (*index, lines.clone()),
            Monitor::Empty | Monitor::Black => panic!("se esperaba una diapositiva"),
        }
    }

    #[test]
    fn seleccionar_carga_la_previa_y_deja_el_programa_en_negro() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 0 }));
        assert_eq!(estado.program_slot(), None);
        assert!(matches!(estado.program_monitor(), Monitor::Black));
        let (index, lines) = slide_de(&estado.preview_monitor());
        assert_eq!(index, 0);
        assert_eq!(lines, vec!["alfa".to_string()]);
    }

    #[test]
    fn seleccionar_fuera_de_rango_no_cambia_nada() {
        let mut estado = dos();
        assert!(estado.select(1));
        assert!(!estado.select(2));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 1, slide: 0 }));
        assert_eq!(estado.program_slot(), None);
    }

    #[test]
    fn seleccionar_otro_show_vuelve_a_la_primera_diapositiva() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.preview_next());
        assert!(estado.select(1));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 1, slide: 0 }));
    }

    #[test]
    fn seleccionar_el_mismo_show_conserva_la_diapositiva() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.preview_next());
        assert!(estado.select(0));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 1 }));
    }

    #[test]
    fn mandar_a_programa_copia_la_previa() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.preview_next());
        assert!(estado.take());
        assert_eq!(estado.program_slot(), Some(Slot { show: 0, slide: 1 }));
        let (_, lines) = slide_de(&estado.program_monitor());
        assert_eq!(lines, vec!["beta".to_string()]);
    }

    #[test]
    fn avanzar_la_previa_no_mueve_el_programa() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.take());
        assert!(estado.preview_next());
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 1 }));
        assert_eq!(estado.program_slot(), Some(Slot { show: 0, slide: 0 }));
    }

    #[test]
    fn mandar_sin_previa_no_cambia_el_programa() {
        let mut estado = dos();
        assert!(!estado.take());
        assert_eq!(estado.program_slot(), None);
        assert!(matches!(estado.program_monitor(), Monitor::Black));
    }

    #[test]
    fn negro_limpia_el_programa_y_deja_la_previa() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.take());
        estado.clear();
        assert_eq!(estado.program_slot(), None);
        assert!(matches!(estado.program_monitor(), Monitor::Black));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 0 }));
        assert!(estado.take());
        assert_eq!(estado.program_slot(), Some(Slot { show: 0, slide: 0 }));
    }

    #[test]
    fn siguiente_en_el_ultimo_slide_no_avanza() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.preview_next());
        assert!(estado.preview_next());
        assert!(!estado.preview_next());
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 2 }));
    }

    #[test]
    fn anterior_en_el_primero_no_retrocede() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(!estado.preview_prev());
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 0 }));
        assert!(estado.preview_next());
        assert!(estado.preview_prev());
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 0 }));
    }

    #[test]
    fn flechas_sin_previa_no_hacen_nada() {
        let mut estado = dos();
        assert!(!estado.preview_next());
        assert!(!estado.preview_prev());
        assert_eq!(estado.preview_slot(), None);
    }

    #[test]
    fn un_solo_slide_no_se_sale() {
        let mut estado = dos();
        assert!(estado.select(1));
        assert!(!estado.preview_next());
        assert!(!estado.preview_prev());
        assert_eq!(estado.preview_slot(), Some(Slot { show: 1, slide: 0 }));
    }

    #[test]
    fn el_doble_click_manda_el_show_a_programa() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.preview_next());
        assert!(estado.send(0));
        assert_eq!(estado.program_slot(), Some(Slot { show: 0, slide: 1 }));
        assert!(estado.send(1));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 1, slide: 0 }));
        assert_eq!(estado.program_slot(), Some(Slot { show: 1, slide: 0 }));
    }

    #[test]
    fn el_doble_click_fuera_de_rango_no_pisa_la_previa() {
        let mut estado = dos();
        assert!(estado.select(0));
        assert!(estado.take());
        assert!(!estado.send(9));
        assert_eq!(estado.preview_slot(), Some(Slot { show: 0, slide: 0 }));
        assert_eq!(estado.program_slot(), Some(Slot { show: 0, slide: 0 }));
    }

    #[test]
    fn el_orden_lo_marca_el_layout() {
        let show = Show {
            name: "ensayo".to_string(),
            meta: crate::mock::Meta {
                title: "Ensayo".to_string(),
                artist: String::new(),
            },
            slides: vec![
                slide("a", "Uno", &["primero"]),
                slide("b", "Dos", &["segundo"]),
            ],
            layouts: vec![Layout {
                id: "l".to_string(),
                name: "Principal".to_string(),
                slides: vec![
                    SlideData {
                        id: "z".to_string(),
                    },
                    SlideData {
                        id: "b".to_string(),
                    },
                    SlideData {
                        id: "a".to_string(),
                    },
                ],
            }],
        };
        assert_eq!(
            show.playback()
                .iter()
                .map(|slide| slide.id.as_str())
                .collect::<Vec<_>>(),
            vec!["b", "a"]
        );
        let mut estado = ConsoleState::new(vec![show]);
        assert!(estado.select(0));
        let (_, lines) = slide_de(&estado.preview_monitor());
        assert_eq!(lines, vec!["segundo".to_string()]);
        assert!(estado.preview_next());
        let (_, lines) = slide_de(&estado.preview_monitor());
        assert_eq!(lines, vec!["primero".to_string()]);
        assert!(!estado.preview_next());
    }

    #[test]
    fn sin_layout_usa_el_orden_del_vec() {
        let show = Show {
            name: "suelto".to_string(),
            meta: crate::mock::Meta::default(),
            slides: vec![slide("a", "", &["uno"]), slide("b", "", &["dos"])],
            layouts: Vec::new(),
        };
        let mut estado = ConsoleState::new(vec![show]);
        assert!(estado.select(0));
        let (index, lines) = slide_de(&estado.preview_monitor());
        assert_eq!(index, 0);
        assert_eq!(lines, vec!["uno".to_string()]);
        assert_eq!(
            match estado.preview_monitor() {
                Monitor::Slide { title, .. } => title,
                Monitor::Empty | Monitor::Black => String::new(),
            },
            "suelto"
        );
    }

    #[test]
    fn el_mock_tiene_tildes_y_enie() {
        let estado = ConsoleState::demo();
        assert!((4..=6).contains(&estado.shows().len()));
        let mut enie = false;
        let mut tilde = false;
        for show in estado.shows() {
            assert!(!show.title().is_empty());
            for line in show
                .playback()
                .into_iter()
                .flat_map(|slide| slide.plain_lines())
            {
                if line.chars().any(|c| c == 'ñ' || c == 'Ñ') {
                    enie = true;
                }
                if line.chars().any(|c| "áéíóúÁÉÍÓÚ".contains(c)) {
                    tilde = true;
                }
            }
        }
        assert!(enie, "el mock tiene que incluir una eñe");
        assert!(tilde, "el mock tiene que incluir una tilde");

        let index = estado
            .shows()
            .iter()
            .position(|show| {
                show.playback()
                    .first()
                    .is_some_and(|slide| slide.plain_lines().iter().any(|line| line.contains('ñ')))
            })
            .expect("una eñe en la primera diapositiva");
        let mut estado = estado;
        assert!(estado.select(index));
        let (_, lines) = slide_de(&estado.preview_monitor());
        assert!(lines.iter().any(|line| line.contains('ñ')));
    }
}
