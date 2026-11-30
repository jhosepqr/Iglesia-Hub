//! Biblioteca de la consola, sin GPUI.
//!
//! El listado sale de [`ih_store::open_root`]: id, nombre, ruta y avisos.
//! El árbol de un show o de una biblia entra recién con [`Library::fetch`],
//! que es lo que la ventana corre fuera del hilo de UI. Si el usuario ya
//! eligió otra cosa, [`Library::apply`] tira ese resultado.

use std::error::Error;
use std::io::ErrorKind;
use std::sync::Arc;

use camino::{Utf8Path, Utf8PathBuf};
use ih_model::{
    Bible, Diagnostic, DiagnosticKind, Lenient, Show, Slide, playback_slides, slide_lines,
};
use ih_store::{
    BibleRecord, DataRoot, FileFailure, LoadedBible, LoadedShow, ShowId, ShowRecord, StoreError,
    open_root,
};

/// Cuántos versículos de una biblia entran en la previa. El resto no se pinta.
const BIBLE_PREVIEW_LINES: usize = 8;

/// Qué se eligió en la grilla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Show,
    Bible,
}

/// Estado de una tarjeta. `Unloadable` no dispara una carga.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Loading,
    Loaded,
    Failed { message: String },
    Unloadable { message: String },
}

/// Una fila del índice. El id falta cuando el archivo no se puede abrir
/// (BOM, extensión en mayúsculas, I/O). En ese caso no hay `load_*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub kind: ItemKind,
    pub id: Option<String>,
    pub name: String,
    pub file_name: String,
    pub path: Utf8PathBuf,
    pub phase: Phase,
    pub slides: Option<usize>,
}

/// Aviso del banner. `NotFound` de una sección no llega hasta acá.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub path: Utf8PathBuf,
    pub message: String,
    pub folder_kind: Option<ErrorKind>,
    pub file_kind: Option<DiagnosticKind>,
    pub error: bool,
}

/// Banner de la carpeta. El detalle se abre y se cierra sin rearmar el índice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Banner {
    notices: Vec<Notice>,
    expanded: bool,
}

impl Banner {
    #[must_use]
    pub fn notices(&self) -> &[Notice] {
        &self.notices
    }

    #[must_use]
    pub fn expanded(&self) -> bool {
        self.expanded
    }

    #[must_use]
    pub fn has_error(&self) -> bool {
        self.notices.iter().any(|notice| notice.error)
    }

    #[must_use]
    pub fn summary(&self) -> String {
        match self.notices.len() {
            0 => "Sin avisos".to_owned(),
            1 => "1 aviso".to_owned(),
            count => format!("{count} avisos"),
        }
    }

    pub fn toggle(&mut self) {
        self.expanded = !self.expanded;
    }
}

/// Show o biblia ya proyectados para la previa. No es el mock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub title: String,
    pub artist: String,
    pub slides: Vec<PieceSlide>,
}

/// Una diapositiva de [`Piece`]. Una línea vacía se conserva.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceSlide {
    pub group: String,
    pub lines: Vec<String>,
}

/// Cuerpo cargado. Va en `Box` para que el enum no pese lo que pesa una biblia.
#[derive(Debug)]
pub enum LoadedBody {
    Show(Box<LoadedShow>),
    Bible(Arc<LoadedBible>),
}

/// Pedido que la ventana manda al executor de fondo.
#[derive(Debug)]
pub struct LoadJob {
    pub root: Arc<DataRoot>,
    pub kind: ItemKind,
    pub id: String,
    pub path: Utf8PathBuf,
    pub generation: u64,
    pub take: bool,
}

/// Lo que vuelve del executor. `attempts` es 2 solo después de un `Stale`.
#[derive(Debug)]
pub struct FetchResult {
    pub generation: u64,
    pub path: Utf8PathBuf,
    pub take: bool,
    pub attempts: u8,
    pub refreshed: Option<Arc<DataRoot>>,
    pub outcome: Result<LoadedBody, String>,
}

/// Qué hacer con el click, antes de tocar GPUI.
#[derive(Debug)]
pub enum Choice {
    Ignored,
    Load(LoadJob),
    TakeNow,
    Unloadable,
    Kept,
}

/// Qué hizo [`Library::apply`] con un resultado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apply {
    Dropped,
    Loaded { take: bool },
    Failed,
}

/// Índice liviano, la carga en curso y el banner.
#[derive(Debug)]
pub struct Library {
    root: Option<Arc<DataRoot>>,
    cards: Vec<Card>,
    banner: Banner,
    generation: u64,
    loaded: Option<LoadedBody>,
    selected: Option<Utf8PathBuf>,
    aired: Option<Utf8PathBuf>,
    pending_take: bool,
}

impl Library {
    /// Abre la carpeta y arma el índice. No parsea shows ni biblias.
    ///
    /// El error va en `Box`: en Windows `StoreError` pasa de 128 bytes y
    /// clippy niega un `Result` público con ese `Err`.
    pub fn open(path: &Utf8Path) -> Result<Self, Box<StoreError>> {
        let root = Arc::new(open_root(path).map_err(Box::new)?);
        Ok(Self::from_root(root))
    }

    /// La raíz no se pudo abrir. La grilla queda vacía y el banner muestra el error.
    #[must_use]
    pub fn unopened(path: Utf8PathBuf, message: String) -> Self {
        Self {
            root: None,
            cards: Vec::new(),
            banner: Banner {
                notices: vec![Notice {
                    path,
                    message,
                    folder_kind: None,
                    file_kind: None,
                    error: true,
                }],
                expanded: false,
            },
            generation: 0,
            loaded: None,
            selected: None,
            aired: None,
            pending_take: false,
        }
    }

