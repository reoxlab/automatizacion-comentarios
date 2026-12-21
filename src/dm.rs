//! Envío del mensaje directo por la Graph API de Meta.
//!
//! El envío real va detrás del rasgo `EnviadorDm` para poder probarlo con
//! un mock sin mandar mensajes de verdad.

use crate::config::Config;
use crate::eventos::{Comentario, Plataforma};
use serde_json::{json, Value};

/// Una petición lista para mandar a la Graph API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeticionDm {
    /// URL completa del endpoint de la Graph API.
    pub url: String,
    /// Cuerpo JSON de la petición (sin el token: va en la cabecera).
    pub cuerpo: Value,
    /// Token de acceso que autoriza el envío.
    pub token: String,
}

/// Construye la petición de DM para un comentario según su plataforma.
///
/// Parámetros: la configuración y el comentario que disparó la palabra
/// clave. En Facebook se usa la respuesta privada al comentario
/// (`/{comment_id}/private_replies`); en Instagram, el endpoint de
/// mensajes de la cuenta con el comentario como destinatario. Devuelve
/// la petición lista; no manda nada.
pub fn construir_peticion(cfg: &Config, comentario: &Comentario) -> PeticionDm {
    construir_peticion_con_texto(cfg, comentario, &cfg.texto_dm())
}

/// Construye la petición de DM con un texto ya resuelto.
///
/// Parámetros: configuración, comentario y `texto` final del DM (con el
/// enlace de la palabra clave que disparó). Devuelve la petición lista
/// para la plataforma del comentario; no manda nada.
pub fn construir_peticion_con_texto(
    cfg: &Config,
    comentario: &Comentario,
    texto: &str,
) -> PeticionDm {
    match comentario.plataforma {
        Plataforma::Facebook => PeticionDm {
            url: format!(
                "https://graph.facebook.com/{}/{}/private_replies",
                cfg.graph_version, comentario.comentario_id
            ),
            cuerpo: json!({ "message": texto }),
            token: cfg.page_token.clone(),
        },
        Plataforma::Instagram => PeticionDm {
            url: format!(
                "https://graph.facebook.com/{}/{}/messages",
                cfg.graph_version, cfg.ig_user_id
            ),
            cuerpo: json!({
                "recipient": { "comment_id": comentario.comentario_id },
                "message": { "text": texto }
            }),
            token: cfg.ig_token.clone(),
        },
    }
}

/// Quien sabe entregar una petición de DM a Meta (o fingirlo en pruebas).
pub trait EnviadorDm {
    /// Entrega la petición y devuelve `Ok` si Meta la aceptó.
    ///
    /// Parámetro: la petición construida. Devuelve `Err` con una
    /// descripción corta del fallo (código HTTP y cuerpo de Meta, sin el
    /// token) para guardarla en el lead.
    fn enviar(&self, peticion: &PeticionDm) -> Result<(), String>;
}

/// Enviador real: POST HTTPS a la Graph API con ureq y rustls.
pub struct EnviadorGraph;

