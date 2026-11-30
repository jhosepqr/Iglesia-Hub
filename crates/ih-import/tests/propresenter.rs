use base64::{Engine, engine::general_purpose::STANDARD};
use ih_import::{ProPresenterError, propresenter4};
use ih_model::{playback_slides, slide_lines};

#[test]
fn recupera_la_letra_del_fixture_pro4() {
    let source =
        include_str!("../../../docs/rust-migration/golden-examples/propresenter/minimo.pro4");
    let file = propresenter4("canto", "Prueba", source).unwrap();
    let slides = playback_slides(&file.show, None);
    assert_eq!(slides.len(), 1);
    assert_eq!(slides[0].1.group.typed().unwrap(), "Verso");
    assert_eq!(slide_lines(slides[0].1), ["Canto de prueba."]);
}

#[test]
fn conserva_los_saltos_rtf_y_omite_la_diapositiva_deshabilitada_al_proyectar() {
    let body = STANDARD.encode(r"{\rtf1\ansi\ansicpg1252 Canci\'f3n\par Segunda l\'ednea}");
    let source = format!(
        r#"<RVPresentationDocument><slides>
        <RVDisplaySlide enabled="false"><displayElements><RVTextElement>
        <NSString rvXMLIvarName="PlainText">T2N1bHRh</NSString>
        </RVTextElement></displayElements></RVDisplaySlide>
        <RVDisplaySlide name="Coro"><displayElements><RVTextElement RTFData="{body}" />
        </displayElements></RVDisplaySlide></slides></RVPresentationDocument>"#
    );
    let file = propresenter4("canto", "Prueba", &source).unwrap();
    let slides = playback_slides(&file.show, None);
    assert_eq!(slides.len(), 1);
    assert_eq!(slide_lines(slides[0].1), ["Canción", "Segunda línea"]);
}

#[test]
fn devuelve_error_para_documentos_ajenos() {
    assert!(matches!(
        propresenter4("canto", "Prueba", "<song/>"),
        Err(ProPresenterError::MissingSlides)
    ));
}
