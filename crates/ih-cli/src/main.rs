use anyhow::{Context, Result, bail};
use camino::Utf8Path;
use ih_core::{
    Command, Direction, EngineHandle, PreparedProject, ShowEditor, ShowId, Snapshot, TextAddress,
};

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [data, open, id, actions @ ..] = args.as_slice() else {
        bail!(
            "Uso: ih-cli <carpeta FreeShow> open <id de proyecto> [next|prev|snapshot ...] o ih-cli <carpeta FreeShow> <edit|bible|import-txt|import-chordpro|import-openlyrics|import-openlp|import-propresenter|import-easyworship|list-easyworship> <id> [argumentos ...]"
        );
    };
    if open == "list-easyworship" {
        use std::path::Path;
        let songs = match actions {
            [] => None,
            [metadata] => Some(Path::new(metadata)),
            _ => bail!("usa list-easyworship SongsWords.db [Songs.db]"),
        };
        for (song_id, title) in ih_import::easyworship_catalog(Path::new(id), songs)? {
            if let Some(title) = title.filter(|title| !title.trim().is_empty()) {
                println!("{song_id}\t{}", title.replace(['\r', '\n', '\t'], " "));
            } else {
                println!("{song_id}");
            }
        }
        return Ok(());
    }
    if open == "bible" {
        let root = ih_store::open_root(Utf8Path::new(data))?;
        let loaded = root.load_bible(id)?;
        let bible = loaded
            .file
            .bible()
            .as_valid()
            .context("la Biblia no contiene un objeto válido")?;
        match actions {
            [command, book, chapter, verse] if command == "verse" => {
                println!(
                    "{}",
                    ih_bible::verse(bible, book, chapter.parse()?, verse.parse()?)?
                );
            }
            [command, query] if command == "search" => {
                for hit in ih_bible::search(bible, query) {
                    println!("{} {}:{}\t{}", hit.book, hit.chapter, hit.verse, hit.text);
                }
            }
            _ => bail!(
                "usa bible <id> verse <libro> <capítulo> <versículo> o bible <id> search <texto>"
            ),
        }
        return Ok(());
    }
    if open.starts_with("import-") {
        let (show, output) = match (open.as_str(), actions) {
            ("import-easyworship", [title, source, song_id, output]) => (
                ih_import::easyworship_song(
                    id,
                    title,
                    std::path::Path::new(source),
                    song_id.parse()?,
                )?,
                output,
            ),
            ("import-easyworship", [title, source, song_id, output, metadata]) => (
                ih_import::easyworship_song_with_metadata(
                    id,
                    title,
                    std::path::Path::new(source),
                    song_id.parse()?,
                    std::path::Path::new(metadata),
                )?,
                output,
            ),
            ("import-openlp", [source, song_id, output]) => (
                ih_import::openlp_song(id, std::path::Path::new(source), song_id.parse()?)?,
                output,
            ),
            ("import-openlyrics", [source, output]) => (
                ih_import::openlyrics(id, &std::fs::read_to_string(source)?)?,
                output,
            ),
            ("import-propresenter" | "import-pro4", [title, source, output]) => (
                ih_import::propresenter(id, title, &std::fs::read_to_string(source)?)?,
                output,
            ),
            ("import-txt" | "import-chordpro", [title, source, output]) => {
                let text = std::fs::read_to_string(source)?;
                let show = if open == "import-txt" {
                    ih_import::plain_text(id, title, &text)?
                } else {
                    ih_import::chordpro(id, title, &text)?
                };
                (show, output)
            }
            _ => bail!("argumentos inválidos para {open}; consulta la guía de ih-cli"),
        };
        ih_import::write_import(&show, std::path::Path::new(output))?;
        return Ok(());
    }
    if open == "edit" {
        let id = ShowId::new(id).context("el id de la presentación está vacío")?;
        let mut editor = ShowEditor::open(Utf8Path::new(data), &id)?;
        let mut actions = actions.iter();
        while let Some(action) = actions.next() {
            match action.as_str() {
                "rename" => editor.rename(actions.next().context("falta el título")?.clone()),
                "text" => {
                    let mut operand = || {
                        actions
                            .next()
                            .context("usa text <slide> <ítem> <línea> <fragmento> <texto>")
                    };
                    let address = TextAddress {
                        slide: operand()?.clone(),
                        item: operand()?.parse()?,
                        line: operand()?.parse()?,
                        run: operand()?.parse()?,
                    };
                    editor.edit_text(address, operand()?.clone())?;
                }
                "undo" => {
                    editor.undo();
                }
                "redo" => {
                    editor.redo();
                }
                "save" => editor.save()?,
                action => bail!("comando de edición desconocido: {action}"),
            }
        }
        println!("{}", editor.title().unwrap_or(""));
        return Ok(());
    }
    anyhow::ensure!(open == "open", "comando de CLI desconocido: {open}");
    let project = PreparedProject::open(Utf8Path::new(data), id)
        .with_context(|| format!("no se pudo abrir el proyecto {id}"))?;
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    runtime.block_on(async {
        let motor = EngineHandle::spawn();
        motor.try_send(Command::OpenProject(project))?;
        print_snapshot(snapshot(&motor).await?);
        for action in actions {
            match action.as_str() {
                "next" => motor.try_send(Command::Advance(Direction::Next))?,
                "prev" => motor.try_send(Command::Advance(Direction::Previous))?,
                "snapshot" => {}
                action => bail!("comando desconocido: {action}"),
            }
            print_snapshot(snapshot(&motor).await?);
        }
        Ok(())
    })
}

async fn snapshot(motor: &EngineHandle) -> Result<Snapshot> {
    let (reply, result) = tokio::sync::oneshot::channel();
    motor.try_send(Command::RequestSnapshot { reply })?;
    Ok(result.await?)
}

fn print_snapshot(snapshot: Snapshot) {
    let project = snapshot.project_id.as_deref().unwrap_or("-");
    if let Some(cue) = snapshot.cue {
        if let Some(slide) = cue.slide {
            println!("{project}\t{}\t{}", cue.item_id, slide.id);
            for line in slide.lines {
                println!("{line}");
            }
        } else {
            println!("{project}\t{}\t[{}]", cue.item_id, cue.kind);
        }
    } else {
        println!("{project}\t[sin ítems]");
    }
}