impl EnviadorDm for EnviadorGraph {
    /// Manda la petición con el token en la cabecera de autorización.
    ///
    /// Parámetro: la petición construida. Un 2xx de Meta es `Ok`;
    /// cualquier otro código o error de red es `Err` con el detalle que
    /// devolvió Meta. El token nunca aparece en el error ni en registros.
    fn enviar(&self, peticion: &PeticionDm) -> Result<(), String> {
        if peticion.token.is_empty() {
            return Err("token de acceso vacío: falta configurar la cuenta".to_string());
        }
        let respuesta = ureq::post(&peticion.url)
            .set("Authorization", &format!("Bearer {}", peticion.token))
            .send_json(peticion.cuerpo.clone());
        match respuesta {
            Ok(_) => Ok(()),
            Err(ureq::Error::Status(codigo, resp)) => {
                let detalle = resp.into_string().unwrap_or_default();
                Err(format!("Graph API respondió {codigo}: {detalle}"))
            }
            Err(e) => Err(format!("error de red hacia Graph API: {e}")),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::cell::RefCell;

    /// Configuración de prueba con tokens falsos y obvios.
    ///
    /// Devuelve una `Config` completa para construir peticiones sin tocar
    /// el entorno ni cuentas reales.
    fn config_prueba() -> Config {
        Config {
            puerto: 8095,
            verify_token: "verifica".into(),
            app_secret: "secreto".into(),
            page_token: "token-pagina-falso".into(),
            ig_token: "token-ig-falso".into(),
            ig_user_id: "17841465558630602".into(),
            palabra_clave: "RECURSO".into(),
            recurso_url: "https://reoxlab.com/guia".into(),
            recursos: vec![],
            mensaje_dm: "Aquí tienes: {recurso}".into(),
            db_path: ":memory:".into(),
            graph_version: "v21.0".into(),
        }
    }

    /// Enviador mock que guarda las peticiones en vez de mandarlas.
    struct EnviadorMock {
        /// Peticiones recibidas, en orden.
        recibidas: RefCell<Vec<PeticionDm>>,
    }

    impl EnviadorDm for EnviadorMock {
        /// Guarda la petición y finge que Meta la aceptó.
        ///
        /// Parámetro: la petición. Siempre devuelve `Ok`.
        fn enviar(&self, peticion: &PeticionDm) -> Result<(), String> {
            self.recibidas.borrow_mut().push(peticion.clone());
            Ok(())
        }
    }

    /// La petición de Instagram apunta a /messages con el comentario como
    /// destinatario y el texto con el recurso sustituido.
    #[test]
    fn peticion_instagram_correcta() {
        let cfg = config_prueba();
        let comentario = Comentario {
            plataforma: Plataforma::Instagram,
            comentario_id: "18001".into(),
            usuario_id: "999".into(),
            usuario_nombre: Some("curiosa".into()),
            texto: "RECURSO".into(),
        };
        let peticion = construir_peticion(&cfg, &comentario);
        assert_eq!(
            peticion.url,
            "https://graph.facebook.com/v21.0/17841465558630602/messages"
        );
        assert_eq!(peticion.cuerpo["recipient"]["comment_id"], "18001");
        assert_eq!(
            peticion.cuerpo["message"]["text"],
            "Aquí tienes: https://reoxlab.com/guia"
        );
        assert_eq!(peticion.token, "token-ig-falso");
    }

    /// La petición de Facebook usa la respuesta privada al comentario.
    #[test]
    fn peticion_facebook_correcta() {
        let cfg = config_prueba();
        let comentario = Comentario {
            plataforma: Plataforma::Facebook,
            comentario_id: "123_456".into(),
            usuario_id: "777".into(),
            usuario_nombre: None,
            texto: "recurso".into(),
        };
        let peticion = construir_peticion(&cfg, &comentario);
        assert_eq!(
            peticion.url,
            "https://graph.facebook.com/v21.0/123_456/private_replies"
        );
        assert_eq!(
            peticion.cuerpo["message"],
            "Aquí tienes: https://reoxlab.com/guia"
        );
        assert_eq!(peticion.token, "token-pagina-falso");
    }

    /// El flujo completo con mock registra una sola petición.
    #[test]
    fn envio_con_mock() {
        let cfg = config_prueba();
        let mock = EnviadorMock {
            recibidas: RefCell::new(Vec::new()),
        };
        let comentario = Comentario {
            plataforma: Plataforma::Instagram,
            comentario_id: "18002".into(),
            usuario_id: "999".into(),
            usuario_nombre: None,
            texto: "RECURSO".into(),
        };
        let peticion = construir_peticion(&cfg, &comentario);
        assert!(mock.enviar(&peticion).is_ok());
        assert_eq!(mock.recibidas.borrow().len(), 1);
    }
}
