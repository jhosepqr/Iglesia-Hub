use crate::{ShowId, Snapshot};
use ih_model::{Lenient, Line, Presence, Show, Slide};
use ih_store::LoadedShow;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideSummary {
    pub id: String,
    pub index: usize,
    pub parent_id: Option<String>,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramSlide {
    pub id: ShowId,
    pub layout: String,
    pub index: usize,
    pub line: Option<usize>,
    pub reveal_count: Option<isize>,
    pub item_click_reveal: bool,
}

#[derive(Debug)]
pub struct OpenedShow {
    id: ShowId,
    pub loaded: ShowContent,
    layout: String,
    slides: Vec<LayoutSlide>,
}

#[derive(Debug)]
pub struct ShowContent {
    pub file: ih_model::ShowFile,
    pub compat: Option<ih_model::CompatWarning>,
}

impl OpenedShow {
    pub(crate) fn new(id: ShowId, loaded: LoadedShow) -> Self {
        let show = &loaded.file.show;
        let layout = show
            .settings
            .typed()
            .and_then(|s| s.active_layout.typed())
            .cloned()
            .unwrap_or_default();
        let slides = list_slides(show, &layout);
        Self {
            id,
            loaded: ShowContent {
                file: loaded.file,
                compat: loaded.compat,
            },
            layout,
            slides,
        }
    }

    pub fn id(&self) -> &ShowId {
        &self.id
    }

    pub fn active_layout(&self) -> &str {
        &self.layout
    }

    pub fn slides(&self) -> impl ExactSizeIterator<Item = &SlideSummary> {
        self.slides.iter().map(|slide| &slide.summary)
    }

    fn position(&self, index: usize) -> ProgramSlide {
        ProgramSlide {
            id: self.id.clone(),
            layout: self.layout.clone(),
            index,
            line: None,
            reveal_count: None,
            item_click_reveal: false,
        }
    }
}

#[derive(Debug)]
struct LayoutSlide {
    summary: SlideSummary,
    disabled: bool,
    end: bool,
    click_reveal: bool,
    line_reveal: Option<isize>,
}

fn list_slides(show: &Show, layout_id: &str) -> Vec<LayoutSlide> {
    let (Some(layouts), Some(slides)) = (show.layouts.typed(), show.slides.typed()) else {
        return Vec::new();
    };
    let Some(layout) = layouts.get(layout_id).and_then(Lenient::as_valid) else {
        return Vec::new();
    };

    let mut flattened = Vec::new();
    let mut layout_index = 0;
    for data in typed_items(&layout.slides) {
        let Some(id) = data.id.typed() else { continue };
        let Some(slide) = slides.get(id).and_then(Lenient::as_valid) else {
            continue;
        };
        let disabled = data.disabled.typed() == Some(&true);
        let end = data.end.typed() == Some(&true);
        flattened.push(layout_slide(id, layout_index, None, slide, disabled, end));
        layout_index += 1;

        for child_id in slide
            .children
            .typed()
            .into_iter()
            .flatten()
            .flat_map(child_ids)
        {
            if let Some(child) = slides.get(&child_id).and_then(Lenient::as_valid) {
                let settings = data
                    .children
                    .as_ref()
                    .and_then(|children| children.get(&child_id));
                let disabled = settings
                    .and_then(|s| s.get("disabled"))
                    .and_then(ih_model::JsonValue::as_bool)
                    == Some(true);
                let end = settings
                    .and_then(|s| s.get("end"))
                    .and_then(ih_model::JsonValue::as_bool)
                    == Some(true);
                flattened.push(layout_slide(
                    &child_id,
                    layout_index,
                    Some(id),
                    child,
                    disabled,
                    end,
                ));
            }
            layout_index += 1;
        }
    }
    flattened
}

fn child_ids(child: &Lenient<String>) -> Vec<String> {
    if let Some(id) = child.as_valid() {
        return vec![id.clone()];
    }
    // FreeShow aplana un nivel cuando una versión antigua guardó un array.
    child
        .raw_json()
        .and_then(|raw| serde_json::from_str(raw).ok())
        .unwrap_or_default()
}

fn layout_slide(
    id: &str,
    index: usize,
    parent_id: Option<&str>,
    slide: &Slide,
    disabled: bool,
    end: bool,
) -> LayoutSlide {
    let mut lines = Vec::new();
    let mut click_reveal = false;
    let mut line_reveal = None;
    for item in typed_items(&slide.items) {
        click_reveal |= item.click_reveal.typed() == Some(&true);
        lines.extend(typed_items(&item.lines).map(line_text));
        if item.line_reveal.typed() == Some(&true) {
            let count = typed_items(&item.lines)
                .filter(|line| typed_items(&line.text).any(|run| !run.value.is_absent()))
                .count()
                .cast_signed();
            line_reveal = Some(line_reveal.map_or(count, |previous: isize| previous.max(count)));
        }
    }
    LayoutSlide {
        summary: SlideSummary {
            id: id.to_owned(),
            index,
            parent_id: parent_id.map(str::to_owned),
            lines,
        },
        disabled,
        end,
        click_reveal,
        line_reveal,
    }
}

fn line_text(line: &Line) -> String {
    typed_items(&line.text)
        .filter_map(|run| run.value.typed().map(String::as_str))
        .collect()
}

fn typed_items<T>(field: &Presence<Lenient<Vec<Lenient<T>>>>) -> impl Iterator<Item = &T> {
    field
        .typed()
        .into_iter()
        .flatten()
        .filter_map(Lenient::as_valid)
}

#[derive(Default)]
pub(crate) struct Playback {
    selected: Option<Arc<OpenedShow>>,
    program: Option<(Arc<OpenedShow>, ProgramSlide)>,
}

impl Playback {
    pub(crate) fn open(&mut self, show: Arc<OpenedShow>) {
        self.selected = Some(show);
    }

    pub(crate) fn snapshot(&self, version: u64) -> Snapshot {
        Snapshot {
            version,
            selected: self.selected.clone(),
            program: self.program.as_ref().map(|(_, position)| position.clone()),
            program_show: self.program.as_ref().map(|(show, _)| Arc::clone(show)),
        }
    }

    pub(crate) fn start(&mut self) -> Option<ProgramSlide> {
        let show = Arc::clone(self.selected.as_ref()?);
        let index = show.slides.iter().position(|slide| !slide.disabled)?;
        let position = ProgramSlide {
            line: Some(0),
            ..show.position(index)
        };
        self.publish(show, position)
    }

    pub(crate) fn advance(&mut self, next: bool) -> Option<ProgramSlide> {
        if let Some((show, current)) = &self.program
            && let Some(position) = subsequent(show, Some(current), next)
        {
            return self.publish(Arc::clone(show), position);
        }

        let selected = self.selected.as_ref()?;
        if self
            .program
            .as_ref()
            .is_some_and(|(show, _)| show.id() == selected.id())
        {
            return None;
        }
        let position = subsequent(selected, None, next)?;
        self.publish(Arc::clone(selected), position)
    }

    fn publish(&mut self, show: Arc<OpenedShow>, position: ProgramSlide) -> Option<ProgramSlide> {
        self.program = Some((show, position.clone()));
        Some(position)
    }
}

fn subsequent(
    show: &OpenedShow,
    current: Option<&ProgramSlide>,
    next: bool,
) -> Option<ProgramSlide> {
    let index = current.map(|position| position.index);
    let slide = index.and_then(|index| show.slides.get(index));
    if let Some((current, slide)) = current.zip(slide) {
        let mut position = show.position(current.index);
        let reveal = current.reveal_count.unwrap_or(0);
        if next {
            if slide.click_reveal && !current.item_click_reveal {
                position.item_click_reveal = true;
                return Some(position);
            }
            if slide.line_reveal.is_some_and(|last| reveal < last) {
                position.item_click_reveal = slide.click_reveal;
                position.reveal_count = Some(reveal + 1);
                return Some(position);
            }
        } else if current.item_click_reveal || (slide.line_reveal.is_some() && reveal != 0) {
            position.reveal_count = slide.line_reveal.map(|_| reveal - 1);
            position.item_click_reveal =
                reveal > 0 && slide.click_reveal && current.item_click_reveal;
            return Some(position);
        }
    }

    if next {
        let start = match (index, slide) {
            (Some(index), Some(slide)) if !slide.end => index + 1,
            _ => 0,
        };
        let index = (start..show.slides.len()).find(|&i| !show.slides[i].disabled)?;
        return Some(show.position(index));
    }

    let index = (0..index.unwrap_or(show.slides.len()))
        .rev()
        .find(|&i| !show.slides[i].disabled)?;
    let slide = &show.slides[index];
    let mut position = show.position(index);
    position.item_click_reveal = slide.click_reveal;
    if slide.line_reveal.is_none() || current.and_then(|pos| pos.reveal_count).unwrap_or(0) == 0 {
        position.reveal_count = Some(slide.line_reveal.unwrap_or(0));
    }
    Some(position)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_hijo_conserva_su_configuracion_y_el_final_vuelve_al_inicio() {
        let file = ih_model::parse_show(
            br#"["show",{
            "settings":{"activeLayout":"layout"},
            "slides":{"parent":{"children":["child"]},"child":{},"last":{}},
            "layouts":{"layout":{"slides":[
                {"id":"parent","disabled":true,"children":{"child":{"end":true}}},
                {"id":"last"}
            ]}}
        }]"#,
        )
        .expect("parsear presentación");
        let id = ShowId::new("show").expect("id");
        let show = Arc::new(OpenedShow::new(id, LoadedShow { file, compat: None }));
        let ids: Vec<_> = show.slides().map(|slide| slide.id.as_str()).collect();
        assert_eq!(ids, ["parent", "child", "last"]);
        assert_eq!(
            show.slides().nth(1).unwrap().parent_id.as_deref(),
            Some("parent")
        );

        let mut playback = Playback::default();
        playback.open(show);
        assert_eq!(playback.start().unwrap().index, 1);
        assert_eq!(playback.advance(true).unwrap().index, 1);
        assert!(playback.advance(false).is_none());
    }
}