    #[must_use]
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
    pub(crate) fn project_choices(&self) -> Vec<(String, String)> {
        self.root
            .as_ref()
            .into_iter()
            .flat_map(|root| root.list_projects())
            .filter(|project| project.project.deleted.typed() != Some(&true))
            .map(|project| {
                (
                    project.id.to_owned(),
                    project.name.unwrap_or(project.id).to_owned(),
                )
            })
            .collect()
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
    pub(crate) fn clear_selection(&mut self) {
        self.generation = self.generation.saturating_add(1);
        self.loaded = None;
        self.selected = None;
        self.pending_take = false;
        for card in &mut self.cards {
            if matches!(card.phase, Phase::Loading | Phase::Loaded) {
                card.phase = Phase::Ready;
                card.slides = None;
            }
        }
    }

    pub fn data_path(&self) -> Option<&Utf8Path> {
        self.root.as_ref().map(|root| root.path())
    }

    #[must_use]
    pub fn banner(&self) -> &Banner {
        &self.banner
    }

    pub fn toggle_banner(&mut self) {
        self.banner.toggle();
    }

    /// Nombre de la carpeta, para el header. Sin raíz, «sin carpeta».
    #[must_use]
    pub fn folder_label(&self) -> String {
        if let Some(name) = self.root.as_ref().and_then(|root| root.path().file_name()) {
            return name.to_owned();
        }
        self.banner
            .notices
            .first()
            .and_then(|notice| notice.path.file_name())
            .unwrap_or("sin carpeta")
            .to_owned()
    }

    #[must_use]
    pub fn is_selected(&self, index: usize) -> bool {
        self.cards
            .get(index)
            .is_some_and(|card| self.selected.as_ref() == Some(&card.path))
    }

    #[must_use]
    pub fn is_on_air(&self, index: usize) -> bool {
        self.cards
            .get(index)
            .is_some_and(|card| self.aired.as_ref() == Some(&card.path))
    }

    pub fn mark_on_air(&mut self) {
        self.aired = self.selected.clone();
    }

    pub fn clear_aired(&mut self) {
        self.aired = None;
    }

    /// Click en la tarjeta `index`. `take` es el doble click.
    ///
    /// Sin id no hay job: el archivo queda en la grilla y no se manda a cargar.
    /// Si la misma tarjeta ya está cargada, no se reinicia la diapositiva.
    /// Si ya se está cargando, un doble click queda para cuando llegue.
    pub fn select(&mut self, index: usize, take: bool) -> Choice {
        let Some(card) = self.cards.get(index) else {
            return Choice::Ignored;
        };
        let path = card.path.clone();
        let id = card.id.clone();
        let kind = card.kind;
        let loaded = matches!(card.phase, Phase::Loaded);
        let loading = matches!(card.phase, Phase::Loading);
        let unloadable = id.is_none() || matches!(card.phase, Phase::Unloadable { .. });

        if unloadable {
            self.generation = self.generation.saturating_add(1);
            self.loaded = None;
            self.pending_take = false;
            self.selected = Some(path);
            return Choice::Unloadable;
        }
        if loaded && self.selected.as_ref() == Some(&path) {
            return if take { Choice::TakeNow } else { Choice::Kept };
        }
        if loading && self.selected.as_ref() == Some(&path) {
            if take {
                self.pending_take = true;
            }
            return Choice::Kept;
        }
        let Some(root) = self.root.clone() else {
            return Choice::Ignored;
        };
        let Some(id) = id else {
            return Choice::Unloadable;
        };

        self.generation = self.generation.saturating_add(1);
        self.loaded = None;
        self.pending_take = false;
        self.selected = Some(path.clone());
        for (card_index, card) in self.cards.iter_mut().enumerate() {
            if card_index == index {
                card.phase = Phase::Loading;
                continue;
            }
            if matches!(card.phase, Phase::Loading | Phase::Loaded) {
                card.phase = Phase::Ready;
                card.slides = None;
            }
        }
        Choice::Load(LoadJob {
            root,
            kind,
            id,
            path,
            generation: self.generation,
            take,
        })
    }

    /// Carga por id contra el índice que vio el usuario.
    ///
    /// Un [`StoreError::Stale`] refresca la carpeta y prueba el mismo id
    /// una sola vez más. Otro error no reintenta.
    #[must_use]
    pub fn fetch(job: LoadJob) -> FetchResult {
        let LoadJob {
            root,
            kind,
            id,
            path,
            generation,
            take,
        } = job;
        match attempt(&root, kind, &id) {
            Attempt::Ok(body) => FetchResult {
                generation,
                path,
                take,
                attempts: 1,
                refreshed: None,
                outcome: Ok(body),
            },
            Attempt::Fail(message) => FetchResult {
                generation,
                path,
                take,
                attempts: 1,
                refreshed: None,
                outcome: Err(message),
            },
            Attempt::Stale(_) => match open_root(root.path()) {
                Ok(fresh) => {
                    let fresh = Arc::new(fresh);
                    let outcome = match attempt(&fresh, kind, &id) {
                        Attempt::Ok(body) => Ok(body),
                        Attempt::Fail(message) => Err(message),
                        Attempt::Stale(error) => Err(explain(&error)),
                    };
                    FetchResult {
                        generation,
                        path,
                        take,
                        attempts: 2,
                        refreshed: Some(fresh),
                        outcome,
                    }
                }
                Err(error) => FetchResult {
                    generation,
                    path,
                    take,
                    attempts: 2,
                    refreshed: None,
                    outcome: Err(explain(&error)),
                },
            },
        }
    }

    /// Aplica el resultado si la generación sigue siendo la de la elección.
    ///
    /// Una generación vieja no toca tarjetas ni el `pending_take` de la nueva.
    pub fn apply(&mut self, result: FetchResult) -> Apply {
        if result.generation != self.generation {
            return Apply::Dropped;
        }
        let take = result.take || self.pending_take;
        self.pending_take = false;
        if let Some(root) = result.refreshed {
            let expanded = self.banner.expanded;
            let aired = self.aired.clone();
            self.rebind(root);
            self.banner.expanded = expanded;
            self.selected = self
                .cards
                .iter()
                .any(|card| card.path == result.path)
                .then(|| result.path.clone());
            self.aired = aired.filter(|path| self.cards.iter().any(|card| card.path == *path));
        }
        match result.outcome {
            Ok(body) => {
                let count = project(&body).slides.len();
                let name = loaded_name(&body);
                let Some(index) = self.cards.iter().position(|card| card.path == result.path)
                else {
                    self.push_missing(&result.path);
                    return Apply::Failed;
                };
                self.cards[index].phase = Phase::Loaded;
                self.cards[index].slides = Some(count);
                if let Some(name) = name.filter(|name| name != &self.cards[index].name) {
                    self.cards[index].name = name;
                }
                self.loaded = Some(body);
                Apply::Loaded { take }
            }
            Err(message) => {
                if let Some(card) = self.card_mut(&result.path) {
                    card.phase = Phase::Failed { message };
                } else {
                    self.banner.notices.push(Notice {
                        path: result.path,
                        message,
                        folder_kind: None,
                        file_kind: None,
                        error: true,
                    });
                }
                self.loaded = None;
                Apply::Failed
            }
        }
    }

    #[must_use]
    pub fn playback(&self) -> Option<Piece> {
        self.loaded.as_ref().map(project)
    }

    #[cfg(any(
        test,
        target_os = "linux",
        target_os = "freebsd",
        target_os = "windows"
    ))]
    pub(crate) fn show_layout_choices(&self) -> Vec<(&str, &str)> {
        let Some(LoadedBody::Show(show)) = &self.loaded else {
            return Vec::new();
        };
        show.file
            .show
            .layouts
            .typed()
            .into_iter()
            .flatten()
            .filter_map(|(id, layout)| {
                let name = layout
                    .as_valid()?
                    .name
                    .typed()
                    .filter(|name| !name.is_empty());
                Some((id.as_str(), name.map_or(id.as_str(), String::as_str)))
            })
            .collect()
    }

    #[cfg(any(
        test,
        target_os = "linux",
        target_os = "freebsd",
        target_os = "windows"
    ))]
    pub(crate) fn playback_layout(&self, layout_id: &str) -> Option<Piece> {
        let LoadedBody::Show(show) = self.loaded.as_ref()? else {
            return None;
        };
        show.file.show.layouts.typed()?.get(layout_id)?.as_valid()?;
        Some(project_show(show, Some(layout_id)))
    }

    #[must_use]
    pub fn loaded_bible(&self) -> Option<&Arc<LoadedBible>> {
        match self.loaded.as_ref()? {
            LoadedBody::Bible(bible) => bible.file.bible().as_valid().map(|_| bible),
            LoadedBody::Show(_) => None,
        }
    }

    #[must_use]
    pub fn loaded_show_id(&self) -> Option<&str> {
        match self.loaded.as_ref()? {
            LoadedBody::Show(show) => Some(&show.file.id),
            LoadedBody::Bible(_) => None,
        }
    }

    #[must_use]
    pub fn loaded_id(&self) -> Option<&str> {
        match self.loaded.as_ref()? {
            LoadedBody::Show(show) => Some(show.file.id.as_str()),
            LoadedBody::Bible(bible) => bible.file.id().and_then(Lenient::as_str),
        }
    }

    fn from_root(root: Arc<DataRoot>) -> Self {
        let (cards, notices) = catalog(&root);
        Self {
            root: Some(root),
            cards,
            banner: Banner {
                notices,
                expanded: false,
            },
            generation: 0,
            loaded: None,
            selected: None,
            aired: None,
            pending_take: false,
        }
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd", target_os = "windows"))]
    pub(crate) fn refresh_catalog(&mut self, root: DataRoot) {
        let (mut cards, notices) = catalog(&root);
        if let Some(path) = &self.selected
            && let Some(previous) = self.cards.iter().find(|card| &card.path == path)
            && let Some(current) = cards.iter_mut().find(|card| &card.path == path)
        {
            current.phase = previous.phase.clone();
            current.slides = previous.slides;
        }
        self.root = Some(Arc::new(root));
        self.cards = cards;
        self.banner.notices = notices;
    }

    fn rebind(&mut self, root: Arc<DataRoot>) {
        let (cards, notices) = catalog(&root);
        self.root = Some(root);
        self.cards = cards;
        self.banner.notices = notices;
        self.loaded = None;
    }

    fn card_mut(&mut self, path: &Utf8Path) -> Option<&mut Card> {
        self.cards.iter_mut().find(|card| card.path == path)
    }

    fn push_missing(&mut self, path: &Utf8Path) {
        self.banner.notices.push(Notice {
            path: path.to_owned(),
            message: "la carga llegó y el archivo ya no está en la lista".to_owned(),
            folder_kind: None,
            file_kind: None,
            error: true,
        });
    }
}

