use camino::Utf8Path;
use ih_model::{playback_slides, slide_lines};
use ih_store::{ShowId, StoreError, open_root};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideCue {
    pub id: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cue {
    pub item_index: usize,
    pub item_id: String,
    pub kind: String,
    pub slide: Option<SlideCue>,
}

#[derive(Debug)]
pub struct PreparedProject {
    pub(crate) id: String,
    pub(crate) cues: Vec<Cue>,
}

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error(transparent)]
    Store(#[from] Box<StoreError>),
    #[error("el ítem {index} del proyecto {project} no tiene un id válido")]
    InvalidItem { project: String, index: usize },
    #[error("la lista de ítems del proyecto {0} no es válida")]
    InvalidItems(String),
    #[error("no se pudo abrir la presentación {id} del proyecto")]
    LoadShow { id: ShowId, source: Box<StoreError> },
}

impl PreparedProject {
    /// Lee el proyecto y sus shows. Llama a este método fuera del actor y del
    /// hilo de UI. Los ítems multimedia solo llevan su id y tipo.
    pub fn open(data_path: &Utf8Path, project_id: &str) -> Result<Self, ProjectError> {
        let root = open_root(data_path).map_err(Box::new)?;
        let project = root.read_project(project_id).map_err(Box::new)?;
        let mut cues = Vec::new();
        let items = match project.project.shows.as_ref() {
            None => &[][..],
            Some(items) => items
                .as_valid()
                .map(Vec::as_slice)
                .ok_or_else(|| ProjectError::InvalidItems(project_id.to_owned()))?,
        };
        for (item_index, item) in items.iter().enumerate() {
            let Some((item, id)) = item
                .as_valid()
                .and_then(|item| Some((item, ShowId::new(item.id.typed()?)?)))
            else {
                return Err(ProjectError::InvalidItem {
                    project: project_id.to_owned(),
                    index: item_index,
                });
            };
            let kind = item.kind.typed().map(String::as_str).unwrap_or("show");
            let base = Cue {
                item_index,
                item_id: id.as_str().to_owned(),
                kind: kind.to_owned(),
                slide: None,
            };
            let mut count = 0;
            if kind == "show" {
                let loaded = root
                    .load_show(&id)
                    .map_err(|source| ProjectError::LoadShow {
                        id,
                        source: Box::new(source),
                    })?;
                let show = &loaded.file.show;
                let layout = item
                    .layout
                    .typed()
                    .or_else(|| show.settings.typed()?.active_layout.typed())
                    .map(String::as_str);
                for (slide_id, slide) in playback_slides(show, layout) {
                    cues.push(Cue {
                        slide: Some(SlideCue {
                            id: slide_id.to_owned(),
                            lines: slide_lines(slide),
                        }),
                        ..base.clone()
                    });
                    count += 1;
                }
            }
            if count == 0 {
                cues.push(base);
            }
        }
        Ok(Self {
            id: project_id.to_owned(),
            cues,
        })
    }
}
