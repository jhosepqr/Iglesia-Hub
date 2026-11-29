//! Round-trip de shows chicos generados. Sin `unsafe`.

use ih_model::{
    Chord, IndexMap, Item, Layout, Lenient, Line, Presence, Show, ShowFile, Slide, SlideData,
    TextRun, Timestamps, parse_show, semantic_eq, write_show,
};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn proptest_roundtrip_small_show(
        name in "[A-Za-z0-9 ]{0,24}",
        line in "[A-Za-z ]{0,40}",
        created in 0u64..4_000_000_000_000,
        pos in 0u64..8_000,
    ) {
        let timestamps = Timestamps {
            created: Presence::Value(Lenient::Valid(created)),
            modified: Presence::Null,
            ..Timestamps::default()
        };
        let chord = Chord {
            id: Presence::Value(Lenient::Valid("c1".into())),
            key: Presence::Value(Lenient::Valid("G".into())),
            pos: Presence::Value(Lenient::Valid(pos)),
            ..Chord::default()
        };
        let text = TextRun {
            value: Presence::Value(Lenient::Valid(line)),
            style: Presence::Value(Lenient::Valid(String::new())),
            ..TextRun::default()
        };
        let row = Line {
            align: Presence::Value(Lenient::Valid(String::new())),
            text: Presence::Value(vec![text]),
            chords: Presence::Value(vec![chord]),
            ..Line::default()
        };
        let item = Item {
            style: Presence::Value(Lenient::Valid("left:0px;".into())),
            align: Presence::Value(Lenient::Valid(String::new())),
            lines: Presence::Value(vec![row]),
            volume: Presence::Value(Lenient::Valid(0.5)),
            ..Item::default()
        };
        let slide = Slide {
            group: Presence::Value(Lenient::Valid("Verso".into())),
            color: Presence::Null,
            notes: Presence::Value(Lenient::Valid(String::new())),
            items: Presence::Value(vec![item]),
            ..Slide::default()
        };
        let mut slides = IndexMap::new();
        slides.insert("s".into(), slide);

        let slide_ref = SlideData {
            id: Presence::Value(Lenient::Valid("s".into())),
            ..SlideData::default()
        };
        let layout = Layout {
            name: Presence::Value(Lenient::Valid("Default".into())),
            notes: Presence::Value(Lenient::Valid(String::new())),
            slides: Presence::Value(vec![slide_ref]),
            ..Layout::default()
        };
        let mut layouts = IndexMap::new();
        layouts.insert("default".into(), layout);

        let show = Show {
            name: Presence::Value(Lenient::Valid(name)),
            timestamps: Presence::Value(timestamps),
            slides: Presence::Value(slides),
            layouts: Presence::Value(layouts),
            media: Presence::Value(IndexMap::new()),
            ..Show::default()
        };
        let file = ShowFile {
            id: "prop".into(),
            show,
            extra_elements: Vec::new(),
        };
        let written = write_show(&file).unwrap();
        let again = parse_show(&written).unwrap();
        let left = serde_json::to_value(&file).unwrap();
        let right = serde_json::to_value(&again).unwrap();
        prop_assert!(semantic_eq(&left, &right));
    }
}