/// `--data` o `IH_UI_DATA` si vinieron. Si no, el fixture del repo cuando está.
#[must_use]
pub fn resolve_folder(explicit: Option<Utf8PathBuf>) -> Option<Utf8PathBuf> {
    if explicit.is_some() {
        return explicit;
    }
    let bundled = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../qa-fixtures/freeshow-real/FreeShow");
    bundled.is_dir().then_some(bundled)
}

/// Segunda línea de la tarjeta. El nombre del archivo va aparte, siempre.
#[must_use]
pub fn status_line(card: &Card) -> String {
    match &card.phase {
        Phase::Loading => "Cargando…".to_owned(),
        Phase::Failed { message } | Phase::Unloadable { message } => message.clone(),
        Phase::Loaded => match card.slides {
            Some(0) | None => kind_label(card.kind),
            Some(1) => "1 diapositiva".to_owned(),
            Some(count) => format!("{count} diapositivas"),
        },
        Phase::Ready => kind_label(card.kind),
    }
}

fn kind_label(kind: ItemKind) -> String {
    match kind {
        ItemKind::Show => "Canto".to_owned(),
        ItemKind::Bible => "Biblia".to_owned(),
    }
}

enum Attempt {
    Ok(LoadedBody),
    Stale(StoreError),
    Fail(String),
}

