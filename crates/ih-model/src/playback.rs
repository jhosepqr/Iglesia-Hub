use crate::{IndexMap, Layout, Lenient, Show, Slide};

/// Orden de reproducción y los ids de las diapositivas. Un layout explícito
/// válido tiene prioridad, incluso si no contiene diapositivas habilitadas.
pub fn playback_slides<'a>(show: &'a Show, layout_id: Option<&str>) -> Vec<(&'a str, &'a Slide)> {
    let Some(slides) = show.slides.typed() else {
        return Vec::new();
    };
    if let Some(layout) = layout_id.and_then(|id| show.layouts.typed()?.get(id)?.as_valid()) {
        return layout_slides(layout, slides);
    }
    if let Some(layout) = active_layout(show) {
        let ordered = layout_slides(layout, slides);
        if !ordered.is_empty() {
            return ordered;
        }
    }
    if let Some(layouts) = show.layouts.typed() {
        for layout in layouts.values() {
            let Some(layout) = layout.as_valid() else {
                continue;
            };
            let ordered = layout_slides(layout, slides);
            if !ordered.is_empty() {
                return ordered;
            }
        }
    }
    slides
        .iter()
        .filter_map(|(id, slide)| Some((id.as_str(), slide.as_valid()?)))
        .collect()
}

fn active_layout(show: &Show) -> Option<&Layout> {
    let id = show.settings.typed()?.active_layout.typed()?;
    show.layouts.typed()?.get(id.as_str())?.as_valid()
}

fn layout_slides<'a>(
    layout: &Layout,
    slides: &'a IndexMap<String, Lenient<Slide>>,
) -> Vec<(&'a str, &'a Slide)> {
    let Some(refs) = layout.slides.typed() else {
        return Vec::new();
    };
    let mut ordered = Vec::new();
    for data in refs {
        let Some(data) = data.as_valid() else {
            continue;
        };
        if data.disabled.typed().copied() == Some(true) {
            continue;
        }
        let Some(id) = data.id.typed() else {
            continue;
        };
        let Some((id, slide)) = slides.get_key_value(id.as_str()) else {
            continue;
        };
        if let Some(slide) = slide.as_valid() {
            ordered.push((id.as_str(), slide));
        }
    }
    ordered
}

/// Texto de cada línea, en orden de ítem. Conserva líneas vacías.
pub fn slide_lines(slide: &Slide) -> Vec<String> {
    let Some(items) = slide.items.typed() else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    for item in items {
        let Some(item) = item.as_valid() else {
            continue;
        };
        let Some(item_lines) = item.lines.typed() else {
            continue;
        };
        for line in item_lines {
            let Some(line) = line.as_valid() else {
                continue;
            };
            lines.push(join_runs(line));
        }
    }
    lines
}

fn join_runs(line: &crate::Line) -> String {
    let Some(runs) = line.text.typed() else {
        return String::new();
    };
    let mut text = String::new();
    for run in runs {
        if let Some(value) = run.as_valid().and_then(|run| run.value.typed()) {
            text.push_str(value);
        }
    }
    text
}
