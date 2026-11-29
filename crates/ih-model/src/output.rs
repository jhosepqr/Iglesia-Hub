//! Dato de una salida, no la ventana.
//!
//! Alineado con `src/types/Output.ts` y con `bounds` de `settings.json`
//! (`src/types/Settings.ts`: `Resolution`, `Cropping`). Las coordenadas son
//! de escritorio virtual: `x` puede ser negativo. No se reescriben solo por
//! haber leído el archivo.
//!
//! `show` y los `*Data` de NDI, OMT y DeckLink son `any` y quedan en
//! [`crate::JsonValue`]. Los escalares son [`crate::Open`].

use crate::json_value::JsonValue;
use crate::lenient::collect_fields;
use crate::lenient::{Open, OpenAny, OpenList};
use crate::presence::Presence;
use indexmap::IndexMap;
use serde::Serialize;

/// Salida guardada en `settings.json` → `outputs`.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub hide_from_preview: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub stage_output: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub enabled: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub active: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub name: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub color: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub bounds: Open<Bounds>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub bounds_locked: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub cropping: Open<Cropping>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub blending: Open<Blending>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub screen: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub always_on_top: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub transparent: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub ndi: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub ndi_data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub omt: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub omt_data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub blackmagic: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub blackmagic_data: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub webrtc: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub webrtc_data: Open<WebrtcData>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub rtmp: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub rtmp_data: Open<RtmpData>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub forced_resolution: Open<Resolution>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub invisible: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub taskbar: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub style: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub show: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub out: Open<OutData>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Bounds en píxeles de escritorio. `x` e `y` son `i64` (pueden ser
/// negativos). `width` y `height` son enteros sin signo: un `1920` no sale
/// como `1920.0`.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Bounds {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub x: Open<i64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub y: Open<i64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub width: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub height: Open<u64>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Resolución en píxeles. Entera.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub width: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub height: Open<u64>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Recorte. Los bordes quedan en `Value` para no pasar un `0` a `0.0`.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Cropping {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub top: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub right: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub bottom: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub left: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent", rename = "type")]
    pub kind: Open<String>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Mezcla de bordes. La UI de FreeShow escribe enteros: `left`/`right` en
/// píxeles, `opacity` de 0 a 100, `rotate` en grados, `offset` de −50 a 50
/// (`Screens.svelte`). Van en `Value`, igual que [`Cropping`], para que un
/// `50` no salga `50.0`. Un `90.5` del selector radial se conserva.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Blending {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub left: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub right: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub rotate: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub opacity: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub centered: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub offset: OpenAny,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Datos de WebRTC. `fps` y `bitrate` son `string | number` y quedan en `Value`.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WebrtcData {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub url: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub token: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub streaming: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub started_at: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub fps: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub bitrate: OpenAny,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Datos RTMP. `url` y `key` de la raíz son el formato deprecado de v1.6.4
/// y se conservan como campos.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RtmpData {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub streaming: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub started_at: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub fps: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub bitrate: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub rate_control: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub encoder: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub destinations: OpenList<RtmpDestination>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub url: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub key: Open<String>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Destino RTMP. `key` es un secreto del usuario: el modelo lo guarda, no lo loguea.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RtmpDestination {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub id: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub url: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub key: Open<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub enabled: Open<bool>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub file: Open<bool>,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

/// Estado en vivo de la salida. `background`, `slide`, `transition` y `scene`
/// son tipos de show: quedan en `Value` hasta el rebase con #6.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct OutData {
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub refresh: Open<u64>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub background: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub slide: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub effects: OpenList<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub overlays: OpenList<String>,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub transition: OpenAny,
    #[serde(default, skip_serializing_if = "Presence::is_absent")]
    pub scene: OpenAny,
    #[serde(flatten)]
    pub extra: IndexMap<String, JsonValue>,
}

collect_fields!(
    Output,
    "id" => id,
    "hideFromPreview" => hide_from_preview,
    "stageOutput" => stage_output,
    "enabled" => enabled,
    "active" => active,
    "name" => name,
    "color" => color,
    "bounds" => bounds,
    "boundsLocked" => bounds_locked,
    "cropping" => cropping,
    "blending" => blending,
    "screen" => screen,
    "alwaysOnTop" => always_on_top,
    "transparent" => transparent,
    "ndi" => ndi,
    "ndiData" => ndi_data,
    "omt" => omt,
    "omtData" => omt_data,
    "blackmagic" => blackmagic,
    "blackmagicData" => blackmagic_data,
    "webrtc" => webrtc,
    "webrtcData" => webrtc_data,
    "rtmp" => rtmp,
    "rtmpData" => rtmp_data,
    "forcedResolution" => forced_resolution,
    "invisible" => invisible,
    "taskbar" => taskbar,
    "style" => style,
    "show" => show,
    "out" => out,
);

collect_fields!(
    Bounds,
    "x" => x,
    "y" => y,
    "width" => width,
    "height" => height,
);

collect_fields!(
    Resolution,
    "width" => width,
    "height" => height,
);

collect_fields!(
    Cropping,
    "top" => top,
    "right" => right,
    "bottom" => bottom,
    "left" => left,
    "type" => kind,
);

collect_fields!(
    Blending,
    "left" => left,
    "right" => right,
    "rotate" => rotate,
    "opacity" => opacity,
    "centered" => centered,
    "offset" => offset,
);

collect_fields!(
    WebrtcData,
    "url" => url,
    "token" => token,
    "streaming" => streaming,
    "startedAt" => started_at,
    "fps" => fps,
    "bitrate" => bitrate,
);

collect_fields!(
    RtmpData,
    "streaming" => streaming,
    "startedAt" => started_at,
    "fps" => fps,
    "bitrate" => bitrate,
    "rateControl" => rate_control,
    "encoder" => encoder,
    "destinations" => destinations,
    "url" => url,
    "key" => key,
);

collect_fields!(
    RtmpDestination,
    "id" => id,
    "url" => url,
    "key" => key,
    "enabled" => enabled,
    "file" => file,
);

collect_fields!(
    OutData,
    "refresh" => refresh,
    "background" => background,
    "slide" => slide,
    "effects" => effects,
    "overlays" => overlays,
    "transition" => transition,
    "scene" => scene,
);