fn attempt(root: &DataRoot, kind: ItemKind, id: &str) -> Attempt {
    if id.is_empty() {
        return Attempt::Fail("sin id: no se carga".to_owned());
    }
    let result = match kind {
        ItemKind::Show => match ShowId::new(id) {
            Some(show_id) => root
                .load_show(&show_id)
                .map(|loaded| LoadedBody::Show(Box::new(loaded))),
            None => return Attempt::Fail("sin id: no se carga".to_owned()),
        },
        ItemKind::Bible => root
            .load_bible(id)
            .map(|loaded| LoadedBody::Bible(Arc::new(loaded))),
    };
    match result {
        Ok(body) => Attempt::Ok(body),
        Err(error @ StoreError::Stale { .. }) => Attempt::Stale(error),
        Err(error) => Attempt::Fail(explain(&error)),
    }
}

fn explain(error: &StoreError) -> String {
    match error.source() {
        Some(source) => format!("{error}: {source}"),
        None => error.to_string(),
    }
}

fn catalog(root: &DataRoot) -> (Vec<Card>, Vec<Notice>) {
    let mut cards = Vec::new();
    let mut notices = Vec::new();
    for diagnostic in root.diagnostics() {
        if diagnostic.failure.kind == ErrorKind::NotFound {
            continue;
        }
        notices.push(Notice {
            path: diagnostic.path.clone(),
            message: diagnostic.failure.to_string(),
            folder_kind: Some(diagnostic.failure.kind),
            file_kind: None,
            error: true,
        });
    }
    for record in root.list_shows() {
        push_show(&mut cards, &mut notices, record);
    }
    for record in root.list_bibles() {
        push_bible(&mut cards, &mut notices, record);
    }
    for path in root.non_utf8_paths() {
        notices.push(Notice {
            path: Utf8PathBuf::new(),
            message: format!("el path no es UTF-8: {}", path.display()),
            folder_kind: None,
            file_kind: None,
            error: true,
        });
    }
    (cards, notices)
}

struct Indexed<'a> {
    kind: ItemKind,
    id: Option<String>,
    name: Option<&'a str>,
    file_name: &'a str,
    path: &'a Utf8Path,
    diagnostics: &'a [Diagnostic],
    error: Option<&'a FileFailure>,
}

fn push_show(cards: &mut Vec<Card>, notices: &mut Vec<Notice>, record: &ShowRecord) {
    push_card(
        cards,
        notices,
        Indexed {
            kind: ItemKind::Show,
            id: record.id.as_ref().map(|id| id.as_str().to_owned()),
            name: record.name.as_deref(),
            file_name: &record.file_name,
            path: &record.path,
            diagnostics: &record.diagnostics,
            error: record.error.as_ref(),
        },
    );
}

fn push_bible(cards: &mut Vec<Card>, notices: &mut Vec<Notice>, record: &BibleRecord) {
    push_card(
        cards,
        notices,
        Indexed {
            kind: ItemKind::Bible,
            id: record.id.clone(),
            name: record.name.as_deref(),
            file_name: &record.file_name,
            path: &record.path,
            diagnostics: &record.diagnostics,
            error: record.error.as_ref(),
        },
    );
}

fn push_card(cards: &mut Vec<Card>, notices: &mut Vec<Notice>, item: Indexed<'_>) {
    let Indexed {
        kind,
        id,
        name,
        file_name,
        path,
        diagnostics,
        error,
    } = item;
    for diagnostic in diagnostics {
        notices.push(Notice {
            path: path.to_owned(),
            message: diagnostic.message.clone(),
            folder_kind: None,
            file_kind: Some(diagnostic.kind),
            error: false,
        });
    }
    if let Some(error) = error {
        notices.push(Notice {
            path: path.to_owned(),
            message: error.to_string(),
            folder_kind: None,
            file_kind: None,
            error: true,
        });
    }
    let phase = if id.is_some() && error.is_none() {
        Phase::Ready
    } else {
        Phase::Unloadable {
            message: unloadable_message(diagnostics, error),
        }
    };
    cards.push(Card {
        kind,
        id,
        name: display_name(name, file_name),
        file_name: file_name.to_owned(),
        path: path.to_owned(),
        phase,
        slides: None,
    });
}

