//! No es un crate de producto y no exporta nada.
//!
//! `arbitrary_precision` está en las dev-dependencies de este crate, para el
//! test. Prender esa feature en los tests de `ih-model` se la prendería a la
//! librería: en Cargo las features de un mismo paquete se unifican.
//! `ih-model` pide `float_roundtrip`, `preserve_order` y `raw_value`.

#![forbid(unsafe_code)]
