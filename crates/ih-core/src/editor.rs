use camino::Utf8Path;
use ih_model::{Lenient, Presence, Show, utf16_len};
use ih_store::{SaveError, ShowDocument, ShowId, open_root};

type Text = Presence<Lenient<String>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextAddress {
    pub slide: String,
    pub item: usize,
    pub line: usize,
    pub run: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum TextEditError {
    #[error("no existe ese fragmento de texto: {0:?}")]
    NotFound(TextAddress),
    #[error("la línea contiene acordes y el cambio movería sus posiciones")]
    ChordPositions,
}

enum Field {
    Title,
    Text(TextAddress),
}

struct Edit {
    field: Field,
    value: Text,
}

/// Edita títulos y fragmentos de la letra. El historial vive en memoria, y
/// solo se escribe el archivo al invocar `save`.
pub struct ShowEditor {
    document: ShowDocument,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
}

impl ShowEditor {
    pub fn open(path: &Utf8Path, id: &ShowId) -> Result<Self, SaveError> {
        let root = open_root(path).map_err(Box::new)?;
        Ok(Self {
            document: ShowDocument::open(&root, id)?,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    pub fn title(&self) -> Option<&str> {
        self.document.file.show.name.typed().map(String::as_str)
    }

    /// Fragmentos editables en orden de archivo.
    pub fn text_addresses(&self) -> Vec<TextAddress> {
        let mut addresses = Vec::new();
        let Some(slides) = self.document.file.show.slides.typed() else {
            return addresses;
        };
        for (id, slide) in slides {
            let Some(items) = slide.as_valid().and_then(|slide| slide.items.typed()) else {
                continue;
            };
            for (item, value) in items.iter().enumerate() {
                let Some(lines) = value.as_valid().and_then(|value| value.lines.typed()) else {
                    continue;
                };
                for (line, value) in lines.iter().enumerate() {
                    let Some(runs) = value.as_valid().and_then(|value| value.text.typed()) else {
                        continue;
                    };
                    for (run, value) in runs.iter().enumerate() {
                        if value.as_valid().is_some() {
                            addresses.push(TextAddress {
                                slide: id.clone(),
                                item,
                                line,
                                run,
                            });
                        }
                    }
                }
            }
        }
        addresses
    }

    pub fn text(&self, address: &TextAddress) -> Option<&str> {
        let slide = self
            .document
            .file
            .show
            .slides
            .typed()?
            .get(&address.slide)?
            .as_valid()?;
        let item = slide.items.typed()?.get(address.item)?.as_valid()?;
        let line = item.lines.typed()?.get(address.line)?.as_valid()?;
        let run = line.text.typed()?.get(address.run)?.as_valid()?;
        run.value.typed().map(String::as_str)
    }

    pub fn rename(&mut self, title: String) {
        self.edit(Field::Title, title);
    }

    pub fn edit_text(&mut self, address: TextAddress, value: String) -> Result<(), TextEditError> {
        let line = line_mut(&mut self.document.file.show, &address)
            .ok_or_else(|| TextEditError::NotFound(address.clone()))?;
        let run = typed_mut(&mut line.text)
            .and_then(|runs| valid_mut(runs.get_mut(address.run)?))
            .ok_or_else(|| TextEditError::NotFound(address.clone()))?;
        let has_chords = line
            .chords
            .as_ref()
            .is_some_and(|chords| chords.as_valid().is_none_or(|chords| !chords.is_empty()));
        if has_chords
            && run
                .value
                .typed()
                .is_none_or(|old| utf16_len(old) != utf16_len(&value))
        {
            return Err(TextEditError::ChordPositions);
        }
        self.edit(Field::Text(address), value);
        Ok(())
    }

    pub fn undo(&mut self) -> bool {
        move_edit(&mut self.document.file.show, &mut self.undo, &mut self.redo)
    }

    pub fn redo(&mut self) -> bool {
        move_edit(&mut self.document.file.show, &mut self.redo, &mut self.undo)
    }

    pub fn save(&mut self) -> Result<(), SaveError> {
        self.document.save()
    }

    fn edit(&mut self, field: Field, value: String) -> bool {
        let Some(target) = field_value(&mut self.document.file.show, &field) else {
            return false;
        };
        if target.typed() != Some(&value) {
            let value = std::mem::replace(target, Presence::Value(Lenient::Valid(value)));
            self.undo.push(Edit { field, value });
            self.redo.clear();
        }
        true
    }
}

fn move_edit(show: &mut Show, from: &mut Vec<Edit>, to: &mut Vec<Edit>) -> bool {
    let Some(mut edit) = from.pop() else {
        return false;
    };
    let Some(target) = field_value(show, &edit.field) else {
        from.push(edit);
        return false;
    };
    std::mem::swap(target, &mut edit.value);
    to.push(edit);
    true
}

fn field_value<'a>(show: &'a mut Show, field: &Field) -> Option<&'a mut Text> {
    match field {
        Field::Title => Some(&mut show.name),
        Field::Text(address) => {
            let line = line_mut(show, address)?;
            let run = valid_mut(typed_mut(&mut line.text)?.get_mut(address.run)?)?;
            Some(&mut run.value)
        }
    }
}

fn line_mut<'a>(show: &'a mut Show, address: &TextAddress) -> Option<&'a mut ih_model::Line> {
    let slide = valid_mut(typed_mut(&mut show.slides)?.get_mut(&address.slide)?)?;
    let item = valid_mut(typed_mut(&mut slide.items)?.get_mut(address.item)?)?;
    valid_mut(typed_mut(&mut item.lines)?.get_mut(address.line)?)
}

fn typed_mut<T>(value: &mut Presence<Lenient<T>>) -> Option<&mut T> {
    match value {
        Presence::Value(value) => valid_mut(value),
        _ => None,
    }
}

fn valid_mut<T>(value: &mut Lenient<T>) -> Option<&mut T> {
    match value {
        Lenient::Valid(value) | Lenient::Duplicate { value, .. } => Some(value),
        Lenient::Raw { .. } => None,
    }
}