fn unloadable_message(diagnostics: &[Diagnostic], error: Option<&FileFailure>) -> String {
    if let Some(diagnostic) = diagnostics.first() {
        return diagnostic.message.clone();
    }
    if let Some(error) = error {
        return error.to_string();
    }
    "sin id: no se carga".to_owned()
}

fn display_name(name: Option<&str>, file_name: &str) -> String {
    if let Some(name) = name.filter(|name| !name.is_empty()) {
        return name.to_owned();
    }
    Utf8Path::new(file_name)
        .file_stem()
        .unwrap_or(file_name)
        .to_owned()
}

/// El `name` que quedó en el archivo. El índice puede haberse quedado con
/// uno anterior: un `.fsb` corta en el primero y `load_bible` se queda con
/// el último. Vacío no pisa el título de la tarjeta.
fn loaded_name(body: &LoadedBody) -> Option<String> {
    let name = match body {
        LoadedBody::Show(loaded) => loaded.file.show.name.typed(),
        LoadedBody::Bible(loaded) => loaded
            .file
            .bible()
            .as_valid()
            .and_then(|bible| bible.name.typed()),
    };
    name.filter(|name| !name.is_empty()).cloned()
}

fn project(body: &LoadedBody) -> Piece {
    match body {
        LoadedBody::Show(loaded) => project_show(loaded, None),
        LoadedBody::Bible(loaded) => project_bible(loaded),
    }
}

fn project_show(loaded: &LoadedShow, layout_id: Option<&str>) -> Piece {
    let show = &loaded.file.show;
    Piece {
        title: show_title(show, &loaded.file.id),
        artist: show
            .meta
            .typed()
            .and_then(|meta| meta.artist.typed())
            .filter(|artist| !artist.is_empty())
            .cloned()
            .unwrap_or_default(),
        slides: playback_slides(show, layout_id)
            .into_iter()
            .map(|(_, slide)| piece_slide(slide))
            .collect(),
    }
}

fn show_title(show: &Show, fallback: &str) -> String {
    if let Some(title) = show
        .meta
        .typed()
        .and_then(|meta| meta.title.typed())
        .filter(|title| !title.is_empty())
    {
        return title.clone();
    }
    if let Some(name) = show.name.typed().filter(|name| !name.is_empty()) {
        return name.clone();
    }
    fallback.to_owned()
}

fn piece_slide(slide: &Slide) -> PieceSlide {
    let group = slide
        .group
        .typed()
        .map(String::as_str)
        .unwrap_or("")
        .to_owned();
    PieceSlide {
        group,
        lines: slide_lines(slide),
    }
}

fn project_bible(loaded: &LoadedBible) -> Piece {
    let bible = loaded.file.bible().as_valid();
    let title = bible
        .and_then(|bible| bible.name.typed())
        .filter(|name| !name.is_empty())
        .cloned()
        .unwrap_or_else(|| "Biblia".to_owned());
    let lines = bible.map(bible_lines).unwrap_or_default();
    let slides = if lines.is_empty() {
        Vec::new()
    } else {
        vec![PieceSlide {
            group: "Escritura".to_owned(),
            lines,
        }]
    };
    Piece {
        title,
        artist: String::new(),
        slides,
    }
}

