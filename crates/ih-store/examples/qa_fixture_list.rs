//! Lista el fixture y no escribe. Sirve para comparar dos commits.

use camino::Utf8Path;
use ih_store::{ShowId, open_root};
use std::env;

fn main() {
    let root = env::args().nth(1).expect("falta la carpeta");
    let data = open_root(Utf8Path::new(&root)).expect("abrir");
    println!("shows={}", data.list_shows().len());
    println!("bibles={}", data.list_bibles().len());
    let mut shows: Vec<_> = data.list_shows().iter().collect();
    shows.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    for show in shows {
        let id = show.id.as_ref().map(ShowId::as_str).unwrap_or("-");
        let name = show.name.as_deref().unwrap_or("-");
        let err = match &show.error {
            Some(error) => error.to_string(),
            None => "-".to_owned(),
        };
        let kinds = show
            .diagnostics
            .iter()
            .map(|note| format!("{:?}", note.kind))
            .collect::<Vec<_>>()
            .join(",");
        println!("SHOW\t{}\t{id}\t{name}\t{err}\t{kinds}", show.file_name);
    }
    let mut bibles: Vec<_> = data.list_bibles().iter().collect();
    bibles.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    for bible in bibles {
        let id = bible.id.as_deref().unwrap_or("-");
        let name = bible.name.as_deref().unwrap_or("-");
        let err = match &bible.error {
            Some(error) => error.to_string(),
            None => "-".to_owned(),
        };
        let kinds = bible
            .diagnostics
            .iter()
            .map(|note| format!("{:?}", note.kind))
            .collect::<Vec<_>>()
            .join(",");
        println!("BIBLE\t{}\t{id}\t{name}\t{err}\t{kinds}", bible.file_name);
    }
    let mut projects: Vec<_> = data
        .list_projects()
        .iter()
        .map(|project| format!("PROJECT\t{}\t{}", project.id, project.name.unwrap_or("-")))
        .collect();
    projects.sort();
    for line in projects {
        println!("{line}");
    }
}
