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

#[test]
fn importa_los_grupos_y_el_orden_base_de_pro5_y_pro6() {
    let text_element = |text: &str| {
        format!(
            r#"<RVTextElement><NSString rvXMLIvarName="PlainText">{}</NSString></RVTextElement>"#,
            STANDARD.encode(text)
        )
    };
    let first = text_element("Primera");
    let second = text_element("Segunda");
    let pro5 = format!(
        r#"<RVPresentationDocument><groups>
        <RVSlideGrouping name="Coro"><slides>
        <RVDisplaySlide><displayElements>{first}</displayElements></RVDisplaySlide>
        <RVDisplaySlide><displayElements>{second}</displayElements></RVDisplaySlide>
        </slides></RVSlideGrouping></groups></RVPresentationDocument>"#
    );
    let pro6 = format!(
        r#"<RVPresentationDocument><array rvXMLIvarName="groups">
        <RVSlideGrouping name="Coro"><array rvXMLIvarName="slides">
        <RVDisplaySlide><array rvXMLIvarName="displayElements">{first}</array></RVDisplaySlide>
        <RVDisplaySlide><array rvXMLIvarName="displayElements">{second}</array></RVDisplaySlide>
        </array></RVSlideGrouping></array></RVPresentationDocument>"#
    );
    for xml in [pro5, pro6] {
        let file = ih_import::propresenter("canto", "Prueba", &xml).unwrap();
        let slides = playback_slides(&file.show, None);
        assert_eq!(slides.len(), 2);
        assert_eq!(slides[0].1.group.typed().unwrap(), "Coro");
        assert_eq!(slide_lines(slides[0].1), ["Primera"]);
        assert_eq!(slide_lines(slides[1].1), ["Segunda"]);
    }
}

#[test]
fn guarda_arreglos_con_grupos_repetidos_y_el_orden_base() {
    let xml = r#"<RVPresentationDocument><array rvXMLIvarName="groups">
        <RVSlideGrouping uuid="uno" name="Verso"><array>
        <RVDisplaySlide><array rvXMLIvarName="displayElements"><RVTextElement>
        <NSString rvXMLIvarName="PlainText">VW5v</NSString>
        </RVTextElement></array></RVDisplaySlide>
        </array></RVSlideGrouping>
        <RVSlideGrouping uuid="dos" name="Coro"><array>
        <RVDisplaySlide><displayElements><RVTextElement>
        <NSString rvXMLIvarName="PlainText">RG9z</NSString>
        </RVTextElement></displayElements></RVDisplaySlide>
        <RVDisplaySlide enabled="false"><displayElements><RVTextElement>
        <NSString rvXMLIvarName="PlainText">T2N1bHRh</NSString>
        </RVTextElement></displayElements></RVDisplaySlide>
        </array></RVSlideGrouping></array><array rvXMLIvarName="arrangements">
        <RVSongArrangement name="Coro primero"><array>
        <NSString>dos</NSString><NSString>uno</NSString><NSString>dos</NSString>
        </array></RVSongArrangement>
        </array></RVPresentationDocument>"#;
    let file = ih_import::propresenter("canto", "Prueba", xml).unwrap();
    let text = |layout| {
        playback_slides(&file.show, layout)
            .iter()
            .flat_map(|(_, slide)| slide_lines(slide))
            .collect::<Vec<_>>()
    };
    assert_eq!(text(None), ["Uno", "Dos"]);
    assert_eq!(text(Some("arrangement-1")), ["Dos", "Uno", "Dos"]);
}