fn bible_lines(bible: &Bible) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(books) = bible.books.typed() else {
        return lines;
    };
    for book in books {
        let Some(book) = book.as_valid() else {
            continue;
        };
        let book_name = book
            .name
            .typed()
            .map(String::as_str)
            .filter(|name| !name.is_empty())
            .unwrap_or("Libro");
        let Some(chapters) = book.chapters.typed() else {
            continue;
        };
        for chapter in chapters {
            let Some(chapter) = chapter.as_valid() else {
                continue;
            };
            let chapter_no = chapter.number.typed().copied();
            let Some(verses) = chapter.verses.typed() else {
                continue;
            };
            for verse in verses {
                if lines.len() >= BIBLE_PREVIEW_LINES {
                    lines.push("…".to_owned());
                    return lines;
                }
                let Some(verse) = verse.as_valid() else {
                    continue;
                };
                let text = verse
                    .text
                    .typed()
                    .map(String::as_str)
                    .filter(|text| !text.is_empty())
                    .or_else(|| verse.value.typed().map(String::as_str))
                    .unwrap_or("");
                let verse_no = verse.number.typed().copied();
                let line = match (chapter_no, verse_no) {
                    (Some(chapter_no), Some(verse_no)) => {
                        format!("{book_name} {chapter_no}:{verse_no} {text}")
                    }
                    (None, Some(verse_no)) => format!("{book_name} {verse_no} {text}"),
                    (Some(chapter_no), None) => format!("{book_name} {chapter_no} {text}"),
                    (None, None) => format!("{book_name} {text}"),
                };
                lines.push(line.trim_end().to_owned());
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;
    use std::sync::Arc;

    use camino::{Utf8Path, Utf8PathBuf};
    use ih_model::DiagnosticKind;
    use ih_store::{BIBLES_FOLDER, SHOWS_FOLDER, ShowId, open_root};

    use super::{Apply, Choice, ItemKind, Library, LoadJob, Phase, status_line};

    fn fixture() -> Utf8PathBuf {
        Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../qa-fixtures/freeshow-real/FreeShow")
    }

    fn temp_root() -> (tempfile::TempDir, Utf8PathBuf) {
        let dir = tempfile::tempdir().unwrap_or_else(|error| panic!("temp: {error}"));
        let root = Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap_or_else(|path| {
            panic!("el temporal no es UTF-8: {}", path.display());
        });
        (dir, root)
    }

    fn escribir(path: &Utf8Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap_or_else(|error| panic!("{parent}: {error}"));
        }
        std::fs::write(path.as_std_path(), bytes).unwrap_or_else(|error| panic!("{path}: {error}"));
    }

    fn abrir(path: &Utf8Path) -> Library {
        Library::open(path).unwrap_or_else(|error| panic!("abrir {path}: {error}"))
    }

    fn pedir(library: &mut Library, index: usize, take: bool) -> LoadJob {
        match library.select(index, take) {
            Choice::Load(job) => job,
            Choice::Ignored => panic!("índice ignorado"),
            Choice::TakeNow => panic!("no tenía que mandar al aire"),
            Choice::Unloadable => panic!("no se puede cargar"),
            Choice::Kept => panic!("ya estaba elegido"),
        }
    }

    fn ids_de(library: &Library, kind: ItemKind, id: &str) -> usize {
        library
            .cards()
            .iter()
            .filter(|card| card.kind == kind && card.id.as_deref() == Some(id))
            .count()
    }

    fn show_unico(library: &Library) -> usize {
        let welcome = library.cards().iter().position(|card| {
            card.kind == ItemKind::Show
                && card.name == "Welcome"
                && card
                    .id
                    .as_deref()
                    .is_some_and(|id| ids_de(library, ItemKind::Show, id) == 1)
        });
        if let Some(index) = welcome {
            return index;
        }
        library
            .cards()
            .iter()
            .position(|card| {
                card.kind == ItemKind::Show
                    && card
                        .id
                        .as_deref()
                        .is_some_and(|id| ids_de(library, ItemKind::Show, id) == 1)
            })
            .unwrap_or_else(|| panic!("el fixture no tiene un show con id único"))
    }

    #[test]
    fn el_listado_sale_del_fixture() {
        let path = fixture();
        let root = open_root(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
        let library = abrir(&path);
        let mut expected = Vec::new();
        for show in root.list_shows() {
            expected.push((
                ItemKind::Show,
                show.id.as_ref().map(ShowId::as_str).map(str::to_owned),
                show.name.clone(),
                show.file_name.clone(),
                show.path.clone(),
            ));
        }
        for bible in root.list_bibles() {
            expected.push((
                ItemKind::Bible,
                bible.id.clone(),
                bible.name.clone(),
                bible.file_name.clone(),
                bible.path.clone(),
            ));
        }
        assert_eq!(library.cards().len(), expected.len());
        for (card, (kind, id, name, file_name, path)) in library.cards().iter().zip(expected) {
            assert_eq!(card.kind, kind);
            assert_eq!(card.id, id);
            assert_eq!(card.file_name, file_name);
            assert_eq!(card.path, path);
            if let Some(name) = name.filter(|name| !name.is_empty()) {
                assert_eq!(card.name, name);
            }
            assert_ne!(card.file_name, "notas.txt");
            assert!(!card.file_name.contains(".tmp"));
        }
        let archivos: Vec<&str> = library
            .cards()
            .iter()
            .filter_map(|card| {
                let name = card.file_name.as_str();
                (name == "A.show" || name == "a.show").then_some(name)
            })
            .collect();
        if archivos.len() == 2 {
            assert!(
                library
                    .banner()
                    .notices()
                    .iter()
                    .any(|notice| { notice.file_kind == Some(DiagnosticKind::NameCollision) }),
                "A.show y a.show tienen que avisar la colisión"
            );
        }
    }

    #[test]
    fn una_carga_por_id_de_show() {
        let mut library = abrir(&fixture());
        let index = show_unico(&library);
        let id = library.cards()[index]
            .id
            .clone()
            .unwrap_or_else(|| panic!("el show único no tiene id"));
        let welcome = library.cards()[index].name == "Welcome";
        let job = pedir(&mut library, index, false);
        assert_eq!(job.id, id);
        assert!(matches!(library.cards()[index].phase, Phase::Loading));
        let result = Library::fetch(job);
        assert_eq!(result.attempts, 1);
        assert!(result.refreshed.is_none());
        assert_eq!(library.apply(result), Apply::Loaded { take: false });
        assert_eq!(library.loaded_id(), Some(id.as_str()));
        assert!(matches!(library.cards()[index].phase, Phase::Loaded));
        if welcome {
            let piece = library
                .playback()
                .unwrap_or_else(|| panic!("Welcome no proyectó"));
            assert_eq!(piece.title, "Welcome");
            assert!(
                piece
                    .slides
                    .iter()
                    .any(|slide| slide.lines.iter().any(|line| line.contains("Welcome!")))
            );
        }
    }

    /// El índice del show conserva el último `name` de la raíz. El de
    /// la biblia corta antes de `books`; su tarjeta toma el nombre
    /// definitivo al cargar el archivo completo.
    #[test]
    fn el_titulo_pasa_al_nombre_cargado() {
        let (dir, root) = temp_root();
        let shows = root.join(SHOWS_FOLDER);
        let bibles = root.join(BIBLES_FOLDER);
        escribir(
            &shows.join("canto.show"),
            br#"["sho",{"name":"Primero","name":"Segundo"}]"#,
        );
        escribir(
            &bibles.join("libro.fsb"),
            br#"["bib",{"name":"Primera","books":[],"name":"Ultima"}]"#,
        );
        let mut library = abrir(&root);
        let show = library
            .cards()
            .iter()
            .position(|card| card.kind == ItemKind::Show)
            .unwrap_or_else(|| panic!("falta el show"));
        assert_eq!(library.cards()[show].name, "Segundo");
        let job = pedir(&mut library, show, false);
        assert_eq!(
            library.apply(Library::fetch(job)),
            Apply::Loaded { take: false }
        );
        assert_eq!(library.cards()[show].name, "Segundo");
        assert_eq!(library.cards()[show].file_name, "canto.show");

        let bible = library
            .cards()
            .iter()
            .position(|card| card.kind == ItemKind::Bible)
            .unwrap_or_else(|| panic!("falta la biblia"));
        assert_eq!(library.cards()[bible].name, "Primera");
        let job = pedir(&mut library, bible, false);
        assert_eq!(
            library.apply(Library::fetch(job)),
            Apply::Loaded { take: false }
        );
        assert_eq!(library.cards()[bible].name, "Ultima");
        assert_eq!(library.cards()[bible].file_name, "libro.fsb");
        assert_eq!(library.cards()[show].name, "Segundo");
        let _ = dir;
    }

    #[test]
    fn una_carga_por_id_de_biblia() {
        let mut library = abrir(&fixture());
        let unica = library.cards().iter().position(|card| {
            card.kind == ItemKind::Bible
                && card
                    .id
                    .as_deref()
                    .is_some_and(|id| ids_de(&library, ItemKind::Bible, id) == 1)
        });
        // En APFS y en NTFS, `B.FSB` abre como `B.fsb` y repite el id de la
        // biblia real. `load_bible` no elige entre las dos. La carga se
        // prueba con un archivo que tiene el id una sola vez.
        let dir = if unica.is_none() {
            let (dir, root) = temp_root();
            escribir(
                &root.join(BIBLES_FOLDER).join("libro.fsb"),
                br#"["sola",{"name":"Sola","books":[]}]"#,
            );
            library = abrir(&root);
            Some(dir)
        } else {
            None
        };
        let index = unica.unwrap_or_else(|| {
            library
                .cards()
                .iter()
                .position(|card| card.kind == ItemKind::Bible)
                .unwrap_or_else(|| panic!("falta la biblia"))
        });
        let id = library.cards()[index]
            .id
            .clone()
            .unwrap_or_else(|| panic!("la biblia no tiene id"));
        let job = pedir(&mut library, index, false);
        assert_eq!(job.id, id);
        let result = Library::fetch(job);
        assert_eq!(result.attempts, 1);
        assert_eq!(library.apply(result), Apply::Loaded { take: false });
        assert_eq!(library.loaded_id(), Some(id.as_str()));
        let piece = library
            .playback()
            .unwrap_or_else(|| panic!("la biblia no proyectó"));
        assert!(!piece.title.is_empty());
        let _ = dir;
    }

    #[test]
    fn un_stale_reintenta_una_vez_y_deja_el_error() {
        let (dir, root) = temp_root();
        let path = root.join(SHOWS_FOLDER).join("canto.show");
        escribir(&path, br#"["viejo",{"name":"Canto"}]"#);
        let mut library = abrir(&root);
        let job = pedir(&mut library, 0, false);
        assert_eq!(job.id, "viejo");
        escribir(&path, br#"["nuevo",{"name":"Canto"}]"#);
        let result = Library::fetch(job);
        assert_eq!(result.attempts, 2);
        assert!(result.refreshed.is_some());
        assert_eq!(library.apply(result), Apply::Failed);
        let card = library
            .cards()
            .iter()
            .find(|card| card.path == path)
            .unwrap_or_else(|| panic!("falta la tarjeta de canto.show"));
        assert!(matches!(card.phase, Phase::Failed { .. }));
        assert!(
            library
                .cards()
                .iter()
                .any(|card| card.id.as_deref() == Some("nuevo"))
        );
        assert!(library.loaded_id().is_none());
        let _ = dir;
    }

    #[test]
    fn un_resultado_viejo_se_tira() {
        let (dir, root) = temp_root();
        let shows = root.join(SHOWS_FOLDER);
        escribir(&shows.join("a.show"), br#"["a",{"name":"A"}]"#);
        escribir(&shows.join("b.show"), br#"["b",{"name":"B"}]"#);
        let mut library = abrir(&root);
        let primero = pedir(&mut library, 0, false);
        let segundo = pedir(&mut library, 1, false);
        assert!(matches!(library.cards()[0].phase, Phase::Ready));
        assert!(matches!(library.cards()[1].phase, Phase::Loading));
        let viejo = Library::fetch(primero);
        assert_eq!(library.apply(viejo), Apply::Dropped);
        assert!(matches!(library.cards()[0].phase, Phase::Ready));
        assert!(matches!(library.cards()[1].phase, Phase::Loading));
        assert!(library.loaded_id().is_none());
        let nuevo = Library::fetch(segundo);
        assert_eq!(library.apply(nuevo), Apply::Loaded { take: false });
        assert_eq!(library.loaded_id(), Some("b"));
        assert!(matches!(library.cards()[1].phase, Phase::Loaded));
        let _ = dir;
    }

    #[test]
    fn un_bom_sin_id_no_se_carga() {
        let (dir, root) = temp_root();
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend(br#"["bom",{"name":"Bom"}]"#);
        escribir(&root.join(SHOWS_FOLDER).join("bom.show"), &bytes);
        let mut library = abrir(&root);
        assert!(library.cards()[0].id.is_none());
        assert!(matches!(library.cards()[0].phase, Phase::Unloadable { .. }));
        assert!(matches!(library.select(0, false), Choice::Unloadable));
        assert!(!matches!(library.cards()[0].phase, Phase::Loading));
        assert!(
            library
                .banner()
                .notices()
                .iter()
                .any(|notice| notice.file_kind == Some(DiagnosticKind::LeadingBom))
        );
        assert_eq!(
            status_line(&library.cards()[0]),
            match &library.cards()[0].phase {
                Phase::Unloadable { message } => message.clone(),
                Phase::Ready | Phase::Loading | Phase::Loaded | Phase::Failed { .. } => {
                    panic!("el BOM no quedó descargable")
                }
            }
        );
        let _ = dir;
    }

    #[test]
    fn el_banner_omite_not_found_y_abre_el_detalle() {
        let (dir, root) = temp_root();
        let shows = root.join(SHOWS_FOLDER);
        escribir(&shows.join("canto.show"), br#"["ok",{"name":"Canto"}]"#);
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend(br#"["bom",{"name":"Bom"}]"#);
        escribir(&shows.join("bom.show"), &bom);
        escribir(&root.join(ih_store::CONFIG_FOLDER), b"no soy carpeta");
        let store = open_root(&root).unwrap_or_else(|error| panic!("{error}"));
        assert!(
            store
                .diagnostics()
                .iter()
                .any(|diagnostic| diagnostic.failure.kind == ErrorKind::NotFound)
        );
        let mut library = abrir(&root);
        assert!(
            library
                .banner()
                .notices()
                .iter()
                .all(|notice| notice.folder_kind != Some(ErrorKind::NotFound))
        );
        assert!(
            library
                .banner()
                .notices()
                .iter()
                .any(|notice| notice.folder_kind == Some(ErrorKind::NotADirectory))
        );
        assert!(
            library
                .banner()
                .notices()
                .iter()
                .any(|notice| notice.file_kind == Some(DiagnosticKind::LeadingBom))
        );
        assert!(library.banner().summary().contains("aviso"));
        assert!(!library.banner().expanded());
        library.toggle_banner();
        assert!(library.banner().expanded());
        let _ = dir;
    }

    #[test]
    fn una_linea_vacia_se_conserva() {
        let (dir, root) = temp_root();
        let show = br#"["linea",{"name":"Hueco","settings":{"activeLayout":"default"},"slides":{"one":{"group":"Verso","items":[{"lines":[{"text":[{"value":"arriba"}]},{"text":[{"value":""}]},{"text":[{"value":"abajo"}]}]}]}},"layouts":{"default":{"name":"Default","slides":[{"id":"one"}]}}}]"#;
        escribir(&root.join(SHOWS_FOLDER).join("hueco.show"), show);
        let mut library = abrir(&root);
        let result = Library::fetch(pedir(&mut library, 0, false));
        assert_eq!(library.apply(result), Apply::Loaded { take: false });
        let piece = library
            .playback()
            .unwrap_or_else(|| panic!("el show no proyectó"));
        let lines: Vec<&str> = piece
            .slides
            .iter()
            .flat_map(|slide| slide.lines.iter().map(String::as_str))
            .collect();
        assert_eq!(lines, ["arriba", "", "abajo"]);
        let _ = dir;
    }

    #[test]
    fn el_orden_sale_del_layout_activo() {
        let (dir, root) = temp_root();
        let show = br#"["orden",{"name":"Orden","settings":{"activeLayout":"segundo"},"slides":{"a":{"group":"A","items":[{"lines":[{"text":[{"value":"primero"}]}]}]},"b":{"group":"B","items":[{"lines":[{"text":[{"value":"segundo"}]}]}]}},"layouts":{"primero":{"name":"Primero","slides":[{"id":"a"}]},"segundo":{"name":"Segundo","slides":[{"id":"b"}]}}}]"#;
        escribir(&root.join(SHOWS_FOLDER).join("orden.show"), show);
        let mut library = abrir(&root);
        let result = Library::fetch(pedir(&mut library, 0, false));
        assert_eq!(library.apply(result), Apply::Loaded { take: false });
        let piece = library
            .playback()
            .unwrap_or_else(|| panic!("el show no proyectó"));
        let lines: Vec<&str> = piece
            .slides
            .iter()
            .flat_map(|slide| slide.lines.iter().map(String::as_str))
            .collect();
        assert_eq!(lines, ["segundo"]);
        assert_eq!(
            library.show_layout_choices(),
            [("primero", "Primero"), ("segundo", "Segundo")]
        );
        let alternate = library.playback_layout("primero").unwrap();
        assert_eq!(alternate.slides[0].lines, ["primero"]);
        assert!(library.playback_layout("desconocido").is_none());
        let _ = dir;
    }

    #[test]
    fn el_resultado_cruza_el_hilo() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<ih_store::DataRoot>();
        assert_send_sync::<super::FetchResult>();
        assert_send_sync::<Library>();
        assert_send_sync::<Arc<ih_store::DataRoot>>();
    }
}
