#[test]
fn conserva_el_texto_y_usa_offsets_utf16_para_los_acordes() {
    let song = ih_import::chordpro(
        "id",
        "",
        "{title: Canción}\n{soc}\n[C]🎵[G7] gloria\n{eoc}\n[C]fin",
    )
    .unwrap();
    let slides = ih_model::playback_slides(&song.show, None);
    assert_eq!(song.show.name.typed().unwrap(), "Canción");
    assert_eq!(slides.len(), 2);
    let slide = slides[0].1;
    assert_eq!(slide.group.typed().unwrap(), "Coro");
    assert_eq!(ih_model::slide_lines(slide), ["🎵 gloria"]);
    let item = slide.items.typed().unwrap()[0].as_valid().unwrap();
    let line = item.lines.typed().unwrap()[0].as_valid().unwrap();
    let chord = line.chords.typed().unwrap()[1].as_valid().unwrap();
    assert_eq!(chord.key.typed().unwrap(), "G7");
    assert_eq!(chord.pos.typed(), Some(&2));
    assert_eq!(ih_model::slide_lines(slides[1].1), ["fin"]);
}
