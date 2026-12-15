//! Automatización de comentarios de Reox Lab.
//!
//! Cuando alguien comenta la palabra clave en un reel de Instagram
//! @reoxlab o en la Página de Facebook «Reox Lab», este servicio le manda
//! un mensaje directo con un recurso y registra el lead en SQLite.
//! Diseño completo en `DISENO.md`.

pub mod config;
pub mod dm;
pub mod eventos;
pub mod leads;
pub mod palabra;
pub mod proceso;
pub mod webhook;
