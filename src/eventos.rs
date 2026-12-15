//! Extracción de comentarios desde el JSON de los webhooks de Meta.
//!
//! Se aceptan los dos formatos: Página de Facebook (`object=page`,
//! campo `feed`) e Instagram (`object=instagram`, campo `comments`).

use serde_json::Value;

/// Plataforma de donde vino el comentario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plataforma {
    /// Página de Facebook «Reox Lab».
    Facebook,
    /// Cuenta de Instagram @reoxlab.
    Instagram,
}

impl Plataforma {
    /// Nombre corto y estable para guardar en la base de datos.
    ///
    /// Devuelve «facebook» o «instagram»; no cambiar sin migrar la tabla.
    pub fn nombre(&self) -> &'static str {
        match self {
            Plataforma::Facebook => "facebook",
            Plataforma::Instagram => "instagram",
        }
    }
}

/// Un comentario nuevo listo para procesar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comentario {
    /// Plataforma de origen.
    pub plataforma: Plataforma,
    /// Id del comentario según Meta (clave de deduplicación).
    pub comentario_id: String,
    /// Id del usuario que comentó.
    pub usuario_id: String,
    /// Nombre de usuario si la plataforma lo manda (Instagram sí).
    pub usuario_nombre: Option<String>,
    /// Texto del comentario tal como llegó.
    pub texto: String,
}

/// Lee un campo de texto de un objeto JSON, si existe y es cadena.
///
/// Parámetros: el objeto y el nombre del campo. Devuelve el texto o
/// `None`; nunca entra en pánico con JSON inesperado de Meta.
fn texto_de(objeto: &Value, campo: &str) -> Option<String> {
    objeto.get(campo)?.as_str().map(|s| s.to_string())
}

/// Extrae los comentarios de un cambio de Facebook (campo `feed`).
///
/// Parámetro: el objeto `value` del cambio. Solo acepta comentarios
/// nuevos (`item=comment`, `verb=add`); ediciones, borrados y reacciones
/// devuelven `None`.
fn comentario_facebook(valor: &Value) -> Option<Comentario> {
    if texto_de(valor, "item").as_deref() != Some("comment")
        || texto_de(valor, "verb").as_deref() != Some("add")
    {
        return None;
    }
    Some(Comentario {
        plataforma: Plataforma::Facebook,
        comentario_id: texto_de(valor, "comment_id")?,
        usuario_id: texto_de(valor.get("from")?, "id")?,
        usuario_nombre: texto_de(valor.get("from")?, "name"),
        texto: texto_de(valor, "message")?,
    })
}

/// Extrae el comentario de un cambio de Instagram (campo `comments`).
///
/// Parámetro: el objeto `value` del cambio. Devuelve el comentario o
/// `None` si falta cualquier campo imprescindible.
fn comentario_instagram(valor: &Value) -> Option<Comentario> {
    Some(Comentario {
        plataforma: Plataforma::Instagram,
        comentario_id: texto_de(valor, "id")?,
        usuario_id: texto_de(valor.get("from")?, "id")?,
        usuario_nombre: texto_de(valor.get("from")?, "username"),
        texto: texto_de(valor, "text")?,
    })
}

/// Extrae todos los comentarios nuevos de un cuerpo de webhook de Meta.
///
/// Parámetro: el JSON ya parseado del POST. Devuelve la lista de
/// comentarios (posiblemente vacía); objetos desconocidos, campos que no
/// sean comentarios y JSON incompleto se ignoran sin error, porque Meta
/// manda muchos tipos de evento por el mismo webhook.
pub fn extraer_comentarios(cuerpo: &Value) -> Vec<Comentario> {
    let mut comentarios = Vec::new();
    let Some(entradas) = cuerpo.get("entry").and_then(|e| e.as_array()) else {
        return comentarios;
    };
    let objeto = texto_de(cuerpo, "object");
    for entrada in entradas {
        let Some(cambios) = entrada.get("changes").and_then(|c| c.as_array()) else {
            continue;
        };
        for cambio in cambios {
            let campo = texto_de(cambio, "field");
            let Some(valor) = cambio.get("value") else {
                continue;
            };
            let comentario = match (objeto.as_deref(), campo.as_deref()) {
                (Some("page"), Some("feed")) => comentario_facebook(valor),
                (Some("instagram"), Some("comments")) => comentario_instagram(valor),
                _ => None,
            };
            if let Some(c) = comentario {
                comentarios.push(c);
            }
        }
    }
    comentarios
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    /// Un webhook de Instagram con la palabra clave se extrae completo.
    #[test]
    fn extrae_comentario_instagram() {
        let cuerpo = json!({
            "object": "instagram",
            "entry": [{
                "id": "17841465558630602",
                "changes": [{
                    "field": "comments",
                    "value": {
                        "id": "18000000000000001",
                        "text": "RECURSO por favor",
                        "from": {"id": "999", "username": "curiosa"}
                    }
                }]
            }]
        });
        let comentarios = extraer_comentarios(&cuerpo);
        assert_eq!(comentarios.len(), 1);
        assert_eq!(comentarios[0].plataforma, Plataforma::Instagram);
        assert_eq!(comentarios[0].usuario_nombre.as_deref(), Some("curiosa"));
        assert_eq!(comentarios[0].texto, "RECURSO por favor");
    }

    /// Un webhook de Facebook solo acepta comentarios nuevos.
    #[test]
    fn extrae_comentario_facebook_y_filtra() {
        let cuerpo = json!({
            "object": "page",
            "entry": [{
                "changes": [
                    {"field": "feed", "value": {
                        "item": "comment", "verb": "add",
                        "comment_id": "123_456", "message": "recurso",
                        "from": {"id": "777", "name": "Curioso"}
                    }},
                    {"field": "feed", "value": {
                        "item": "comment", "verb": "remove",
                        "comment_id": "123_457", "message": "recurso",
                        "from": {"id": "777"}
                    }},
                    {"field": "feed", "value": {
                        "item": "like", "verb": "add",
                        "from": {"id": "777"}
                    }}
                ]
            }]
        });
        let comentarios = extraer_comentarios(&cuerpo);
        assert_eq!(comentarios.len(), 1);
        assert_eq!(comentarios[0].comentario_id, "123_456");
    }

    /// JSON vacío o desconocido devuelve lista vacía, sin pánico.
    #[test]
    fn json_desconocido_no_explota() {
        assert!(extraer_comentarios(&json!({})).is_empty());
        assert!(extraer_comentarios(&json!({"object": "user"})).is_empty());
    }
}
