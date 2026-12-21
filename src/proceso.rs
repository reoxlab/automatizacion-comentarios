//! Procesamiento de un cuerpo de webhook ya verificado: extraer
//! comentarios, filtrar por palabra clave, deduplicar, mandar el DM y
//! registrar el lead.

use crate::config::Config;
use crate::dm::{construir_peticion_con_texto, EnviadorDm};
use crate::eventos::extraer_comentarios;
use crate::leads::{EstadoLead, Leads};
use crate::palabra::contiene_palabra_clave;
use serde_json::Value;

/// Resumen de lo que hizo el procesamiento, para registros y pruebas.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Resumen {
    /// Comentarios nuevos extraídos del webhook.
    pub comentarios: usize,
    /// Comentarios que contenían la palabra clave.
    pub con_palabra_clave: usize,
    /// DM que Meta aceptó.
    pub enviados: usize,
    /// DM que fallaron (quedan registrados con el detalle).
    pub errores: usize,
    /// Comentarios ya procesados antes (reintentos de Meta).
    pub duplicados: usize,
}

/// Procesa un cuerpo de webhook de Meta ya verificado por firma.
///
/// Parámetros: configuración, almacén de leads, enviador de DM (real o
/// mock) y el JSON del POST. Por cada comentario con la palabra clave y
/// no procesado antes, manda un solo DM y registra el lead con su
/// estado. Devuelve el resumen; un fallo de un DM no detiene los demás.
pub fn procesar_webhook(
    cfg: &Config,
    leads: &Leads,
    enviador: &dyn EnviadorDm,
    cuerpo: &Value,
) -> Resumen {
    let mut resumen = Resumen::default();
    for comentario in extraer_comentarios(cuerpo) {
        resumen.comentarios += 1;
        // Primera palabra del mapa que aparezca en el comentario: cada
        // vídeo anuncia la suya (GIRO, NEWTON...) y manda su repo.
        let Some((palabra, url)) = cfg
            .pares_clave()
            .into_iter()
            .find(|(clave, _)| contiene_palabra_clave(&comentario.texto, clave))
        else {
            continue;
        };
        resumen.con_palabra_clave += 1;
        if leads.ya_procesado(&comentario) {
            resumen.duplicados += 1;
            continue;
        }
        let peticion = construir_peticion_con_texto(cfg, &comentario, &cfg.texto_dm_para(&url));
        match enviador.enviar(&peticion) {
            Ok(()) => {
                resumen.enviados += 1;
                let _ = leads.registrar(&comentario, &palabra, EstadoLead::Enviado, None);
            }
            Err(detalle) => {
                resumen.errores += 1;
                let _ = leads.registrar(&comentario, &palabra, EstadoLead::Error, Some(&detalle));
            }
        }
    }
    resumen
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::dm::PeticionDm;
    use serde_json::json;
    use std::cell::RefCell;

    /// Configuración de prueba completa, sin cuentas reales.
    ///
    /// Devuelve una `Config` con palabra clave RECURSO y tokens falsos.
    fn config_prueba() -> Config {
        Config {
            puerto: 8095,
            verify_token: "verifica".into(),
            app_secret: "secreto".into(),
            page_token: "falso".into(),
            ig_token: "falso".into(),
            ig_user_id: "17841465558630602".into(),
            palabra_clave: "RECURSO".into(),
            recurso_url: "https://reoxlab.com/guia".into(),
            recursos: vec![
                (
                    "GIRO".into(),
                    "https://github.com/reoxlab/dinamica-rotacional".into(),
                ),
                (
                    "NEWTON".into(),
                    "https://github.com/reoxlab/leyes-newton".into(),
                ),
            ],
            mensaje_dm: "Aquí tienes: {recurso}".into(),
            db_path: ":memory:".into(),
            graph_version: "v21.0".into(),
        }
    }

    /// Enviador mock que cuenta envíos sin mandar nada.
    struct ContadorMock {
        /// Número de peticiones recibidas.
        envios: RefCell<usize>,
    }

    impl EnviadorDm for ContadorMock {
        /// Cuenta la petición y finge aceptación de Meta.
        ///
        /// Parámetro: la petición, que se descarta. Devuelve `Ok`.
        fn enviar(&self, _peticion: &PeticionDm) -> Result<(), String> {
            *self.envios.borrow_mut() += 1;
            Ok(())
        }
    }

    /// Cuerpo de webhook de Instagram con un comentario dado.
    ///
    /// Parámetros: id y texto del comentario. Devuelve el JSON con la
    /// forma real que manda Meta.
    fn webhook_ig(id: &str, texto: &str) -> Value {
        json!({
            "object": "instagram",
            "entry": [{
                "changes": [{
                    "field": "comments",
                    "value": {
                        "id": id,
                        "text": texto,
                        "from": {"id": "999", "username": "curiosa"}
                    }
                }]
            }]
        })
    }

    /// Solo el comentario con palabra clave manda DM, y el reintento del
    /// mismo webhook no manda un segundo.
    #[test]
    fn flujo_completo_con_deduplicacion() {
        let cfg = config_prueba();
        let leads = Leads::abrir(":memory:").unwrap();
        let mock = ContadorMock {
            envios: RefCell::new(0),
        };
        let r1 = procesar_webhook(&cfg, &leads, &mock, &webhook_ig("1", "¡GIRO!"));
        assert_eq!(r1.enviados, 1);
        let r2 = procesar_webhook(&cfg, &leads, &mock, &webhook_ig("1", "¡GIRO!"));
        assert_eq!(r2.duplicados, 1);
        assert_eq!(r2.enviados, 0);
        let r3 = procesar_webhook(&cfg, &leads, &mock, &webhook_ig("2", "qué bonito"));
        assert_eq!(r3.con_palabra_clave, 0);
        assert_eq!(*mock.envios.borrow(), 1);
        assert_eq!(leads.total(), 1);
        // Otra palabra del mapa también dispara, con su propio enlace.
        let r4 = procesar_webhook(&cfg, &leads, &mock, &webhook_ig("3", "newton"));
        assert_eq!(r4.enviados, 1);
        assert_eq!(*mock.envios.borrow(), 2);
    }
}
